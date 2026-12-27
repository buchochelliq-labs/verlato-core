import * as vscode from "vscode";

import { VerlatoClient } from "../client/verlatoClient";
import { DraftDocument, DraftItem, DraftPromptPreview, DraftRangeRequest, ModelSettings, RepositoryOverview } from "../client/types";
import { McpServerController, revealMcpConfig } from "../mcpServer";
import { handleNotificationAction, showErrorNotification, showSuccessNotification } from "../notifications";
import { PreviewPanel } from "../webview/previewPanel";

interface ReleaseViewState {
  refresh(document?: DraftDocument, overview?: RepositoryOverview, modelSettings?: ModelSettings): void;
  getDocument(): DraftDocument | undefined;
}

/** What the commands need from the Release Notes view, which owns the range and the draft. */
export interface ReleaseNotesController {
  draft(range?: DraftRangeRequest, showPreview?: boolean): Promise<void>;
  preview(): Promise<void>;
  refreshAll(): Promise<void>;
  reloadDraft(): Promise<void>;
  applyTo(target: "changelog" | "github-release"): Promise<void>;
  discardReviewDecisions(): Promise<void>;
  useRef(ref: string, slot: "base" | "head"): void;
  addFragment(itemId?: string): Promise<void>;
}

type DraftItemNode = { item: DraftItem };

interface GitExtension {
  getAPI(version: 1): GitAPI;
}

interface GitAPI {
  repositories: GitRepository[];
  getRepository(uri: vscode.Uri): GitRepository | null;
  toGitUri(uri: vscode.Uri, ref: string): vscode.Uri;
}

interface GitRepository {
  getCommit(ref: string): Promise<GitCommit>;
  diffBetweenWithStats(ref1: string, ref2: string): Promise<GitDiffChange[]>;
}

interface GitCommit {
  hash: string;
  message: string;
  parents: string[];
  authorDate?: Date;
  authorName?: string;
  authorEmail?: string;
}

interface GitDiffChange {
  uri: vscode.Uri;
  originalUri?: vscode.Uri;
}

