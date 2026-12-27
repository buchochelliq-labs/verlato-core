import * as vscode from "vscode";

import { VerlatoClient } from "../client/verlatoClient";
import {
  CommandRequestSnapshot,
  ConventionalCommitDraft,
  DraftDocument,
  DraftItem,
  DraftRangeRequest,
  DraftSuggestionItem,
  DraftSuggestionPreview,
  McpServerStatus,
  ModelSettings,
  OllamaDoctorResult,
  RepositoryOverview,
} from "../client/types";
import { McpServerController, notRunningStatus } from "../mcpServer";
import { type NotificationAction, handleNotificationAction, showErrorNotification, showSuccessNotification } from "../notifications";
import { ROOT_BASE, buildReleaseControlHtml } from "./releaseControlMarkup";
import { PreviewPanel } from "./previewPanel";
import { describeConsumedFragments, fragmentName, promptForFragment } from "../fragments";

const SUGGESTION_CACHE_WARM_DELAY_MS = 100;

type RefreshHandler = (
  document?: DraftDocument,
  overview?: RepositoryOverview,
  modelSettings?: ModelSettings,
  suggestions?: DraftSuggestionPreview,
) => void;

export class ReleaseControlViewProvider implements vscode.WebviewViewProvider {
  private view: vscode.WebviewView | undefined;
  private document: DraftDocument | undefined;
  private overview: RepositoryOverview | undefined;
  private suggestions: DraftSuggestionPreview | undefined;
  private conventionalCommits: Record<string, ConventionalCommitDraft> = {};
  private conventionalCommitErrors: Record<string, string> = {};
  private ollamaDoctor: OllamaDoctorResult | undefined;
  private requests: CommandRequestSnapshot[] = [];
  private modelSettings: ModelSettings;
  private range: DraftRangeRequest = { base: "HEAD~10", head: "HEAD", version: "Unreleased" };
  private busy = false;
  private statusMessage: string | undefined;
  private errorMessage: string | undefined;
  private lastAppliedPath: string | undefined;
  private defaultsLoaded = false;
  private pendingRender: NodeJS.Timeout | undefined;
  private pendingSuggestionWarm: SuggestionWarmRequest | undefined;
  private suggestionWarmTimer: NodeJS.Timeout | undefined;
  private activeSuggestionWarm: { signature: string; promise: Promise<void> } | undefined;
  private lastSuggestionWarmSignature: string | undefined;
  private mcpServerStatus: McpServerStatus = notRunningStatus();
  private readonly mcpServer: McpServerController | undefined;
  private readonly onDidRefresh: RefreshHandler | undefined;

  constructor(
    private readonly extensionUri: vscode.Uri,
    private readonly client: VerlatoClient,
    private readonly previewPanel: PreviewPanel,
    mcpServerOrOnDidRefresh?: McpServerController | RefreshHandler,
    onDidRefresh?: RefreshHandler,
  ) {
    if (typeof mcpServerOrOnDidRefresh === "function") {
      this.onDidRefresh = mcpServerOrOnDidRefresh;
    } else {
      this.mcpServer = mcpServerOrOnDidRefresh;
      this.onDidRefresh = onDidRefresh;
    }
    this.mcpServerStatus = this.mcpServer?.getStatus() ?? notRunningStatus();
    this.mcpServer?.onDidChangeStatus((status) => {
      this.mcpServerStatus = status;
      this.render();
    });
    this.modelSettings = client.getModelSettings();
    this.requests = client.getCommandRequests();
    this.client.onDidChangeRequests((requests) => {
      const hadRunning = this.requests.some((request) => request.status === "running");
      const hasRunning = requests.some((request) => request.status === "running");
      this.requests = requests;
      if (hadRunning && hasRunning) {
        this.scheduleRender();
        return;
      }
      this.render();
    });
  }

  resolveWebviewView(webviewView: vscode.WebviewView): void {
    this.view = webviewView;
    webviewView.webview.options = {
      enableScripts: true,
      localResourceRoots: [
        vscode.Uri.joinPath(this.extensionUri, "media", "vendor"),
      ],
    };
    webviewView.webview.onDidReceiveMessage((message) => {
      void this.handleMessage(message as ViewMessage);
    });
    this.render();
    void this.refreshRepository(false);
  }

  refresh(document?: DraftDocument, overview?: RepositoryOverview, modelSettings?: ModelSettings): void {
    if (document) {
      this.document = document;
      this.range = { base: document.base_ref, head: document.head_ref, version: document.version };
    }
    if (overview) {
      this.overview = overview;
    }
    if (modelSettings) {
      this.modelSettings = modelSettings;
    }
    this.render();
    this.onDidRefresh?.(document, overview, modelSettings, this.suggestions);
    if (document || modelSettings) {
      this.scheduleSuggestionCacheWarm();
    }
  }

  getDocument(): DraftDocument | undefined {
    return this.document;
  }

  useRef(ref: string, slot: "base" | "head"): void {
    this.range = { ...this.range, [slot]: ref };
    this.render();
  }

  getRange(): DraftRangeRequest {
    return { ...this.range };
  }

  /** Counts for the status bar: changes waiting for review, and changes that will be written. */
  getReviewSummary(): { needsReview: number; publishable: number } | undefined {
    if (!this.document) {
      return undefined;
    }
    const items = this.document.sections.flatMap((section) => section.items).filter((item) => !item.hidden);
    return {
      needsReview: items.filter((item) => item.status === "needs-review").length,
      publishable: items.length,
    };
  }

  /** Show the view and draft notes for the current range (or the one given). */
  async draft(range?: DraftRangeRequest, showPreview = false): Promise<void> {
    await vscode.commands.executeCommand("verlato.control.focus");
    if (range) {
      this.range = { ...range };
      this.defaultsLoaded = true;
    } else {
      await this.ensureDefaultRange();
    }
    await this.scan(showPreview);
  }