export function registerCommands(
  context: vscode.ExtensionContext,
  client: VerlatoClient,
  treeProvider: ReleaseViewState,
  previewPanel: PreviewPanel,
  mcpServer: McpServerController | undefined,
  releaseNotes: ReleaseNotesController,
): void {
  const itemCommand = (
    command: string,
    placeHolder: string,
    filter: (item: DraftItem) => boolean,
    run: (node: DraftItemNode) => Promise<void>,
  ) => vscode.commands.registerCommand(command, async (node?: DraftItemNode) => {
    const target = node ?? await pickDraftItem(treeProvider.getDocument(), placeHolder, filter);
    if (target) {
      await run(target);
    }
  });
  const setStatus = (status: "needs-review" | "ready" | "accepted" | "hidden") =>
    (node: DraftItemNode) => updateItemReviewState(client, treeProvider, previewPanel, node, { status });
  const shown = (item: DraftItem) => !item.hidden;

  context.subscriptions.push(
    vscode.commands.registerCommand("verlato.scanRepository", () => releaseNotes.draft()),
    vscode.commands.registerCommand("verlato.draftForRange", async () => {
      const request = await promptForRange(client);
      if (request) {
        await releaseNotes.draft(request);
      }
    }),
    vscode.commands.registerCommand("verlato.previewReleaseNotes", () => releaseNotes.preview()),
    vscode.commands.registerCommand("verlato.refreshRepository", () => releaseNotes.refreshAll()),
    vscode.commands.registerCommand("verlato.refreshItems", () => releaseNotes.reloadDraft()),
    vscode.commands.registerCommand("verlato.applyToChangelog", () => releaseNotes.applyTo("changelog")),
    vscode.commands.registerCommand("verlato.applyToReleaseFile", () => releaseNotes.applyTo("github-release")),
    vscode.commands.registerCommand("verlato.clearWorkingState", () => releaseNotes.discardReviewDecisions()),
    vscode.commands.registerCommand("verlato.addFragment", (target?: string | DraftItemNode) => {
      return releaseNotes.addFragment(typeof target === "string" ? target : target?.item?.id);
    }),
    vscode.commands.registerCommand("verlato.openCommit", async (target?: string | { sha?: string }) => {
      await openCommit(typeof target === "string" ? target : target?.sha);
    }),
    vscode.commands.registerCommand("verlato.useAsBase", async (node?: { ref?: string }) => {
      if (node?.ref) {
        releaseNotes.useRef(node.ref, "base");
        await releaseNotes.draft();
      }
    }),
    vscode.commands.registerCommand("verlato.useAsHead", async (node?: { ref?: string }) => {
      if (node?.ref) {
        releaseNotes.useRef(node.ref, "head");
        await releaseNotes.draft();
      }
    }),
    itemCommand("verlato.acceptItem", "Approve which change?", (item) => shown(item) && item.status !== "accepted", setStatus("accepted")),
    itemCommand("verlato.markItemReady", "Mark which change as ready?", (item) => shown(item) && item.status !== "ready", setStatus("ready")),
    itemCommand("verlato.markItemNeedsReview", "Mark which change as needs review?", (item) => shown(item) && item.status !== "needs-review", setStatus("needs-review")),
    itemCommand("verlato.hideItem", "Leave which change out of the notes?", shown, setStatus("hidden")),
    itemCommand("verlato.unhideItem", "Put which change back into the notes?", (item) => item.hidden, setStatus("needs-review")),
    itemCommand("verlato.editItemSummary", "Edit the wording of which change?", shown, async (node) => {
      const summary = await vscode.window.showInputBox({
        title: "Edit release note wording",
        prompt: `The line for “${node.item.title}” as it will appear in the notes`,
        value: node.item.edited_summary ?? node.item.summary,
        validateInput: (value) => value.trim() ? undefined : "The line cannot be empty. Leave the change out of the notes instead.",
      });
      if (summary !== undefined) {
        await updateItemReviewState(client, treeProvider, previewPanel, node, { summary: summary.trim() });
      }
    }),
    itemCommand("verlato.resetItemSummary", "Go back to the generated wording for which change?", (item) => Boolean(item.edited_summary), (node) =>
      updateItemReviewState(client, treeProvider, previewPanel, node, { summary: "" })),
    itemCommand("verlato.suggestItemSummary", "Suggest wording for which change?", shown, (node) =>
      suggestItemSummary(client, treeProvider, previewPanel, node)),
    itemCommand("verlato.requestModelInput", "Show the model prompt for which change?", () => true, (node) =>
      requestModelInput(client, treeProvider, previewPanel, node)),
    vscode.commands.registerCommand("verlato.showServiceInfo", async () => {
      const info = client.getDiagnosticInfo();
      const action = await vscode.window.showInformationMessage("Verlato diagnostics", { modal: true, detail: info }, "Copy");
      if (action === "Copy") {
        await vscode.env.clipboard.writeText(info);
      }
    }),
    vscode.commands.registerCommand("verlato.showSemanticEngine", async () => {
      await showSemanticEngineStatus(client);
    }),
    vscode.commands.registerCommand("verlato.startMcpServer", async () => {
      await startMcpServer(mcpServer);
    }),
    vscode.commands.registerCommand("verlato.changeModel", async () => {
      await changeModelSettings(client, treeProvider);
    }),
    vscode.commands.registerCommand("verlato.openSettings", async () => {
      await vscode.commands.executeCommand("workbench.action.openSettings", `@ext:${context.extension.id}`);
    }),
    vscode.commands.registerCommand("verlato.openWalkthrough", async () => {
      await vscode.commands.executeCommand("workbench.action.openWalkthrough", `${context.extension.id}#verlato.getStarted`, false);
    }),
  );
}