  /** Open the full preview, drafting first when nothing has been drafted yet. */
  async preview(): Promise<void> {
    if (this.document) {
      this.previewPanel.show(this.document);
      return;
    }
    await this.draft(undefined, true);
  }

  /** Reload tags, branches and commits, and the draft when there is one. */
  async refreshAll(): Promise<void> {
    await this.refreshRepository(true);
    if (this.document && this.hasSelectedBase()) {
      await this.scan(false);
    }
  }

  async reloadDraft(): Promise<void> {
    if (this.document && this.hasSelectedBase()) {
      await this.scan(false);
      return;
    }
    this.render();
  }

  async applyTo(target: "changelog" | "github-release"): Promise<void> {
    await this.ensureDefaultRange();
    await this.apply(target);
  }

  /**
   * Ask for a release-note fragment and write it through the runtime (`fragment.new`), then draft
   * again so it shows. With `itemId`, the fragment describes that change of the draft.
   */
  async addFragment(itemId?: string): Promise<void> {
    const target = itemId ? this.findItem(itemId) : undefined;
    const request = await promptForFragment(
      {
        pick: (items, options) => Promise.resolve(vscode.window.showQuickPick(items, { ...options, matchOnDescription: true, matchOnDetail: true })),
        input: (options) => Promise.resolve(vscode.window.showInputBox({ ...options, ignoreFocusOut: true })),
      },
      this.document,
      target,
    );
    if (!request) {
      return;
    }
    let written: string | undefined;
    await this.runBusy(async () => {
      const fragment = await this.client.newFragment(request);
      written = fragment.path;
      if (this.document && this.hasSelectedBase()) {
        const document = await this.client.getDraft(this.range);
        this.refresh(document, undefined, this.client.getModelSettings());
        this.previewPanel.update(document);
      }
      this.statusMessage = `Added the release-note fragment ${fragment.path}. Commit it with your change; writing the changelog uses it.`;
    });
    if (written) {
      const path = written;
      await handleNotificationAction(
        await this.notifySuccess(`Verlato added ${path}.`, "Open File"),
        { "Open File": async () => this.openWorkspaceFile(path) },
      );
    }
  }

  async discardReviewDecisions(): Promise<void> {
    await this.clearWorkingState();
  }

  private async ensureDefaultRange(): Promise<void> {
    if (this.defaultsLoaded || this.overview) {
      return;
    }
    await this.refreshRepository(false);
  }

  /** Success toasts only matter when the view (which shows the same message) is not on screen. */
  private async notifySuccess(message: string, ...actions: NotificationAction[]): Promise<NotificationAction | undefined> {
    if (this.view?.visible) {
      return undefined;
    }
    return showSuccessNotification(message, ...actions);
  }