const STATUS_NAMES: Record<string, string> = {
  "needs-review": "Needs review",
  ready: "Ready",
  accepted: "Approved",
  edited: "Edited",
  hidden: "Left out",
};

/** Ask which change a command applies to, when it was run from the Command Palette. */
async function pickDraftItem(
  document: DraftDocument | undefined,
  placeHolder: string,
  filter: (item: DraftItem) => boolean,
): Promise<DraftItemNode | undefined> {
  if (!document) {
    const action = await vscode.window.showInformationMessage(
      "There is no draft yet. Draft release notes first, then pick a change.",
      "Draft Release Notes",
    );
    if (action === "Draft Release Notes") {
      await vscode.commands.executeCommand("verlato.scanRepository");
    }
    return undefined;
  }
  const items = document.sections.flatMap((section) => section.items.filter(filter).map((item) => ({ section: section.title, item })));
  if (!items.length) {
    void vscode.window.showInformationMessage("No change in this draft fits that action.");
    return undefined;
  }
  const picked = await vscode.window.showQuickPick(
    items.map(({ section, item }) => ({
      label: item.summary,
      description: `${section}, ${STATUS_NAMES[item.hidden ? "hidden" : item.status] ?? item.status}`,
      detail: item.title,
      item,
    })),
    { title: `Verlato: ${document.version}`, placeHolder, matchOnDescription: true, matchOnDetail: true },
  );
  return picked ? { item: picked.item } : undefined;
}

async function showSemanticEngineStatus(client: VerlatoClient): Promise<void> {
  const status = await client.getEngineStatus();
  if (status.engine === "git") {
    const action = await vscode.window.showInformationMessage(
      "Verlato is reading plain git patches. Switch to IntentumDiff so it understands which functions and classes changed.",
      "Use IntentumDiff",
    );
    if (action === "Use IntentumDiff") {
      await vscode.workspace.getConfiguration("verlato").update("diffEngine", "intentumdiff", vscode.ConfigurationTarget.Workspace);
    }
    return;
  }
  if (status.available) {
    void vscode.window.showInformationMessage(
      `IntentumDiff ${status.version ?? ""} is working. Reviewed commits are remembered in ${status.semantic_cache_path ?? ".verlato_semantic_cache.json"}.`,
    );
    return;
  }
  await handleNotificationAction(
    await showErrorNotification(status.error ?? "The IntentumDiff engine is not available."),
  );
}

async function startMcpServer(mcpServer: McpServerController | undefined): Promise<void> {
  const status = await mcpServer?.start();
  const action = await vscode.window.showInformationMessage(
    status?.state === "running"
      ? "The Verlato MCP server is running in a terminal. Copilot and other MCP clients start their own copy from .vscode/mcp.json, so keep that file in place."
      : "The MCP server could not be started from this window.",
    "Open mcp.json",
  );
  if (action === "Open mcp.json") {
    await revealMcpConfig(vscode.workspace.workspaceFolders?.[0]);
  }
}

async function openCommit(sha: string | undefined): Promise<void> {
  if (!sha) {
    return;
  }
  try {
    await vscode.commands.executeCommand("git.showCommit", sha);
    return;
  } catch {
    // Older VS Code builds do not expose a commit-detail command. Fall back to the built-in Git API.
  }

  try {
    const git = await getWorkspaceGitRepository();
    if (!git) {
      await vscode.window.showWarningMessage("VS Code's Git extension is not available in this workspace, so the commit cannot be opened.");
      return;
    }
    const { api, repository } = git;
    const commit = await repository.getCommit(sha);
    if (await openCommitDiff(api, repository, commit)) {
      return;
    }
    await showCommitDetails(commit);
  } catch (error) {
    await vscode.window.showErrorMessage(`Unable to open commit ${sha}: ${error instanceof Error ? error.message : String(error)}`);
  }
}