  private async handleMessage(message: ViewMessage): Promise<void> {
    if (message.type === "setRange") {
      this.range = {
        base: message.base ?? "",
        head: message.head || "HEAD",
        version: message.version || "Unreleased",
      };
      this.cancelPendingSuggestionWarm();
      return;
    }
    if (message.type === "cancel") {
      this.cancelCurrentOperation();
      return;
    }
    if (message.type === "cancelRequest" && message.requestId !== undefined) {
      this.cancelRequest(message.requestId);
      return;
    }
    if (message.type === "useRef" && message.ref && message.slot) {
      this.range = { ...this.range, [message.slot]: message.ref };
      this.cancelPendingSuggestionWarm();
      this.render();
      return;
    }
    if (message.type === "render") {
      this.render();
      return;
    }
    if (message.type === "dismissNotice") {
      this.statusMessage = undefined;
      this.errorMessage = undefined;
      this.lastAppliedPath = undefined;
      this.render();
      return;
    }
    if (message.type === "runCommand" && message.command) {
      await this.runAllowedCommand(message.command, message.query);
      return;
    }
    if (message.type === "openCommit" && message.sha) {
      await vscode.commands.executeCommand("verlato.openCommit", message.sha);
      return;
    }
    if (message.type === "openFile" && message.path) {
      await this.openWorkspaceFile(message.path);
      return;
    }
    if (message.type === "addFragment") {
      await this.addFragment(message.itemId);
      return;
    }
    if (message.type === "removeFragment" && message.path) {
      await this.removeFragment(message.path);
      return;
    }
    if (message.type === "editSummary" && message.itemId && message.text) {
      await this.editSummary(message.itemId, message.text);
      return;
    }
    if (message.type === "resetSummary" && message.itemId) {
      await this.editSummary(message.itemId, "");
      return;
    }
    if (message.type === "scan") {
      await this.scan(false);
    }
    if (message.type === "preview") {
      await this.scan(true);
    }
    if (message.type === "suggest" && message.itemId) {
      await this.suggest(message.itemId);
    }
    if ((message.type === "generateConventionalCommit" || message.type === "inferConventionalCommit") && message.sha) {
      await this.inferConventionalCommit(message.sha);
    }
    if (message.type === "inferAllConventionalCommits") {
      await this.inferAllConventionalCommits();
    }
    if (message.type === "suggestAll") {
      await this.suggest();
    }
    if (message.type === "setTone" && message.tone) {
      await this.setTone(message.tone);
    }
    if (message.type === "regenerateSuggestion" && message.itemId) {
      await this.regenerateSuggestion(message.itemId);
    }
    if (message.type === "regenerateAll") {
      this.suggestions?.items.forEach((item) => this.recordFeedback(
        "suggestion_regenerated",
        item.item_id,
        { scope: "all-visible", ...this.suggestionFeedbackMetadata(item.item_id) },
      ));
      await this.suggest(undefined, "refresh-cache");
    }
    if (message.type === "feedbackPositive" && message.itemId) {
      this.recordFeedback("suggestion_marked_useful", message.itemId, this.suggestionFeedbackMetadata(message.itemId));
      this.statusMessage = "Thanks. Marked that suggestion as useful.";
      this.render();
    }
    if (message.type === "feedbackNegative" && message.itemId) {
      this.recordFeedback("suggestion_marked_not_useful", message.itemId, this.suggestionFeedbackMetadata(message.itemId));
      this.statusMessage = "Thanks. Marked that suggestion as not useful.";
      this.render();
    }
    if (message.type === "applySuggestion" && message.itemId && message.suggestionIndex !== undefined) {
      await this.applySuggestion(message.itemId, message.suggestionIndex);
    }
    if (message.type === "skipSuggestion" && message.itemId) {
      this.recordFeedback("suggestion_skipped", message.itemId, this.suggestionFeedbackMetadata(message.itemId));
      this.skipSuggestion(message.itemId);
    }
    if (message.type === "refresh") {
      await this.refreshRepository(true);
    }
    if (message.type === "clearWorkingState") {
      await this.clearWorkingState();
    }
    if (message.type === "clearSuggestionCache") {
      await this.clearSuggestionCache();
    }
    if (message.type === "openSources") {
      await vscode.commands.executeCommand("verlato.sources.focus");
    }
    if (message.type === "openReleases") {
      await vscode.commands.executeCommand("verlato.releases.focus");
    }
    if (message.type === "changeModel") {
      await vscode.commands.executeCommand("verlato.changeModel");
    }
    if (message.type === "diagnoseOllama") {
      await this.diagnoseOllama();
    }
    if (message.type === "warmupOllama") {
      await this.warmupOllama();
    }
    if (message.type === "startMcpServer") {
      if (this.mcpServer) {
        const status = await this.mcpServer.start();
        this.mcpServerStatus = status;
        this.statusMessage = status.state === "running"
          ? "The MCP server is running in a terminal."
          : `MCP server: ${status.label}.`;
        this.render();
        return;
      }
      await vscode.commands.executeCommand("verlato.startMcpServer");
    }
    if (message.type === "togglePromptPayloads") {
      await this.togglePromptPayloads();
    }
    if (message.type === "toggleReasoningPayloads") {
      await this.toggleReasoningPayloads();
    }
    if (message.type === "togglePayloadRedaction") {
      await this.togglePayloadRedaction();
    }
    if (message.type === "copyText" && message.text !== undefined) {
      await this.copyText(message.text, message.label);
    }
    if (message.type === "apply" && message.target) {
      await this.apply(message.target);
    }
    if (message.type === "mark" && message.itemId && message.status) {
      await this.markItem(message.itemId, message.status);
    }
    if (message.type === "prompt" && message.itemId) {
      await this.openPrompt(message.itemId);
    }
  }

  private async scan(showPreview: boolean): Promise<void> {
    if (!this.hasSelectedBase()) {
      this.statusMessage = "Pick where the release starts under “Since” first.";
      this.render();
      return;
    }
    if (!(await this.confirmTrustedPatchMode())) {
      return;
    }
    let successMessage: string | undefined;
    await this.runBusy(async () => {
      const document = await this.client.getDraft(this.range);
      const overview = await this.client.getRepositoryOverview();
      const count = document.item_count;
      this.lastAppliedPath = undefined;
      this.statusMessage = count
        ? `Drafted ${count} ${count === 1 ? "change" : "changes"} from ${document.base_ref} to ${document.head_ref}. Review them, then write the notes to a file.`
        : undefined;
      successMessage = `Verlato drafted ${count} ${count === 1 ? "change" : "changes"}.`;
      this.suggestions = undefined;
      this.refresh(document, overview, this.client.getModelSettings());
      if (showPreview) {
        this.previewPanel.show(document);
      }
    });
    if (successMessage) {
      await handleNotificationAction(
        await this.notifySuccess(successMessage, "Open Verlato"),
      );
    }
  }

  private async confirmTrustedPatchMode(): Promise<boolean> {
    const settings = this.client.getModelSettings();
    this.modelSettings = settings;
    if (settings.modelPrivacy !== "trusted-provider-patch" && !settings.allowRemotePatches) {
      return true;
    }
    const provider = settings.provider || "configured";
    const confirmed = await vscode.window.showWarningMessage(
      `Verlato is configured to allow raw patch payloads for ${provider}. Continue only if this destination is approved for source code.`,
      { modal: true },
      "Send Patch Evidence",
    );
    return confirmed === "Send Patch Evidence";
  }

  private async refreshRepository(announce: boolean): Promise<void> {
    let successMessage: string | undefined;
    await this.runBusy(async () => {
      const overview = await this.client.getRepositoryOverview();
      this.defaultsLoaded = true;
      if (this.range.base === "HEAD~10" && overview.tags[0]?.name) {
        this.range = { ...this.range, base: overview.tags[0].name };
      } else if (this.range.base === "HEAD~10" && overview.commits.length > 0 && overview.commits.length <= 10) {
        // A young repository has no tag and ten commits or fewer: start at the beginning of
        // history, so the first commit's changes are in the notes too (`(root)`, --from-root).
        this.range = { ...this.range, base: ROOT_BASE };
      }
      if (announce) {
        this.statusMessage = `Up to date: ${overview.tags.length} ${overview.tags.length === 1 ? "tag" : "tags"}, ${overview.branches.length} ${overview.branches.length === 1 ? "branch" : "branches"}, ${overview.commits.length} recent ${overview.commits.length === 1 ? "commit" : "commits"}.`;
        successMessage = this.statusMessage;
      }
      this.refresh(undefined, overview, this.client.getModelSettings());
    }, { quiet: !announce });
    if (successMessage) {
      await handleNotificationAction(await this.notifySuccess(successMessage, "Open Verlato"));
    }
  }