async function getWorkspaceGitRepository(): Promise<{ api: GitAPI; repository: GitRepository } | undefined> {
  const extension = vscode.extensions.getExtension<GitExtension>("vscode.git");
  const git = await extension?.activate();
  const api = git?.getAPI(1);
  const folder = vscode.workspace.workspaceFolders?.[0];
  if (!api || !folder) {
    return undefined;
  }
  const repository = api.getRepository(folder.uri) ?? api.repositories[0];
  return repository ? { api, repository } : undefined;
}

async function openCommitDiff(api: GitAPI, repository: GitRepository, commit: GitCommit): Promise<boolean> {
  const parent = commit.parents[0];
  if (!parent) {
    return false;
  }
  const changes = await repository.diffBetweenWithStats(parent, commit.hash);
  if (!changes.length) {
    return false;
  }
  await vscode.commands.executeCommand("_workbench.openMultiDiffEditor", {
    title: commit.message.split(/\r?\n/, 1)[0] || commit.hash,
    resources: changes.map((change) => ({
      originalUri: api.toGitUri(change.originalUri ?? change.uri, parent),
      modifiedUri: api.toGitUri(change.uri, commit.hash),
    })),
  });
  return true;
}

async function showCommitDetails(commit: GitCommit): Promise<void> {
  const content = [
    `# Commit ${commit.hash}`,
    ``,
    commit.message,
    ``,
    `Author: ${formatAuthor(commit)}`,
    `Date: ${commit.authorDate?.toLocaleString() ?? "unknown"}`,
    `Parents: ${commit.parents.join(", ") || "none"}`,
  ].join("\n");
  const document = await vscode.workspace.openTextDocument({ content, language: "markdown" });
  await vscode.window.showTextDocument(document, vscode.ViewColumn.Beside, true);
}

function formatAuthor(commit: GitCommit): string {
  if (commit.authorName && commit.authorEmail) {
    return `${commit.authorName} <${commit.authorEmail}>`;
  }
  return commit.authorName ?? commit.authorEmail ?? "unknown";
}

async function suggestItemSummary(
  client: VerlatoClient,
  treeProvider: ReleaseViewState,
  previewPanel: PreviewPanel,
  node: DraftItemNode | undefined,
): Promise<void> {
  if (!node) {
    return;
  }
  const document = treeProvider.getDocument();
  if (!document) {
    return;
  }
  const request: DraftRangeRequest = {
    base: document.base_ref,
    head: document.head_ref,
    version: document.version,
  };
  try {
    const preview = await vscode.window.withProgress(
      {
        location: vscode.ProgressLocation.Notification,
        title: `Asking the model to reword “${node.item.title}”`,
        cancellable: false,
      },
      async () => client.previewDraftSuggestions(request, node.item.id),
    );
    const suggestions = preview.items[0]?.suggestions ?? [];
    const picked = await vscode.window.showQuickPick(
      suggestions.map((summary, index) => ({ label: summary, description: index === 0 ? "best" : undefined })),
      {
        title: "Suggested wording",
        placeHolder: suggestions.length === 1 ? "Press Enter to use this wording, Esc to keep the current one" : "Pick the wording to use, or Esc to keep the current one",
      },
    );
    if (!picked) {
      return;
    }
    await updateItemReviewState(client, treeProvider, previewPanel, node, { summary: picked.label });
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    await handleNotificationAction(await showErrorNotification(message, "View Activity", "Change Model"));
  }
}

async function requestModelInput(
  client: VerlatoClient,
  treeProvider: ReleaseViewState,
  previewPanel: PreviewPanel,
  node: DraftItemNode | undefined,
): Promise<void> {
  if (!node) {
    return;
  }
  const document = treeProvider.getDocument();
  if (!document) {
    return;
  }
  const request: DraftRangeRequest = {
    base: document.base_ref,
    head: document.head_ref,
    version: document.version,
  };
  try {
    const promptPreview = await vscode.window.withProgress(
      {
        location: vscode.ProgressLocation.Notification,
        title: `Preparing the model prompt for “${node.item.title}”`,
        cancellable: false,
      },
      async () => client.getModelPrompt(request, node.item.id),
    );
    await showPromptPreview(promptPreview);
  } catch (error) {
    await handleNotificationAction(
      await showErrorNotification(error instanceof Error ? error.message : String(error), "View Activity"),
    );
    return;
  }
  await handleNotificationAction(
    await showSuccessNotification("The prompt is open beside your editor and copied to the clipboard. Nothing was sent to a model."),
  );
}