  private async apply(target: "changelog" | "github-release"): Promise<void> {
    if (!this.hasSelectedBase()) {
      this.statusMessage = "Pick where the release starts under “Since” first.";
      this.render();
      return;
    }
    let resultPath: string | undefined;
    await this.runBusy(async () => {
      const result = await this.client.applyDraft(this.range, target);
      resultPath = this.workspaceRelative(result.path);
      this.lastAppliedPath = resultPath;
      const consumed = describeConsumedFragments(result);
      this.statusMessage = `Wrote ${this.range.version || "the notes"} to ${resultPath}.${consumed ? ` ${consumed}` : ""} Check the change in Source Control and commit it.`;
    });
    if (resultPath) {
      const appliedPath = resultPath;
      await handleNotificationAction(
        await this.notifySuccess(`Verlato wrote the notes to ${appliedPath}.`, "Open File", "Preview"),
        {
          "Open File": async () => {
            await this.openWorkspaceFile(appliedPath);
          },
          Preview: async () => {
            const document = await this.client.getDraft(this.range);
            this.previewPanel.show(document);
          },
        },
      );
    }
  }

  private async clearWorkingState(): Promise<void> {
    const confirmed = await vscode.window.showWarningMessage(
      "Discard your review decisions?",
      {
        modal: true,
        detail: "Approvals, edited wording and left-out changes for notes that are not published yet will be forgotten. Releases you already published are kept, and no file in your repository changes.",
      },
      "Discard",
    );
    if (confirmed !== "Discard") {
      return;
    }
    let successMessage: string | undefined;
    await this.runBusy(async () => {
      const result = await this.client.clearWorkingState();
      const document = this.hasSelectedBase() ? await this.client.getDraft(this.range) : undefined;
      const overview = await this.client.getRepositoryOverview();
      this.suggestions = undefined;
      this.statusMessage = `Discarded review decisions for ${result.removed_working_items} ${result.removed_working_items === 1 ? "change" : "changes"}. ${result.preserved_published_items} published ${result.preserved_published_items === 1 ? "note was" : "notes were"} kept.`;
      successMessage = this.statusMessage;
      this.refresh(document, overview, this.client.getModelSettings());
    });
    if (successMessage) {
      await handleNotificationAction(await this.notifySuccess(successMessage, "Open Verlato"));
    }
  }

  private async clearSuggestionCache(): Promise<void> {
    const confirmed = await vscode.window.showWarningMessage(
      "Clear saved suggestions for this workspace?",
      { modal: true, detail: "The next time you ask for wording, the model is asked again." },
      "Clear",
    );
    if (confirmed !== "Clear") {
      return;
    }
    let successMessage: string | undefined;
    await this.runBusy(async () => {
      const result = await this.client.clearSuggestionCache();
      this.statusMessage = `Cleared ${result.removed_entries} saved ${result.removed_entries === 1 ? "suggestion" : "suggestions"}.`;
      successMessage = this.statusMessage;
      this.suggestions = undefined;
      this.refresh(undefined, undefined, this.client.getModelSettings());
    });
    if (successMessage) {
      await handleNotificationAction(await this.notifySuccess(successMessage, "Open Verlato"));
    }
  }

  private async diagnoseOllama(): Promise<void> {
    let successMessage: string | undefined;
    await this.runBusy(async () => {
      const result = await this.client.diagnoseOllama();
      this.ollamaDoctor = result;
      this.statusMessage = `Ollama check: ${result.summary.status} (${String(result.summary.bottleneck).replace(/_/g, " ")}). Details are under “Wording and model”.`;
      successMessage = this.statusMessage;
      this.render();
    }, { errorActions: ["View Activity", "Change Model"] });
    if (successMessage) {
      await handleNotificationAction(await this.notifySuccess(successMessage, "Open Verlato"));
    }
  }

  private async warmupOllama(): Promise<void> {
    let successMessage: string | undefined;
    await this.runBusy(async () => {
      const result = await this.client.warmupOllama();
      this.ollamaDoctor = result;
      this.statusMessage = result.summary.warmed_up
        ? "The model is loaded and ready."
        : `Warm-up finished with status ${result.summary.status}.`;
      successMessage = this.statusMessage;
      this.render();
    }, { errorActions: ["View Activity", "Change Model"] });
    if (successMessage) {
      await handleNotificationAction(await this.notifySuccess(successMessage, "Open Verlato"));
    }
  }