async function promptForRange(client: VerlatoClient): Promise<DraftRangeRequest | undefined> {
  const overview = await client.getRepositoryOverview();
  const custom = { label: "$(edit) Type a ref...", description: "any tag, branch or commit", ref: "" };
  const refPick = await vscode.window.showQuickPick(
    [
      ...overview.tags.slice(0, 10).map((tag) => ({ label: `$(tag) ${tag.name}`, description: "tag", ref: tag.name })),
      ...overview.branches.slice(0, 10).map((branch) => ({ label: `$(git-branch) ${branch.name}`, description: "branch", ref: branch.name })),
      ...overview.commits.slice(0, 10).map((commit) => ({
        label: `$(git-commit) ${commit.sha.slice(0, 7)}`,
        description: commit.subject,
        ref: commit.sha,
      })),
      custom,
    ],
    {
      title: "Draft release notes (1 of 2)",
      placeHolder: "Since which release? Pick where the previous release ended",
      matchOnDescription: true,
    },
  );
  if (!refPick) {
    return undefined;
  }
  const base = refPick.ref || await vscode.window.showInputBox({
    title: "Draft release notes (1 of 2)",
    prompt: "The tag, branch or commit where the previous release ended",
    placeHolder: "v1.0.0",
  });
  if (!base) {
    return undefined;
  }
  const version = await vscode.window.showInputBox({
    title: "Draft release notes (2 of 2)",
    prompt: "What is this release called? Notes cover everything up to your current commit (HEAD).",
    placeHolder: "v1.1.0",
    value: "Unreleased",
  });
  if (version === undefined) {
    return undefined;
  }
  return { base, head: "HEAD", version: version || "Unreleased" };
}

const PROVIDERS: { id: string; label: string; detail: string }[] = [
  { id: "ollama", label: "Ollama", detail: "A model running on this machine. Nothing leaves it." },
  { id: "github-copilot", label: "GitHub Models", detail: "Uses your GitHub sign-in from VS Code." },
  { id: "claude-code", label: "Claude Code CLI", detail: "Uses the claude command-line tool installed on this machine." },
  { id: "codex-cli", label: "Codex CLI", detail: "Uses the codex command-line tool installed on this machine." },
  { id: "litellm", label: "LiteLLM", detail: "Any provider behind a LiteLLM endpoint you configured." },
  { id: "plugin", label: "Model plugin", detail: "A Verlato model plugin installed alongside the runtime." },
  { id: "configured", label: "From verlato.json", detail: "Whatever verlato.json or your environment variables say." },
  { id: "stub", label: "No model", detail: "Keep Verlato's built-in wording. Reword will have nothing to suggest." },
  { id: "mock", label: "Demo model", detail: "Fixed, fake answers. Useful for trying the workflow." },
];

/**
 * Choose where suggested wording comes from: one pick, plus the model name for Ollama.
 * Everything else about models (privacy, batching, prompt size) is in the Settings editor.
 */