  private async suggest(itemId?: string, cacheMode: "default" | "refresh-cache" = "default"): Promise<void> {
    if (!this.hasSelectedBase()) {
      this.statusMessage = "Pick where the release starts under “Since” first.";
      this.render();
      return;
    }
    let successMessage: string | undefined;
    this.suggestions = undefined;
    this.onDidRefresh?.(this.document, this.overview, this.modelSettings, this.suggestions);
    await this.runBusy(async () => {
      if (!itemId && cacheMode === "default") {
        this.cancelPendingSuggestionWarm();
      }
      const suggestions = await this.client.previewDraftSuggestions(this.range, itemId, (partial) => {
        this.suggestions = partial;
        if (partial.items.length) {
          this.statusMessage = itemId
            ? "A first suggestion is in."
            : `Suggestions for ${partial.items.length} ${partial.items.length === 1 ? "change" : "changes"} so far.`;
        }
        this.render();
        this.onDidRefresh?.(this.document, this.overview, this.modelSettings, this.suggestions);
      }, cacheMode);
      this.suggestions = suggestions;
      this.onDidRefresh?.(this.document, this.overview, this.modelSettings, this.suggestions);
      const generatedCount = suggestions.items[0]?.suggestions.length ?? 0;
      const batchCount = suggestions.batch_count ?? 1;
      const changes = `${suggestions.items.length} ${suggestions.items.length === 1 ? "change" : "changes"}`;
      this.statusMessage = !suggestions.items.length
        ? "The model returned no suggestion. Try again, or choose a different model."
        : itemId
          ? generatedCount === 1 ? "Suggested wording is ready. Use it or dismiss it on the change." : `${generatedCount} suggestions are ready on the change.`
          : batchCount > 1
            ? `Suggested wording is ready for ${changes} (${batchCount} batches).`
            : `Suggested wording is ready for ${changes}.`;
      successMessage = this.statusMessage;
    }, { errorActions: ["View Activity", "Change Model"] });
    if (successMessage) {
      await handleNotificationAction(await this.notifySuccess(successMessage, "Review Suggestions"));
    }
  }

  private async inferConventionalCommit(sha: string): Promise<void> {
    if (!this.hasSelectedBase()) {
      this.statusMessage = "Pick where the release starts under “Since” first.";
      this.render();
      return;
    }
    if (!(await this.confirmTrustedPatchMode())) {
      return;
    }
    let draft: ConventionalCommitDraft | undefined;
    await this.runBusy(async () => {
      draft = await this.client.draftConventionalCommit(this.range, sha);
      this.conventionalCommits = {
        ...this.conventionalCommits,
        [draft.sha || sha]: draft,
        [sha]: draft,
      };
      const nextErrors = { ...this.conventionalCommitErrors };
      delete nextErrors[sha];
      if (draft.sha) {
        delete nextErrors[draft.sha];
      }
      this.conventionalCommitErrors = nextErrors;
      await vscode.env.clipboard.writeText(draft.message);
      this.statusMessage = `Suggested a commit message for ${(draft.sha || sha).slice(0, 7)} and copied it to the clipboard.`;
      this.render();
    }, { errorActions: ["View Activity", "Change Model"] });
    if (draft) {
      await handleNotificationAction(
        await this.notifySuccess("Verlato suggested a commit message and copied it.", "Open Verlato"),
      );
    }
  }

  private async inferAllConventionalCommits(): Promise<void> {
    if (!this.hasSelectedBase()) {
      this.statusMessage = "Pick where the release starts under “Since” first.";
      this.render();
      return;
    }
    if (!(await this.confirmTrustedPatchMode())) {
      return;
    }
    const shas = this.currentDraftCommitShas();
    if (!shas.length) {
      this.statusMessage = "This draft has no commits to suggest messages for.";
      this.render();
      return;
    }
    let completed = 0;
    let failed = 0;
    let finished = false;
    await this.runBusy(async () => {
      for (const sha of shas) {
        this.statusMessage = `Suggesting commit message ${completed + failed + 1} of ${shas.length} (${sha.slice(0, 7)}).`;
        this.render();
        try {
          const draft = await this.client.draftConventionalCommit(this.range, sha);
          this.conventionalCommits = {
            ...this.conventionalCommits,
            [draft.sha || sha]: draft,
            [sha]: draft,
          };
          const nextErrors = { ...this.conventionalCommitErrors };
          delete nextErrors[sha];
          if (draft.sha) {
            delete nextErrors[draft.sha];
          }
          this.conventionalCommitErrors = nextErrors;
          completed += 1;
        } catch (error) {
          const message = error instanceof Error ? error.message : String(error);
          if (message === "Verlato command cancelled.") {
            throw error;
          }
          this.conventionalCommitErrors = {
            ...this.conventionalCommitErrors,
            [sha]: message,
          };
          failed += 1;
        }
        this.render();
      }
      this.statusMessage = failed
        ? `Suggested ${completed} commit ${completed === 1 ? "message" : "messages"}; ${failed} failed. Open “Commits” on a change to see them.`
        : `Suggested ${completed} commit ${completed === 1 ? "message" : "messages"}. Open “Commits” on a change to see them.`;
      finished = true;
    }, { errorActions: ["View Activity", "Change Model"] });
    if (finished) {
      await handleNotificationAction(
        await this.notifySuccess(this.statusMessage || "Verlato suggested commit messages.", "Open Verlato"),
      );
    }
  }

  private async applySuggestion(itemId: string, suggestionIndex: number): Promise<void> {
    if (!this.hasSelectedBase()) {
      this.statusMessage = "Pick where the release starts under “Since” first.";
      this.render();
      return;
    }
    const suggestionItem = this.suggestions?.items.find((item) => item.item_id === itemId);
    const summary = suggestionItem?.suggestions[suggestionIndex];
    if (!summary) {
      return;
    }
    const detail = suggestionItem?.suggestion_details?.find((entry) => entry.summary === summary);
    const feedbackMetadata = this.suggestionFeedbackMetadata(itemId, suggestionIndex);
    await this.runBusy(async () => {
      await this.client.reviewDraftItem(this.range, itemId, {
        summary,
        summaryProvenance: {
          source: "model-suggestion",
          provider: this.suggestions?.provider,
          model: suggestionItem?.provider,
          prompt_sha: suggestionItem?.prompt_sha,
          prompt_profile: this.suggestions?.prompt_profile ?? suggestionItem?.prompt_budget?.profile,
          cache_hit: suggestionItem?.cache?.hit,
          tone: suggestionItem?.tone ?? this.suggestions?.tone ?? this.client.getModelSettings().suggestionTone,
          style_profile: suggestionItem?.style_profile ?? this.suggestions?.style_profile,
          suggestion_index: suggestionIndex,
          similarity_to_current: detail?.similarity_to_current,
          specificity_score: detail?.specificity_score,
          response_metadata: suggestionItem?.provider_metadata,
          source_evidence_count: suggestionItem?.source_evidence?.length ?? 0,
          reasoning_exposed: Boolean(suggestionItem?.provider_reasoning),
        },
      });
      this.skipSuggestion(itemId, false);
      const document = await this.client.getDraft(this.range);
      this.statusMessage = "Used the suggested wording.";
      this.refresh(document, undefined, this.client.getModelSettings());
      this.previewPanel.update(document);
    });
  }

  private skipSuggestion(itemId: string, render = true): void {
    if (!this.suggestions) {
      return;
    }
    this.suggestions = {
      ...this.suggestions,
      items: this.suggestions.items.filter((item) => item.item_id !== itemId),
    };
    if (render) {
      this.render();
    }
    this.onDidRefresh?.(this.document, this.overview, this.modelSettings, this.suggestions);
  }

  private async regenerateSuggestion(itemId: string): Promise<void> {
    this.recordFeedback("suggestion_regenerated", itemId, {
      scope: "item",
      ...this.suggestionFeedbackMetadata(itemId),
    });
    await this.suggest(itemId, "refresh-cache");
  }

  private suggestionFeedbackMetadata(itemId: string, suggestionIndex = 0): Record<string, unknown> {
    const suggestionItem = this.suggestions?.items.find((item) => item.item_id === itemId);
    if (!suggestionItem) {
      return {};
    }
    const summary = suggestionItem.suggestions[suggestionIndex] ?? suggestionItem.suggestions[0];
    const detail = suggestionItem.suggestion_details?.find((entry) => entry.summary === summary)
      ?? suggestionItem.suggestion_details?.[0];
    const metadata: Record<string, unknown> = {
      source: "model-suggestion",
      provider: this.suggestions?.provider,
      model: suggestionItem.provider,
      tone: suggestionItem.tone ?? this.suggestions?.tone ?? this.client.getModelSettings().suggestionTone,
      prompt_profile: this.suggestions?.prompt_profile ?? suggestionItem.prompt_budget?.profile,
      cache_hit: suggestionItem.cache?.hit,
      similarity_to_current: detail?.similarity_to_current,
      specificity_score: detail?.specificity_score,
      source_evidence_count: suggestionItem.source_evidence?.length ?? 0,
    };
    return Object.fromEntries(Object.entries(metadata).filter(([, value]) => value !== undefined));
  }

  private recordFeedback(event: string, itemId: string, metadata: Record<string, unknown> = {}): void {
    this.client.recordFeedback(event, itemId, metadata).catch((error) => {
      const message = error instanceof Error ? error.message : String(error);
      vscode.window.showWarningMessage(`Verlato feedback was not recorded: ${message}`);
    });
  }

  private async setTone(tone: string): Promise<void> {
    this.cancelPendingSuggestionWarm();
    await this.client.updateModelSettings({ suggestionTone: tone });
    this.modelSettings = this.client.getModelSettings();
    this.statusMessage = `New suggestions will use the ${tone} tone.`;
    this.render();
    this.scheduleSuggestionCacheWarm();
  }

  private async markItem(itemId: string, status: "needs-review" | "ready" | "accepted" | "hidden"): Promise<void> {
    if (!this.hasSelectedBase()) {
      this.statusMessage = "Pick where the release starts under “Since” first.";
      this.render();
      return;
    }
    await this.runBusy(async () => {
      await this.client.reviewDraftItem(this.range, itemId, { status });
      const document = await this.client.getDraft(this.range);
      this.statusMessage = undefined;
      this.refresh(document, undefined, this.client.getModelSettings());
      this.previewPanel.update(document);
    });
  }

  private findItem(itemId: string): DraftItem | undefined {
    return this.document?.sections.flatMap((section) => section.items).find((item) => item.id === itemId);
  }

  private async removeFragment(path: string): Promise<void> {
    const folder = vscode.workspace.workspaceFolders?.[0];
    if (!folder || path.startsWith("/") || path.split("/").includes("..")) {
      return;
    }
    const confirmed = await vscode.window.showWarningMessage(
      `Delete the release-note fragment ${fragmentName(path)}?`,
      { modal: true, detail: `${path} is deleted (you can restore it from Source Control). The change it describes goes back to its generated line.` },
      "Delete",
    );
    if (confirmed !== "Delete") {
      return;
    }
    await this.runBusy(async () => {
      await vscode.workspace.fs.delete(vscode.Uri.joinPath(folder.uri, path), { useTrash: true });
      if (this.document && this.hasSelectedBase()) {
        const document = await this.client.getDraft(this.range);
        this.refresh(document, undefined, this.client.getModelSettings());
        this.previewPanel.update(document);
      }
      this.statusMessage = `Deleted the release-note fragment ${path}.`;
    });
  }

  private async editSummary(itemId: string, summary: string): Promise<void> {
    if (!this.hasSelectedBase()) {
      return;
    }
    await this.runBusy(async () => {
      await this.client.reviewDraftItem(this.range, itemId, { summary });
      const document = await this.client.getDraft(this.range);
      this.statusMessage = summary ? undefined : "Went back to the generated wording.";
      this.refresh(document, undefined, this.client.getModelSettings());
      this.previewPanel.update(document);
    });
  }

  private workspaceRelative(filePath: string): string {
    const root = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
    if (!root || !filePath.startsWith(root)) {
      return filePath;
    }
    return filePath.slice(root.length).replace(/^[\\/]+/, "") || filePath;
  }