async function changeModelSettings(
  client: VerlatoClient,
  treeProvider: ReleaseViewState,
): Promise<void> {
  const current = client.getModelSettings();
  const settingsItem = { label: "$(gear) More model settings...", detail: "Privacy, endpoint, timeouts, batching and prompt size.", id: "" };
  const picked = await vscode.window.showQuickPick(
    [
      ...PROVIDERS.map((provider) => ({
        label: provider.label,
        description: provider.id === current.provider ? "current" : undefined,
        detail: provider.detail,
        id: provider.id,
      })),
      { label: "", kind: vscode.QuickPickItemKind.Separator, id: "" },
      settingsItem,
    ],
    {
      title: "Choose AI model",
      placeHolder: "Where should suggested wording come from? Drafting itself never needs a model.",
      matchOnDetail: true,
    },
  );
  if (!picked) {
    return;
  }
  if (picked === settingsItem) {
    await vscode.commands.executeCommand("workbench.action.openSettings", "verlato.modelProvider");
    return;
  }

  let model = current.model;
  let suggestionModel = current.suggestionModel;
  if (picked.id === "ollama") {
    const nextModel = await vscode.window.showInputBox({
      title: "Choose AI model",
      prompt: "Which Ollama model? It must already be pulled (see “ollama list”).",
      value: current.model || "gemma4:latest",
      placeHolder: "gemma4:latest",
    });
    if (!nextModel) {
      return;
    }
    model = nextModel.trim();
    // A separate suggestion model, when one is configured, is what Reword actually uses, so
    // choosing a model here must not leave it silently pointing at the old one.
    const override = current.suggestionModel.trim();
    if (override && override !== model) {
      const useNew = { label: `Use ${model} for suggested wording too`, detail: `Clears the separate suggestion model (${override}).` };
      const keep = { label: `Keep ${override} for suggested wording`, detail: `${model} is used for everything else a model does.` };
      const choice = await vscode.window.showQuickPick([useNew, keep], {
        title: "Choose AI model",
        placeHolder: `A separate suggestion model is configured: ${override}`,
      });
      if (!choice) {
        return;
      }
      suggestionModel = choice === useNew ? "" : override;
    }
  }

  await client.updateModelSettings({ provider: picked.id, model, suggestionModel });
  await client.initialize();
  treeProvider.refresh(undefined, undefined, client.getModelSettings());
  await handleNotificationAction(
    await showSuccessNotification(
      `Suggested wording now comes from ${picked.label}${picked.id === "ollama" ? ` (${suggestionModel.trim() || model})` : ""}.`,
      "Open Verlato",
    ),
  );
}

async function updateItemReviewState(
  client: VerlatoClient,
  treeProvider: ReleaseViewState,
  previewPanel: PreviewPanel,
  node: DraftItemNode | undefined,
  update: { status?: "needs-review" | "ready" | "accepted" | "hidden"; summary?: string },
): Promise<void> {
  if (!node) {
    return;
  }
  const document = treeProvider.getDocument();
  if (!document) {
    return;
  }
  const request: DraftRangeRequest = {
    base: document.base_ref,
    head: document.head_ref,
    version: document.version,
  };
  await client.reviewDraftItem(request, node.item.id, update);
  const nextDocument = await client.getDraft(request);
  treeProvider.refresh(nextDocument);
  previewPanel.update(nextDocument);
}

async function showPromptPreview(promptPreview: DraftPromptPreview): Promise<void> {
  const content = [
    `# Verlato Model Prompt`,
    ``,
    `Item: ${promptPreview.title}`,
    `Item ID: ${promptPreview.item_id}`,
    `Provider Hint: ${promptPreview.provider}`,
    `Privacy: ${promptPreview.privacy?.mode ?? "metadata-only"}`,
    `Patch chars sent: ${promptPreview.privacy?.raw_patch_chars_sent ?? 0}`,
    ``,
    `## AI Request`,
    ``,
    "```json",
    JSON.stringify(promptPreview.ai_request ?? {}, null, 2),
    "```",
    ``,
    `## Prompt`,
    ``,
    promptPreview.prompt,
    ``,
    `Verlato has not sent this prompt anywhere. It is here so you can see exactly what a model would receive.`,
  ].join("\n");
  await vscode.env.clipboard.writeText(promptPreview.prompt);
  const document = await vscode.workspace.openTextDocument({
    content,
    language: "markdown",
  });
  await vscode.window.showTextDocument(document, vscode.ViewColumn.Beside, true);
}