  private async openWorkspaceFile(relativePath: string): Promise<void> {
    const folder = vscode.workspace.workspaceFolders?.[0];
    const absolute = /^([a-zA-Z]:[\\/]|[\\/])/.test(relativePath);
    const uri = folder && !absolute ? vscode.Uri.joinPath(folder.uri, relativePath) : vscode.Uri.file(relativePath);
    const document = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(document, { preview: false });
  }

  private async runAllowedCommand(command: string, query?: string): Promise<void> {
    const allowed = new Set([
      "verlato.openActivity",
      "verlato.openSettings",
      "verlato.openWalkthrough",
      "verlato.downloadRuntime",
      "verlato.showSemanticEngine",
      "verlato.showServiceInfo",
      "git.init",
      "vscode.openFolder",
    ]);
    if (!allowed.has(command)) {
      return;
    }
    if (command === "verlato.openSettings" && query) {
      await vscode.commands.executeCommand("workbench.action.openSettings", query);
      return;
    }
    await vscode.commands.executeCommand(command);
  }

  private async openPrompt(itemId: string): Promise<void> {
    if (!this.hasSelectedBase()) {
      this.statusMessage = "Pick where the release starts under “Since” first.";
      this.render();
      return;
    }
    await this.runBusy(async () => {
      const promptPreview = await this.client.getModelPrompt(this.range, itemId);
      await vscode.env.clipboard.writeText(promptPreview.prompt);
      const document = await vscode.workspace.openTextDocument({
        content: [
          "# Verlato Model Prompt",
          "",
          `Item: ${promptPreview.title}`,
          `Provider Hint: ${promptPreview.provider}`,
          "",
          `Privacy: ${promptPreview.privacy?.mode ?? "metadata-only"}`,
          `Patch chars sent: ${promptPreview.privacy?.raw_patch_chars_sent ?? 0}`,
          "",
          "## AI Request",
          "",
          "```json",
          JSON.stringify(promptPreview.ai_request ?? {}, null, 2),
          "```",
          "",
          "## Prompt",
          "",
          promptPreview.prompt,
        ].join("\n"),
        language: "markdown",
      });
      await vscode.window.showTextDocument(document, vscode.ViewColumn.Beside, true);
    });
  }

  private async togglePromptPayloads(): Promise<void> {
    const next = !this.client.getModelSettings().includePromptPayloads;
    await this.client.updateModelSettings({ includePromptPayloads: next });
    this.modelSettings = this.client.getModelSettings();
    this.statusMessage = next
      ? "From now on the Activity Log shows the full text sent to and received from the model."
      : "The Activity Log no longer shows model prompts.";
    this.render();
  }

  private async toggleReasoningPayloads(): Promise<void> {
    const next = !this.client.getModelSettings().includeReasoningPayloads;
    await this.client.updateModelSettings({ includeReasoningPayloads: next });
    this.modelSettings = this.client.getModelSettings();
    this.statusMessage = next
      ? "From now on the model's reasoning is shown when the provider exposes it."
      : "The model's reasoning is hidden.";
    this.render();
  }

  private async togglePayloadRedaction(): Promise<void> {
    const next = !this.client.getModelSettings().redactPayloads;
    await this.client.updateModelSettings({ redactPayloads: next });
    this.modelSettings = this.client.getModelSettings();
    this.statusMessage = next
      ? "Likely secrets are hidden in logged prompts."
      : "Logged prompts are no longer redacted. Turn this back on when you finish debugging.";
    this.render();
  }

  private async copyText(text: string, label?: string): Promise<void> {
    if (!text) {
      return;
    }
    await vscode.env.clipboard.writeText(text);
    this.statusMessage = `Copied the ${label || "text"} to the clipboard.`;
    this.render();
  }

  private async runBusy(
    task: () => Promise<void>,
    options: { errorActions?: NotificationAction[]; quiet?: boolean } = {},
  ): Promise<void> {
    let errorNotificationMessage: string | undefined;
    this.busy = true;
    this.errorMessage = undefined;
    this.render();
    try {
      await task();
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      if (message === "Verlato command cancelled.") {
        this.statusMessage = "Stopped.";
      } else {
        this.errorMessage = message;
        errorNotificationMessage = message;
      }
    } finally {
      this.busy = false;
      this.render();
    }
    // The view shows the error with what to do next; a toast is only for when it is out of sight.
    if (errorNotificationMessage && !options.quiet && !this.view?.visible) {
      const actions = options.errorActions ?? ["View Activity"];
      await handleNotificationAction(await showErrorNotification(errorNotificationMessage, ...actions));
    }
  }

  private cancelCurrentOperation(): void {
    if (!this.busy) {
      return;
    }
    this.statusMessage = "Stopping…";
    this.client.cancelActiveCommands();
    this.render();
  }

  private scheduleSuggestionCacheWarm(): void {
    const request = this.buildSuggestionWarmRequest();
    if (!request) {
      this.cancelPendingSuggestionWarm();
      return;
    }
    if (
      request.signature === this.lastSuggestionWarmSignature ||
      request.signature === this.activeSuggestionWarm?.signature ||
      request.signature === this.pendingSuggestionWarm?.signature
    ) {
      return;
    }
    this.pendingSuggestionWarm = request;
    if (this.suggestionWarmTimer) {
      clearTimeout(this.suggestionWarmTimer);
    }
    this.suggestionWarmTimer = setTimeout(() => {
      this.suggestionWarmTimer = undefined;
      void this.startPendingSuggestionWarm();
    }, SUGGESTION_CACHE_WARM_DELAY_MS);
  }

  private cancelPendingSuggestionWarm(): void {
    if (this.suggestionWarmTimer) {
      clearTimeout(this.suggestionWarmTimer);
      this.suggestionWarmTimer = undefined;
    }
    this.pendingSuggestionWarm = undefined;
  }

  private async startPendingSuggestionWarm(): Promise<void> {
    const request = this.pendingSuggestionWarm;
    if (!request) {
      return;
    }
    if (this.activeSuggestionWarm) {
      return;
    }
    this.pendingSuggestionWarm = undefined;
    const promise = this.runSuggestionWarm(request);
    this.activeSuggestionWarm = { signature: request.signature, promise };
    await promise;
  }

  private async runSuggestionWarm(request: SuggestionWarmRequest): Promise<void> {
    this.statusMessage = "Preparing suggestions in the background…";
    this.render();
    try {
      const result = await this.client.warmDraftSuggestionCache(request.range);
      const current = this.buildSuggestionWarmRequest();
      if (current?.signature === request.signature) {
        this.lastSuggestionWarmSignature = request.signature;
        this.statusMessage = `Suggestions are prepared for ${result.items.length} ${result.items.length === 1 ? "change" : "changes"}.`;
        this.render();
      }
    } catch {
      const current = this.buildSuggestionWarmRequest();
      if (current?.signature === request.signature) {
        this.statusMessage = "Preparing suggestions did not finish. Asking for wording will still work.";
        this.render();
      }
    } finally {
      if (this.activeSuggestionWarm?.signature === request.signature) {
        this.activeSuggestionWarm = undefined;
      }
      if (this.pendingSuggestionWarm) {
        void this.startPendingSuggestionWarm();
      }
    }
  }

  private async waitForMatchingSuggestionWarm(): Promise<void> {
    const request = this.buildSuggestionWarmRequest();
    const active = this.activeSuggestionWarm;
    if (!request || !active || active.signature !== request.signature) {
      return;
    }
    this.statusMessage = "Finishing suggestion cache warm before rendering suggestions...";
    this.render();
    await active.promise;
  }

  private buildSuggestionWarmRequest(): SuggestionWarmRequest | undefined {
    const document = this.document;
    const settings = this.client.getModelSettings();
    this.modelSettings = settings;
    if (
      !document ||
      document.item_count < 1 ||
      settings.provider !== "ollama" ||
      !settings.suggestionAutoWarmCache ||
      !this.hasSelectedBase()
    ) {
      return undefined;
    }
    const range = {
      base: this.range.base,
      head: this.range.head || "HEAD",
      version: this.range.version || document.version,
    };
    const signature = JSON.stringify({
      base: range.base,
      head: range.head,
      provider: settings.provider,
      model: settings.model,
      suggestionModel: settings.suggestionModel,
      endpoint: settings.endpoint,
      count: settings.suggestionCount,
      parallelism: settings.suggestionParallelism,
      batchSize: settings.suggestionBatchSize,
      strategy: settings.suggestionStrategy,
      promptProfile: settings.suggestionPromptProfile,
      tone: settings.suggestionTone,
      styleGuidance: settings.styleGuidance,
      projectVocabulary: settings.projectVocabulary,
      bannedPhrases: settings.bannedPhrases,
      specificityFloor: settings.specificityFloor,
      itemCount: document.item_count,
    });
    return { signature, range, itemCount: document.item_count };
  }

  private cancelRequest(requestId: number): void {
    this.statusMessage = "Stopping…";
    this.client.cancelCommand(requestId);
    this.render();
  }

  private hasSelectedBase(): boolean {
    return this.range.base.trim().length > 0;
  }

  private currentDraftCommitShas(): string[] {
    const seen = new Set<string>();
    const shas: string[] = [];
    for (const section of this.document?.sections ?? []) {
      for (const item of section.items ?? []) {
        for (const sha of item.commit_shas ?? []) {
          if (!sha || seen.has(sha)) {
            continue;
          }
          seen.add(sha);
          shas.push(sha);
        }
      }
    }
    return shas;
  }

  private render(): void {
    if (this.pendingRender) {
      clearTimeout(this.pendingRender);
      this.pendingRender = undefined;
    }
    if (!this.view) {
      return;
    }
    this.view.webview.html = buildReleaseControlHtml({
      appearance: vscode.workspace.getConfiguration("verlato").get<string>("appearance", "verlato"),
      document: this.document,
      overview: this.overview,
      modelSettings: this.modelSettings,
      range: this.range,
      busy: this.busy,
      suggestions: this.suggestions,
      conventionalCommits: this.conventionalCommits,
      conventionalCommitErrors: this.conventionalCommitErrors,
      ollamaDoctor: this.ollamaDoctor,
      mcpServerStatus: this.mcpServerStatus,
      requests: this.requests,
      statusMessage: this.statusMessage,
      errorMessage: this.errorMessage,
      lastAppliedPath: this.lastAppliedPath,
    }, {
      webviewElementsScriptUri: this.view.webview.asWebviewUri(
        vscode.Uri.joinPath(this.extensionUri, "media", "vendor", "vscode-elements.bundled.js"),
      ).toString(),
    });
  }

  private scheduleRender(): void {
    if (this.pendingRender) {
      return;
    }
    this.pendingRender = setTimeout(() => {
      this.pendingRender = undefined;
      this.render();
    }, 250);
  }
}

type ViewMessage = {
  type: string;
  base?: string;
  head?: string;
  version?: string;
  target?: "changelog" | "github-release";
  itemId?: string;
  status?: "needs-review" | "ready" | "accepted" | "hidden";
  ref?: string;
  sha?: string;
  slot?: "base" | "head";
  suggestionIndex?: number;
  requestId?: number;
  text?: string;
  label?: string;
  tone?: string;
  command?: string;
  query?: string;
  path?: string;
};

interface SuggestionWarmRequest {
  signature: string;
  range: DraftRangeRequest;
  itemCount: number;
}
