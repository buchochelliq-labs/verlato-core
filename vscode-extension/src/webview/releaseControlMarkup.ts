import type {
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
  RepositoryCommit,
  RepositoryOverview,
  RepositoryPullRequest,
  SemanticEvidence,
} from "../client/types";
import { canDescribe, fragmentName, fragmentPaths, isStandaloneFragment } from "../fragments";
import { controlScript } from "./controlScript";
import { viewStyles } from "./viewStyles";

/** The base of a range from the start of history (Verlato's `--from-root`; the root commit included). */
export const ROOT_BASE = "(root)";

/** "verlato": Verlato's own palette (the default). "editor": follow the VS Code colour theme. */
export type ViewAppearance = "verlato" | "editor";

function themeAttribute(appearance: ViewAppearance | string | undefined): string {
  return ` data-theme="${appearance === "editor" ? "editor" : "verlato"}"`;
}

export interface ReleaseControlRenderState {
  appearance?: ViewAppearance | string;
  document?: DraftDocument;
  overview?: RepositoryOverview;
  modelSettings: ModelSettings;
  range: DraftRangeRequest;
  busy: boolean;
  suggestions?: DraftSuggestionPreview;
  conventionalCommits?: Record<string, ConventionalCommitDraft>;
  conventionalCommitErrors?: Record<string, string>;
  ollamaDoctor?: OllamaDoctorResult;
  mcpServerStatus?: McpServerStatus;
  requests?: CommandRequestSnapshot[];
  statusMessage?: string;
  errorMessage?: string;
  /** The file the notes were last written to, offered as "Open file" in the status notice. */
  lastAppliedPath?: string;
}

export interface ReleaseActivityRenderState {
  appearance?: ViewAppearance | string;
  requests: CommandRequestSnapshot[];
}

export interface ReleaseReleasesRenderState {
  appearance?: ViewAppearance | string;
  document?: DraftDocument;
  overview?: RepositoryOverview;
  suggestions?: DraftSuggestionPreview;
}

export interface ReleaseControlAssets {
  webviewElementsScriptUri?: string;
}

interface ActiveOperationProgress {
  kind: "scan" | "suggest" | "apply" | "refresh" | "command";
  label: string;
  detail: string;
  subheading?: string;
  progressText?: string;
  progressValue?: number;
  progressMax?: number;
  requestId?: number;
  isModelWork: boolean;
}

/** How a draft item's review status is shown to people. */
export const STATUS_LABELS: Record<string, string> = {
  "needs-review": "Needs review",
  ready: "Ready",
  accepted: "Approved",
  edited: "Edited",
  hidden: "Left out",
};

const TONE_LABELS: [string, string][] = [
  ["release-note", "Release note"],
  ["concise", "Concise"],
  ["technical", "Technical"],
  ["customer-facing", "Customer-facing"],
];

const PRIVACY_LABELS: Record<string, string> = {
  "metadata-only": "Models see a summary of each change, never your code",
  "local-summary-then-ai": "Local models may read patches; remote models see summaries",
  "trusted-provider-patch": "Approved providers may receive raw patches",
};

type ItemGroup = "review" | "done" | "hidden";

function itemGroup(item: DraftItem): ItemGroup {
  if (item.hidden || item.status === "hidden") {
    return "hidden";
  }
  return item.status === "needs-review" ? "review" : "done";
}

/** Escape text for HTML and show `backticked` names as code, the way the changelog will. */
function renderProse(value: string): string {
  return escapeHtml(value).replace(/`([^`\n]+)`/g, "<code>$1</code>");
}

function plural(count: number, one: string, many = `${one}s`): string {
  return `${count} ${count === 1 ? one : many}`;
}

export function buildReleaseControlHtml(state: ReleaseControlRenderState, assets: ReleaseControlAssets = {}): string {
  const nonce = String(Date.now());
  const progress = activeOperationProgress(state);
  const modelBusy = Boolean(progress?.isModelWork);
  const webviewElementsScript = assets.webviewElementsScriptUri
    ? `<script type="module" nonce="${nonce}" src="${escapeHtml(assets.webviewElementsScriptUri)}"></script>`
    : "";
  const loading = state.busy && !state.overview && !state.document;
  const screen = loading ? "loading" : state.document ? "draft" : "welcome";
  const visibleCount = countVisibleItems(state.document);
  const footer = screen === "draft" && visibleCount > 0 ? renderWriteBar(state) : "";
  const body = screen === "loading"
    ? renderLoading()
    : screen === "draft"
      ? renderDraftScreen(state, modelBusy)
      : renderWelcome(state);
  return `<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  ${webviewElementsScript}
  <style>${viewStyles()}</style>
</head>
<body${themeAttribute(state.appearance)} data-screen="${screen}"${modelBusy ? ` data-model-busy="true"` : ""}${footer ? ` data-has-footer="true"` : ""}>
  <main>
    ${renderProgressStrip(progress)}
    ${renderNotice(state)}
    ${body}
    ${screen === "loading" ? "" : renderWordingPanel(state)}
  </main>
  ${footer}
  <script nonce="${nonce}">
    const vscode = acquireVsCodeApi();
    ${scrollStateScript()}
    ${controlScript()}
  </script>
</body>
</html>`;
}

export function buildReleaseReleasesHtml(state: ReleaseReleasesRenderState): string {
  const nonce = String(Date.now());
  return `<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <style>${viewStyles()}</style>
</head>
<body${themeAttribute(state.appearance)}>
  <main>
    ${renderReleasesPanel(state)}
  </main>
  <script nonce="${nonce}">
    const vscode = acquireVsCodeApi();
    ${scrollStateScript()}
    document.addEventListener('click', (event) => {
      const button = event.target.closest('button');
      if (!button) return;
      const action = button.dataset.action;
      if (action === 'useBase') vscode.postMessage({ type: 'useRef', ref: button.dataset.ref, slot: 'base' });
      else if (action === 'useHead') vscode.postMessage({ type: 'useRef', ref: button.dataset.ref, slot: 'head' });
      else if (action === 'copyText') {
        const block = button.closest('details, .sub-panel')?.querySelector('pre');
        vscode.postMessage({ type: 'copyText', text: block?.textContent || '', label: button.dataset.copyLabel || 'payload' });
      } else {
        vscode.postMessage({ type: 'openControl' });
      }
    });
  </script>
</body>
</html>`;
}

export function buildReleaseActivityHtml(state: ReleaseActivityRenderState): string {
  const nonce = String(Date.now());
  return `<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <style>${viewStyles()}</style>
</head>
<body${themeAttribute(state.appearance)}>
  <main>
    ${state.requests.length ? renderRequests(state.requests, true) : renderEmptyState("terminal", "Nothing has run yet", "Every command Verlato runs shows up here with its output, and so does everything a model was sent and what it answered.")}
  </main>
  <script nonce="${nonce}">
    const vscode = acquireVsCodeApi();
    ${scrollStateScript()}
    document.addEventListener('click', (event) => {
      const button = event.target.closest('button');
      if (!button) return;
      const action = button.dataset.action;
      if (action === 'cancelRequest') vscode.postMessage({ type: 'cancelRequest', requestId: Number(button.dataset.request) });
      if (action === 'copyText') {
        const block = button.closest('details')?.querySelector('pre');
        vscode.postMessage({ type: 'copyText', text: block?.textContent || '', label: button.dataset.copyLabel || 'payload' });
      }
    });
  </script>
</body>
</html>`;
}

type VerlatoIconName =
  | "apply"
  | "branch"
  | "check"
  | "close"
  | "copy"
  | "diff"
  | "document"
  | "edit"
  | "eye"
  | "eye-closed"
  | "intent"
  | "more"
  | "refresh"
  | "sparkle"
  | "stop"
  | "terminal"
  | "thumbs-down"
  | "thumbs-up"
  | "warning";

/** Icons drawn on VS Code's 16px codicon grid, stroked with the current text colour. */
function renderIcon(name: VerlatoIconName): string {
  const common = `class="verlato-icon ${name}" viewBox="0 0 16 16" aria-hidden="true"`;
  switch (name) {
    case "diff":
      return `<svg ${common}><path d="M4 2.5v4M2 4.5h4M2 11.5h4M9 4.5h5M9 11.5h5"/></svg>`;
    case "branch":
      return `<svg ${common}><circle cx="4.5" cy="3.5" r="1.5"/><circle cx="4.5" cy="12.5" r="1.5"/><circle cx="11.5" cy="5.5" r="1.5"/><path d="M4.5 5v6M11.5 7c0 2.5-3 2.6-7 4"/></svg>`;
    case "intent":
    case "sparkle":
      return `<svg ${common}><path d="M7 2.5 8.2 6 11.5 7 8.2 8 7 11.5 5.8 8 2.5 7 5.8 6zM12.5 10.5l.5 1.5 1.5.5-1.5.5-.5 1.5-.5-1.5-1.5-.5 1.5-.5z"/></svg>`;
    case "document":
      return `<svg ${common}><path d="M4 1.5h5l3 3v10H4zM9 1.5v3h3M6 8.5h4M6 11h4"/></svg>`;
    case "refresh":
      return `<svg ${common}><path d="M13 8a5 5 0 1 1-1.6-3.7M13 2.5v2.8h-2.8"/></svg>`;
    case "stop":
      return `<svg ${common}><rect class="solid" x="4" y="4" width="8" height="8" rx="1"/></svg>`;
    case "terminal":
      return `<svg ${common}><rect x="1.5" y="3" width="13" height="10" rx="1"/><path d="m4 6.5 2 1.5-2 1.5M8 10h3.5"/></svg>`;
    case "warning":
      return `<svg ${common}><path d="M8 2 14.5 13.5h-13zM8 6.5v3.5M8 11.8v.2"/></svg>`;
    case "copy":
      return `<svg ${common}><rect x="5.5" y="5.5" width="8" height="8" rx="1"/><path d="M3.5 10.5h-1v-8h8v1"/></svg>`;
    case "apply":
    case "check":
      return `<svg ${common}><path d="m3 8.5 3.2 3L13 4.5"/></svg>`;
    case "close":
      return `<svg ${common}><path d="m4 4 8 8M12 4l-8 8"/></svg>`;
    case "edit":
      return `<svg ${common}><path d="M10.5 2.5 13.5 5.5 6 13H3v-3zM9 4l3 3"/></svg>`;
    case "eye":
      return `<svg ${common}><path d="M1.5 8S4 3.5 8 3.5 14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8z"/><circle cx="8" cy="8" r="2"/></svg>`;
    case "eye-closed":
      return `<svg ${common}><path d="M2 6c1.2 2 3.3 3.5 6 3.5S12.800 8 14 6M8 9.500V12M4.500 8.700 3.300 10.500M11.500 8.700l1.200 1.800"/></svg>`;
    case "more":
      return `<svg ${common}><circle class="solid" cx="3.500" cy="8" r="1.100"/><circle class="solid" cx="8" cy="8" r="1.100"/><circle class="solid" cx="12.500" cy="8" r="1.100"/></svg>`;
    case "thumbs-up":
      return `<svg ${common}><path d="M5.500 7 8 2.500c1 0 1.700.800 1.500 1.800L9 6.500h3.300c.800 0 1.400.700 1.200 1.500l-.900 4c-.100.600-.600 1-1.200 1H5.500zM5.500 7h-3v6h3"/></svg>`;
    case "thumbs-down":
      return `<svg ${common}><path d="M5.500 9 8 13.500c1 0 1.700-.800 1.500-1.800L9 9.500h3.300c.800 0 1.400-.700 1.200-1.500l-.900-4c-.100-.600-.600-1-1.200-1H5.500zM5.500 9h-3V3h3"/></svg>`;
  }
}

function renderBrandMark(): string {
  return `<svg class="brand-mark" viewBox="0 0 128 128" aria-hidden="true">
    <path class="brand-v-a" d="M22 24h20l22 58 22-58h20L72 104H56L22 24z"/>
    <path class="brand-v-b" d="M64 82 86 24h20L72 104H56l8-22z"/>
    <path class="brand-line add" d="M88 48h24"/>
    <path class="brand-line same" d="M84 64h28"/>
    <path class="brand-line remove" d="M80 80h20"/>
  </svg>`;
}

function renderEmptyState(icon: VerlatoIconName, title: string, detail: string, actions = ""): string {
  return `<div class="empty-state">
    ${renderIcon(icon)}
    <strong>${escapeHtml(title)}</strong>
    <span>${escapeHtml(detail)}</span>
    ${actions ? `<div class="actions">${actions}</div>` : ""}
  </div>`;
}

function renderLoading(): string {
  return `<section class="loading" aria-busy="true" aria-live="polite">
    <p>Reading tags, branches and commits…</p>
    <div class="skeleton"></div><div class="skeleton"></div><div class="skeleton"></div>
  </section>`;
}

// ---- welcome (nothing drafted yet) ------------------------------------------------------------

function renderWelcome(state: ReleaseControlRenderState): string {
  return `<section class="welcome">
    ${renderBrandMark()}
    <h1>Release notes from what your code actually changed</h1>
    <p>Verlato reads the commits since your last release, groups them into changes and drafts a line for each. You review the draft, then write it to your changelog.</p>
    ${renderRangeForm(state, "Draft release notes")}
    <div class="example" aria-label="Example of what Verlato produces">
      <div class="example-caption">For example, these three commits</div>
      <div class="example-commits">
        <span><b>6ecd58b</b>fix: reject tasks with empty titles</span>
        <span><b>2586557</b>refactor(tasks): rename open_tasks to pending</span>
        <span><b>249231a</b>wip</span>
      </div>
      <div class="example-note">
        <small>become one line under “Fixed”</small>
        <p>Rejected tasks with empty titles. Renamed <code>open_tasks</code> to <code>pending</code>; added <code>overdue</code>.</p>
        <span class="example-flag">${renderIcon("warning")}Flagged: a public function was renamed</span>
      </div>
    </div>
    <ol class="steps">
      <li><span><strong>Draft.</strong> Runs on this machine. No model, account or network needed.</span></li>
      <li><span><strong>Review.</strong> Approve, edit or leave out each change. Risky ones are flagged.</span></li>
      <li><span><strong>Write.</strong> Add the release to CHANGELOG.md or a release file.</span></li>
    </ol>
    <p class="quiet">Want a model to polish the wording later? <button class="link" data-action="changeModel">Choose an AI model</button><br>First time here? <button class="link" data-command="verlato.openWalkthrough">Take the tour</button></p>
  </section>`;
}

// ---- range ------------------------------------------------------------------------------------

/** The next version implied by the largest SemVer impact in the draft, when the base is a version tag. */
export function suggestNextVersion(base: string, document: DraftDocument | undefined): { version: string; reason: string } | undefined {
  const match = /^(v?)(\d+)\.(\d+)\.(\d+)$/.exec((base ?? "").trim());
  const items = document?.sections.flatMap((section) => section.items).filter((item) => !item.hidden) ?? [];
  if (!match || !items.length) {
    return undefined;
  }
  const [, prefix, major, minor, patch] = match;
  const impacts = new Set(items.map((item) => item.semver));
  if (impacts.has("major")) {
    return { version: `${prefix}${Number(major) + 1}.0.0`, reason: "it has a breaking change" };
  }
  if (impacts.has("minor")) {
    return { version: `${prefix}${major}.${Number(minor) + 1}.0`, reason: "it adds something new" };
  }
  return { version: `${prefix}${major}.${minor}.${Number(patch) + 1}`, reason: "it only fixes things" };
}

function renderRangeForm(state: ReleaseControlRenderState, actionLabel: string): string {
  const version = state.range.version ?? "Unreleased";
  const suggestion = !version.trim() || version === "Unreleased" ? suggestNextVersion(state.range.base, state.document) : undefined;
  const noTags = Boolean(state.overview) && !(state.overview?.tags.length);
  const baseHint = !noTags
    ? ""
    : state.range.base === "HEAD~10"
      ? `<span class="field-hint">This repository has no tags yet, so the draft starts 10 commits back. Pick the commit of your last release, or the start of history, for an exact range.</span>`
      : state.range.base === ROOT_BASE
        ? `<span class="field-hint">This repository has no tags yet, so the draft covers its whole history, first commit included.</span>`
        : "";
  const versionHint = suggestion
    ? `<span class="version-suggestion">Suggested: <button class="link" data-action="useVersion" data-version="${escapeHtml(suggestion.version)}">${escapeHtml(suggestion.version)}</button> because ${escapeHtml(suggestion.reason)}.</span>`
    : "";
  return `<div class="range-form">
    <div class="range-row">
      <div class="field">
        <label for="base">Since</label>
        <select id="base" title="Where the previous release ended. Usually your latest tag.">
          ${renderNativeRefOptions(state, "base")}
        </select>
      </div>
      <div class="field">
        <label for="head">Up to</label>
        <select id="head" title="The last commit to include. HEAD is your current commit.">
          ${renderNativeRefOptions(state, "head")}
        </select>
      </div>
    </div>
    ${baseHint}
    <div class="field">
      <label for="version">Version name</label>
      <input id="version" value="${escapeHtml(version)}" placeholder="v1.2.0 or Unreleased" spellcheck="false">
      ${versionHint}
    </div>
    <button class="primary wide" data-action="scan"${state.busy ? " disabled" : ""}>${state.busy ? "Reading commits…" : escapeHtml(actionLabel)}</button>
  </div>`;
}

// ---- draft (review) ---------------------------------------------------------------------------

function renderDraftScreen(state: ReleaseControlRenderState, modelBusy: boolean): string {
  const document = state.document;
  const sections = document?.sections ?? [];
  const items = sections.flatMap((section) => section.items);
  const commitsBySha = commitLookup(state.overview);
  const suggestionsById = new Map((state.suggestions?.items ?? []).map((item) => [item.item_id, item]));
  const itemIds = new Set(items.map((item) => item.id));
  const orphanSuggestions = (state.suggestions?.items ?? []).filter((item) => !itemIds.has(item.item_id));
  const version = state.range.version ?? document?.version ?? "Unreleased";
  const rangeText = `${state.range.base || "start"} to ${state.range.head ?? "HEAD"}`;
  const list = items.length
    ? `${renderLedger(items)}
      ${renderListBar(items, modelBusy, countDraftCommits(document))}
      ${renderSuggestionRun(state.suggestions, modelBusy)}
      ${sections.map((section) => renderSection(section, modelBusy, commitsBySha, state.conventionalCommits, state.conventionalCommitErrors, suggestionsById)).join("")}
      ${orphanSuggestions.map((item) => renderItemSuggestion(item, modelBusy, true)).join("")}
      <div class="empty-state" id="filter-empty" hidden><strong>Nothing here</strong><span>No change in this draft matches that filter.</span></div>`
    : renderEmptyState(
      "diff",
      `No changes between ${state.range.base || "the start"} and ${state.range.head ?? "HEAD"}`,
      "There are no commits in this range, so there is nothing to write about. Pick an earlier “Since” above, or make some commits first.",
    );
  return `<details class="range-panel" id="range-panel"${items.length ? "" : " open"}>
      <summary title="Change the range or the version name">
        <strong>${escapeHtml(version)}</strong>
        <span class="range-text">${escapeHtml(rangeText)}</span>
        <span class="summary-action">Change</span>
      </summary>
      ${renderRangeForm(state, "Draft again")}
    </details>
    <section class="review" id="changes-panel">
      ${list}
    </section>`;
}

function renderLedger(items: DraftItem[]): string {
  const groups = items.map(itemGroup);
  const review = groups.filter((group) => group === "review").length;
  const done = groups.filter((group) => group === "done").length;
  const hidden = groups.filter((group) => group === "hidden").length;
  const publishable = review + done;
  const headline = review === 0
    ? `<strong>All ${plural(publishable, "change")} reviewed.</strong>`
    : `<strong>${done} of ${publishable}</strong> ready to publish. ${review === 1 ? "1 needs" : `${review} need`} your review.`;
  return `<div class="ledger" role="group" aria-label="Review progress">
    <div class="ledger-bar">${items.map((item, index) => `<button class="seg ${groups[index]}" data-action="jumpToItem" data-item="${escapeHtml(item.id)}" title="${escapeHtml(`${STATUS_LABELS[item.hidden ? "hidden" : item.status] ?? item.status}: ${item.title}`)}" aria-label="${escapeHtml(`Go to ${item.title}`)}"></button>`).join("")}</div>
    <p class="ledger-text">${headline}${hidden ? ` ${hidden} left out.` : ""}</p>
  </div>`;
}

function renderListBar(items: DraftItem[], modelBusy: boolean, commitCount: number): string {
  const groups = items.map(itemGroup);
  const count = (group: ItemGroup) => groups.filter((candidate) => candidate === group).length;
  const filters: [string, string, number][] = [
    ["all", "All", items.length],
    ["review", "Needs review", count("review")],
    ["done", "Ready", count("done")],
    ["hidden", "Left out", count("hidden")],
  ];
  return `<div class="list-bar">
    <div class="filters" role="group" aria-label="Filter changes">
      ${filters.map(([filter, label, total], index) => `<button data-action="filterItems" data-filter="${filter}" aria-pressed="${index === 0 ? "true" : "false"}">${label}<span class="count">${total}</span></button>`).join("")}
    </div>
    <details class="menu">
      <summary title="More actions for this draft" aria-label="More actions for this draft">${renderIcon("more")}</summary>
      <div class="menu-list">
        <button class="model-action" data-action="suggestAll"${modelBusy ? " disabled" : ""}>Suggest wording for every change</button>
        <button class="model-action" data-action="inferAllConventionalCommits"${modelBusy || commitCount < 1 ? " disabled" : ""}>Suggest a commit message for every commit</button>
        <hr>
        <button data-action="addFragment">Add a release-note fragment</button>
        <hr>
        <button data-action="preview">Open the full preview</button>
        <button data-action="openReleases">Show the notes as they will be written</button>
        <button data-action="refresh">Refresh tags, branches and commits</button>
      </div>
    </details>
  </div>`;
}

function renderSection(
  section: { title: string; items: DraftItem[] },
  modelBusy = false,
  commitsBySha: Map<string, RepositoryCommit> = new Map(),
  conventionalCommits: Record<string, ConventionalCommitDraft> | undefined = undefined,
  conventionalCommitErrors: Record<string, string> | undefined = undefined,
  suggestionsById: Map<string, DraftSuggestionItem> = new Map(),
): string {
  return `<section class="group">
    <h3>${escapeHtml(section.title)}<span class="count">${section.items.length}</span></h3>
    ${section.items.map((item) => renderItem(item, modelBusy, commitsBySha, conventionalCommits, conventionalCommitErrors, suggestionsById.get(item.id))).join("")}
  </section>`;
}

/** Short, on-the-card versions of the reasons an item was routed to review. */
export function semanticFlags(item: DraftItem): string[] {
  const flags: string[] = [];
  const signals = item.commit_signals ?? [];
  if (signals.includes("semantic:api-break-candidate")) {
    flags.push("Possible breaking change: a public symbol was removed, renamed or changed signature");
  }
  if (item.semantic?.guardrails?.length) {
    flags.push("A protected configuration file changed");
  }
  if (signals.includes("semantic:conflict")) {
    flags.push("The commit message says behaviour changed, but only formatting did");
  }
  if ((item.semantic?.files_unreviewed ?? 0) > 0) {
    flags.push(`${plural(item.semantic?.files_unreviewed ?? 0, "file")} could not be reviewed`);
  }
  return flags;
}

function renderItem(
  item: DraftItem,
  modelBusy = false,
  commitsBySha: Map<string, RepositoryCommit> = new Map(),
  conventionalCommits: Record<string, ConventionalCommitDraft> | undefined = undefined,
  conventionalCommitErrors: Record<string, string> | undefined = undefined,
  suggestion: DraftSuggestionItem | undefined = undefined,
): string {
  const id = escapeHtml(item.id);
  const group = itemGroup(item);
  const ref = item.pr_number ? `#${item.pr_number}` : item.commit_shas?.[0]?.slice(0, 7) ?? "";
  const commitCount = item.commit_shas?.length ?? 0;
  const statusKey = group === "hidden" ? "hidden" : item.status;
  const statusLabel = STATUS_LABELS[statusKey] ?? item.status;
  const edited = Boolean(item.edited_summary);
  const flags = group === "hidden" ? [] : semanticFlags(item);
  const fragments = fragmentPaths(item);
  const standaloneFragment = isStandaloneFragment(item);
  const fragmentBadge = fragments.length
    ? `<span class="badge fragment" title="${escapeHtml(standaloneFragment
      ? `A release-note fragment written by a person: ${fragments.join(", ")}`
      : `Its line comes from a release-note fragment: ${fragments.join(", ")}`)}">${standaloneFragment ? "Fragment" : "From a fragment"}</span>`
    : "";
  const fragmentMenu = fragments.map((path) => {
    const name = escapeHtml(fragmentName(path));
    const data = `data-path="${escapeHtml(path)}"`;
    return `<button data-action="openFile" ${data} title="${escapeHtml(path)}">Open the fragment ${name}</button>
          <button data-action="removeFragment" ${data} title="${escapeHtml(path)}">Delete the fragment ${name}</button>`;
  }).join("");
  const meta: { text: string; title?: string }[] = [
    { text: item.area },
    {
      text: item.semver && item.semver !== "none" ? `${item.semver} change` : "",
      title: item.bump_reason,
    },
    { text: commitCount > 1 ? plural(commitCount, "commit") : "" },
    { text: `${Math.round(item.confidence * 100)}% confident` },
  ].filter((entry) => entry.text);
  const primary = group === "hidden"
    ? `<button data-action="unhide" data-item="${id}" title="Put this change back into the notes">${renderIcon("eye")}Put back</button>`
    : `${item.status === "accepted" ? "" : `<button class="${group === "review" ? "primary" : ""}" data-action="accept" data-item="${id}" title="This line is right; include it as written">${renderIcon("check")}Approve</button>`}
      <button data-action="edit" data-item="${id}" title="Rewrite this line yourself">${renderIcon("edit")}Edit</button>
      <button class="model-action" data-action="suggest" data-item="${id}"${modelBusy ? " disabled" : ""} title="Ask the model for better wording">${renderIcon("sparkle")}Reword</button>`;
  const leaveOut = group === "hidden"
    ? ""
    : `<button class="icon-button" data-action="hide" data-item="${id}" title="Leave this change out of the notes" aria-label="Leave this change out of the notes">${renderIcon("eye-closed")}</button>`;
  return `<article class="item${group === "hidden" ? " left-out" : ""}" data-item-id="${id}" data-group="${group}" data-visibility="${group === "hidden" ? "hidden" : "visible"}">
    <div class="item-head">
      <span class="badge status ${escapeHtml(statusKey)}" title="${escapeHtml(statusTitle(statusKey))}">${escapeHtml(statusLabel)}</span>
      ${edited && statusKey !== "edited" ? `<span class="badge" title="You changed the wording of this line">Edited</span>` : ""}
      ${fragmentBadge}
      ${renderSemanticVerdictBadge(item.semantic)}
      <span class="spacer"></span>
      ${ref ? `<span class="item-ref">${escapeHtml(ref)}</span>` : ""}
    </div>
    <p class="summary" data-text="${escapeHtml(item.summary)}">${renderProse(item.summary)}</p>
    ${standaloneFragment && fragments.length
      ? `<div class="item-title" title="${escapeHtml(fragments[0])}">From the fragment ${escapeHtml(fragments[0])}</div>`
      : `<div class="item-title" title="${escapeHtml(item.title)}">From: ${escapeHtml(item.title)}</div>`}
    ${flags.map((flag) => `<div class="flag">${renderIcon("warning")}<span>${escapeHtml(flag)}</span></div>`).join("")}
    ${group === "hidden" ? `<div class="hidden-notice">Left out: this change stays in the draft but will not be written to the notes.</div>` : ""}
    ${suggestion ? renderItemSuggestion(suggestion, modelBusy) : ""}
    <div class="actions">
      ${primary}
      <span class="spacer"></span>
      ${leaveOut}
      <details class="menu">
        <summary title="More actions" aria-label="More actions for this change">${renderIcon("more")}</summary>
        <div class="menu-list">
          ${item.status === "needs-review" || group === "hidden" ? "" : `<button data-action="needsReview" data-item="${id}">Mark as needs review</button>`}
          ${item.status === "ready" || group === "hidden" ? "" : `<button data-action="ready" data-item="${id}">Mark as ready</button>`}
          ${edited ? `<button data-action="resetSummary" data-item="${id}">Go back to the generated wording</button>` : ""}
          ${canDescribe(item) && group !== "hidden" ? `<button data-action="addFragmentFor" data-item="${id}">Write a release-note fragment for this change</button>` : ""}
          ${fragmentMenu}
          <button data-action="prompt" data-item="${id}">Show what a model would be sent</button>
        </div>
      </details>
    </div>
    <div class="item-meta">${meta.map((entry) => `<span${entry.title ? ` title="${escapeHtml(entry.title)}"` : ""}>${escapeHtml(entry.text)}</span>`).join("")}</div>
    ${renderSemanticEvidence(item)}
    ${renderChangesetCommits(item, commitsBySha, conventionalCommits, conventionalCommitErrors, modelBusy)}
  </article>`;
}

function statusTitle(status: string): string {
  switch (status) {
    case "needs-review":
      return "Verlato was not confident enough, or the change might break something. Read this one.";
    case "ready":
      return "Verlato is confident this line is right as written.";
    case "accepted":
      return "You approved this line.";
    case "edited":
      return "You rewrote this line.";
    case "hidden":
      return "Kept in the draft, left out of the notes.";
    default:
      return status;
  }
}

function renderWriteBar(state: ReleaseControlRenderState): string {
  const items = state.document?.sections.flatMap((section) => section.items) ?? [];
  const review = items.filter((item) => itemGroup(item) === "review").length;
  const visible = items.filter((item) => itemGroup(item) !== "hidden").length;
  const version = state.range.version ?? state.document?.version ?? "Unreleased";
  const caution = review ? ` ${review === 1 ? "1 still needs" : `${review} still need`} review.` : "";
  const fragmentCount = state.document?.fragments?.length ?? 0;
  const fragmentNote = fragmentCount
    ? `<p class="write-note">Writing to CHANGELOG.md uses ${plural(fragmentCount, "release-note fragment")}; Verlato then deletes, archives or keeps ${fragmentCount === 1 ? "it" : "them"} as <code>changelog.fragments.on_apply</code> says (deletes by default).</p>`
    : "";
  return `<footer class="write-bar">
    <span class="write-label">Write <strong>${escapeHtml(version)}</strong> (${plural(visible, "note")}) to a file.${caution}</span>
    <div class="write-buttons">
      <button class="${review ? "" : "primary"}" data-action="applyChangelog"${state.busy ? " disabled" : ""} title="Add this release to your changelog file">CHANGELOG.md</button>
      <button data-action="applyRelease"${state.busy ? " disabled" : ""} title="Write the body of a GitHub release to your release file">Release file</button>
    </div>
    ${fragmentNote}
  </footer>`;
}

// ---- notices ----------------------------------------------------------------------------------

interface ProblemGuide {
  title: string;
  detail: string;
  actions: string;
}

const linkCommand = (command: string, label: string, primary = false) =>
  `<button${primary ? ` class="primary"` : ""} data-command="${command}">${escapeHtml(label)}</button>`;
const linkAction = (action: string, label: string, primary = false) =>
  `<button${primary ? ` class="primary"` : ""} data-action="${action}">${escapeHtml(label)}</button>`;

/** Turn a raw error into what happened and what to do about it. */
export function explainProblem(message: string, settings: ModelSettings): ProblemGuide {
  const activity = linkCommand("verlato.openActivity", "Show activity log");
  if (/not a git repository/i.test(message)) {
    return {
      title: "This folder is not a git repository",
      detail: "Verlato reads commits, so it needs a repository. Initialize one here, or open a folder that already has one.",
      actions: `${linkCommand("git.init", "Initialize repository", true)}${linkCommand("vscode.openFolder", "Open another folder")}`,
    };
  }
  if (/ollama/i.test(message) && /connection refused|connect error|failed to connect|ECONNREFUSED|could not connect|error sending request|timed out/i.test(message)) {
    return {
      title: "Ollama is not answering",
      detail: `Verlato tried ${settings.endpoint} and got no reply. Start Ollama (run “ollama serve”, or open the Ollama app), or choose a different model. Your draft is unaffected: only suggested wording needs a model.`,
      actions: `${linkAction("changeModel", "Choose a different model", true)}${linkAction("diagnoseOllama", "Check Ollama again")}`,
    };
  }
  if (/ollama/i.test(message) && /model .*not found|pull/i.test(message)) {
    return {
      title: `Ollama does not have the model “${settings.model}”`,
      detail: `Download it by running “ollama pull ${settings.model}” in a terminal, or choose a model you already have.`,
      actions: `${linkAction("changeModel", "Choose a different model", true)}`,
    };
  }
  if (/IntentumDiff/i.test(message) && /could not be loaded|not available|parser bundle was not found|intentumdiff-python/i.test(message)) {
    return {
      title: "The IntentumDiff engine could not start",
      detail: "Verlato uses it to understand what each commit changed. Download the runtime again, or check the engine for details.",
      actions: `${linkCommand("verlato.downloadRuntime", "Download runtime", true)}${linkCommand("verlato.showSemanticEngine", "Check engine")}`,
    };
  }
  if (/ENOENT|not recognized as|command not found|No such file or directory.*verlato|spawn .*verlato/i.test(message)) {
    return {
      title: "Verlato's runtime is not installed",
      detail: "The extension runs a small native program called verlato and could not find it. Download it now, or point the “verlato.cliPath” setting at your own.",
      actions: `${linkCommand("verlato.downloadRuntime", "Download runtime", true)}${linkCommand("verlato.openSettings", "Open settings")}`,
    };
  }
  if (/unknown revision|bad revision|ambiguous argument|invalid revision|not a valid (object|ref)/i.test(message)) {
    return {
      title: "Git does not know one of the refs in this range",
      detail: "Pick a different “Since” or “Up to”, or refresh if the tag or branch was just created.",
      actions: `${linkAction("refresh", "Refresh", true)}${activity}`,
    };
  }
  if (/No base refs selected/i.test(message)) {
    return { title: "Pick where the release starts", detail: "Choose a tag, branch or commit under “Since”.", actions: "" };
  }
  return {
    title: "That did not work",
    detail: "Verlato reported the error below. The activity log has the full command and its output.",
    actions: `${activity}${linkCommand("verlato.showServiceInfo", "Show diagnostics")}`,
  };
}

/** Drop the progress telemetry lines a failed command leaves in its output, keeping the error. */
function cleanErrorText(message: string): string {
  const lines = message.split(/\r?\n/).filter((line) => line.trim() && !/^\s*\[verlato:[a-z-]+\]/i.test(line));
  return lines.length ? lines.join("\n") : message;
}

function renderNotice(state: ReleaseControlRenderState): string {
  if (state.errorMessage) {
    const errorText = cleanErrorText(state.errorMessage);
    const guide = explainProblem(errorText, state.modelSettings);
    return `<div class="notice error" role="alert">
      ${renderIcon("warning")}
      <div class="notice-body">
        <strong>${escapeHtml(guide.title)}</strong>
        <span>${escapeHtml(guide.detail)}</span>
        ${guide.actions ? `<div class="notice-actions">${guide.actions}</div>` : ""}
        <details><summary>Error text</summary><pre>${escapeHtml(errorText)}</pre></details>
      </div>
      <button class="icon-button dismiss" data-action="dismissNotice" title="Dismiss" aria-label="Dismiss">${renderIcon("close")}</button>
    </div>`;
  }
  if (state.busy || !state.statusMessage) {
    return "";
  }
  const openFile = state.lastAppliedPath
    ? `<div class="notice-actions"><button data-action="openFile" data-path="${escapeHtml(state.lastAppliedPath)}">Open ${escapeHtml(state.lastAppliedPath)}</button></div>`
    : "";
  return `<div class="notice" role="status">
    ${renderIcon("check")}
    <div class="notice-body"><span>${escapeHtml(state.statusMessage)}</span>${openFile}</div>
    <button class="icon-button dismiss" data-action="dismissNotice" title="Dismiss" aria-label="Dismiss">${renderIcon("close")}</button>
  </div>`;
}

// ---- wording and model ------------------------------------------------------------------------

function onOff(value: boolean | undefined): string {
  return value ? "On" : "Off";
}

function renderWordingPanel(state: ReleaseControlRenderState): string {
  const settings = state.modelSettings;
  const privacy = settings.modelPrivacy ?? "metadata-only";
  const isOllama = settings.provider === "ollama";
  const open = state.ollamaDoctor ? " open" : "";
  const toneLabel = TONE_LABELS.find(([tone]) => tone === settings.suggestionTone)?.[1] ?? settings.suggestionTone;
  return `<details class="panel model-panel"${open}>
    <summary>Wording and model<span>${escapeHtml(modelBadgeLabel(settings))}, ${escapeHtml(toneLabel.toLowerCase())} tone</span></summary>
    <div class="panel-body">
      <p class="quiet">A model is only used when you ask for suggested wording. Drafting never needs one.</p>
      <div class="setting-row" title="${escapeHtml(modelDetail(settings))}">
        <div><span>Model</span><small>${escapeHtml(modelBadgeLabel(settings))}${isOllama ? ", running on this machine" : ""}</small></div>
        <button data-action="changeModel">Change</button>
      </div>
      <div class="field">
        <label>Tone of suggestions</label>
        <div class="segmented tone-row" role="group" aria-label="Tone of suggestions">
          ${TONE_LABELS.map(([tone, label]) => `<button class="${settings.suggestionTone === tone ? "selected" : ""}" aria-pressed="${settings.suggestionTone === tone}" data-action="setTone" data-tone="${tone}">${escapeHtml(label)}</button>`).join("")}
        </div>
      </div>
      <div class="setting-row">
        <div><span>Privacy</span><small>${escapeHtml(PRIVACY_LABELS[privacy] ?? privacy)}${settings.allowRemotePatches ? ". Remote patches are allowed." : ""}</small></div>
        <button data-command="verlato.openSettings" data-query="verlato.modelPrivacy">Change</button>
      </div>
      <details class="subpanel"${open}>
        <summary>Troubleshooting and advanced</summary>
        <div class="panel-body">
          ${isOllama ? `<div class="setting-row">
            <div><span>Check the model</span><small>Is Ollama running, is the model loaded, and how fast is it?</small></div>
            <button data-action="diagnoseOllama">Check</button>
          </div>
          <div class="setting-row">
            <div><span>Warm up the model</span><small>Load it now so the first suggestion is quick.</small></div>
            <button data-action="warmupOllama">Warm up</button>
          </div>` : ""}
          ${renderOllamaDoctor(state.ollamaDoctor)}
          <div class="setting-row">
            <div><span>Saved suggestions</span><small>Suggestions are remembered so asking twice is instant.</small></div>
            <button data-action="clearSuggestionCache">Clear</button>
          </div>
          <div class="setting-row">
            <div><span>Show prompts in the Activity Log</span><small>The full text sent to and received from the model.</small></div>
            <button class="telemetry-toggle" data-action="togglePromptPayloads" aria-pressed="${Boolean(settings.includePromptPayloads)}">${onOff(settings.includePromptPayloads)}</button>
          </div>
          <div class="setting-row">
            <div><span>Show the model's reasoning</span><small>When the provider exposes it.</small></div>
            <button class="telemetry-toggle" data-action="toggleReasoningPayloads" aria-pressed="${Boolean(settings.includeReasoningPayloads)}">${onOff(settings.includeReasoningPayloads)}</button>
          </div>
          <div class="setting-row">
            <div><span>Hide likely secrets in logged prompts</span><small>Keep this on unless you are debugging locally.</small></div>
            <button class="telemetry-toggle" data-action="togglePayloadRedaction" aria-pressed="${Boolean(settings.redactPayloads)}">${onOff(settings.redactPayloads)}</button>
          </div>
          ${renderMcpServerControl(state.mcpServerStatus)}
          <div class="setting-row">
            <div><span>Discard review decisions</span><small>Forget approvals, edits and left-out changes for unpublished notes. Published releases are kept.</small></div>
            <button data-action="clearWorkingState">Discard…</button>
          </div>
          <div class="setting-row">
            <div><span>All settings</span><small>Engine, model, wording rules, privacy and performance.</small></div>
            <button data-command="verlato.openSettings">Open</button>
          </div>
        </div>
      </details>
    </div>
  </details>`;
}

function renderMcpServerControl(status: McpServerStatus | undefined): string {
  const effective = status ?? {
    state: "not-running",
    label: "Not running",
    detail: "No Verlato MCP server has been started from this window.",
    command: "verlato serve",
    configPath: ".vscode/mcp.json",
  };
  const running = effective.state === "running" || effective.state === "starting";
  const command = effective.command ? ` Runs “${effective.command}”.` : "";
  return `<div class="setting-row mcp-status ${escapeHtml(effective.state)}" title="${escapeHtml(effective.detail)}">
      <div><span>MCP server</span><small>${escapeHtml(effective.label)}. Lets Copilot, Claude Code or Codex drive Verlato.${escapeHtml(command)}</small></div>
      <button class="mcp-action" data-action="startMcpServer">${running ? "Show terminal" : "Start"}</button>
    </div>`;
}

// ---- suggested wording ------------------------------------------------------------------------

/** The run-level line above the list: how many suggestions arrived, and how the run went. */
function renderSuggestionRun(preview: DraftSuggestionPreview | undefined, modelBusy = false): string {
  if (!preview || !preview.items.length) {
    return "";
  }
  const diagnostics = [
    renderOllamaQueueWarning(preview),
    renderSuggestionBatching(preview),
    renderAiRunDetails(preview),
    renderAdaptiveRecommendations(preview.adaptive_recommendations),
  ].join("");
  return `<div class="suggestion-run suggestions">
    <div class="suggestion-run-head">
      ${renderIcon("sparkle")}
      <span>Suggested wording for ${plural(preview.items.length, "change")}. Pick one on each change, or dismiss it.</span>
      <button class="model-action" data-action="regenerateAll"${modelBusy ? " disabled" : ""} title="Ask the model again for every change">Try all again</button>
    </div>
    ${diagnostics.trim() ? `<details class="suggestion-details"><summary>How this run went</summary>${diagnostics}</details>` : ""}
  </div>`;
}

function renderItemSuggestion(item: DraftSuggestionItem, modelBusy = false, standalone = false): string {
  const id = escapeHtml(item.item_id);
  const details = [
    renderSuggestionDiagnostics(item),
    renderSuggestionComparison(item),
    renderItemAiDetails(item),
    renderProviderReasoning(item),
    renderSuggestionEvidence(item),
    renderRejectedSuggestions(item),
  ].join("");
  return `<div class="suggestion" data-suggestion-for="${id}">
    <div class="suggestion-head">
      ${renderIcon("sparkle")}<strong>Suggested wording</strong>
      ${standalone ? `<span class="name">${escapeHtml(item.title)}</span>` : ""}
      <span class="badge" title="The model that wrote this">${escapeHtml(item.provider)}</span>
      ${item.tone ? `<span class="badge" title="Tone">${escapeHtml(item.tone)}</span>` : ""}
      ${renderSuggestionCacheBadge(item)}
      ${renderSuggestionProvisionalBadge(item)}
    </div>
    <div class="variants">
      ${item.suggestions.map((suggestion, index) => `<button class="variant" data-action="applySuggestion" data-item="${id}" data-index="${index}" title="Use this wording">
        <span>${renderProse(suggestion)}</span>
        ${renderSimilarity(item, suggestion)}
        <span class="use">Use this</span>
      </button>`).join("")}
    </div>
    <div class="suggestion-actions">
      <button class="model-action" data-action="regenerateSuggestion" data-item="${id}"${modelBusy ? " disabled" : ""}>Try again</button>
      <button class="skip ghost" data-action="skipSuggestion" data-item="${id}">Dismiss</button>
      <span class="spacer"></span>
      <button class="icon-button" data-action="feedbackPositive" data-item="${id}" title="Useful suggestion" aria-label="Useful suggestion">${renderIcon("thumbs-up")}</button>
      <button class="icon-button" data-action="feedbackNegative" data-item="${id}" title="Not a useful suggestion" aria-label="Not a useful suggestion">${renderIcon("thumbs-down")}</button>
    </div>
    ${details.trim() ? `<details class="suggestion-details"><summary>How this was produced</summary>${details}</details>` : ""}
  </div>`;
}

// ---- Releases view ----------------------------------------------------------------------------

function renderReleasesPanel(state: ReleaseReleasesRenderState): string {
  return `<section class="releases-panel" id="releases-panel">
    ${renderUnreleasedRelease(state.document, state.overview)}
    ${renderReleasedReleases(state.overview)}
  </section>`;
}

function renderUnreleasedRelease(document: DraftDocument | undefined, overview: RepositoryOverview | undefined): string {
  if (!document) {
    return `<div class="release-card" data-release-state="unreleased">${renderEmptyState(
      "document",
      "No draft yet",
      "Once you draft release notes, the text that will be written to your changelog shows here, ready to copy.",
      `<button class="primary" data-action="openControl">Open Release Notes</button>`,
    )}</div>`;
  }
  const items = document.sections.flatMap((section) => section.items);
  const renderedItems = items.filter((item) => !item.hidden);
  const hiddenItems = items.length - renderedItems.length;
  const commits = overview?.commits.filter((commit) => commit.release === null) ?? [];
  const commitsBySha = commitLookup(overview);
  return `<details class="release-card" open data-release-state="unreleased">
    <summary>
      <strong>${escapeHtml(document.version)}</strong>
      <span class="badge">Draft</span>
      <small>${plural(renderedItems.length, "note")} from ${plural(countDraftCommits(document), "commit")}${hiddenItems ? `, ${hiddenItems} left out` : ""}</small>
    </summary>
    <div class="sub-panel release-note-panel">
      <div class="sub-panel-title"><span>As it will be written</span><button class="copy" data-action="copyText" data-copy-label="release notes" title="Copy the release notes">${renderIcon("copy")}<span>Copy</span></button></div>
      ${renderDraftReleaseNote(document)}
    </div>
    <details class="sub-panel">
      <summary>Changes<span>${renderedItems.length}</span></summary>
      ${renderedItems.length ? renderedItems.map((item) => renderReleaseDraftRow(item, commitsBySha)).join("") : renderEmptyState("diff", "No changes", "Every change in this draft is left out.")}
    </details>
    ${renderReleaseCommits(commits, "Commits not in a release yet")}
  </details>`;
}

function renderReleasedReleases(overview: RepositoryOverview | undefined): string {
  if (!overview || !overview.releases.length) {
    return `<div class="release-card">${renderEmptyState("document", "No past releases recorded", "Releases appear here after you mark them published with “verlato state mark-published”.")}</div>`;
  }
  return overview.releases.map((release) => {
    const commits = overview.commits.filter((commit) => commit.release === release.version);
    return `<details class="release-card" data-release-state="released">
      <summary>
        <strong>${escapeHtml(release.version)}</strong>
        <small>${plural(release.itemCount, "note")}, ${plural(commits.length, "commit")}</small>
      </summary>
      <div class="sub-panel release-note-panel">
        ${renderPublishedReleaseNotes(release.items ?? [])}
      </div>
      ${renderReleaseCommits(commits, "Commits in this release")}
    </details>`;
  }).join("");
}

function renderDraftReleaseNote(document: DraftDocument | undefined): string {
  const rendered = document?.rendered["github-release"] ?? document?.rendered.changelog;
  if (rendered?.trim()) {
    return `<pre class="release-note" tabindex="0" data-scroll-key="release-note-unreleased">${escapeHtml(rendered.trim())}</pre>`;
  }
  const items = document?.sections.flatMap((section) => section.items).filter((item) => !item.hidden) ?? [];
  if (!items.length) {
    return renderEmptyState("document", "Nothing to write yet", "This draft has no changes that will be included.");
  }
  return `<div class="release-note-list">${items.map((item) => `<p><strong>${escapeHtml(item.title)}</strong><span>${escapeHtml(item.summary)}</span></p>`).join("")}</div>`;
}

function renderReleaseDraftRow(item: DraftItem, commitsBySha: Map<string, RepositoryCommit> = new Map()): string {
  const source = item.summary_source === "model-suggestion" || item.summary_provenance?.source === "model-suggestion"
    ? "wording from a model suggestion"
    : item.edited_summary ? "wording edited by hand" : "generated wording";
  return `<div class="release-row">
    <div class="release-row-main">
      <span>${escapeHtml(item.summary)}</span>
      <small>${escapeHtml(STATUS_LABELS[item.status] ?? item.status)}, ${escapeHtml(source)}${item.semantic ? `, ${escapeHtml(SEMANTIC_VERDICT_LABELS[String(item.semantic.verdict)] ?? String(item.semantic.verdict))}` : ""}</small>
    </div>
    ${renderChangesetCommits(item, commitsBySha)}
  </div>`;
}

function activeOperationProgress(state: ReleaseControlRenderState): ActiveOperationProgress | undefined {
  const running = (state.requests ?? []).find((request) => request.status === "running");
  if (!running) {
    return undefined;
  }
  const args = running?.args ?? [];
  // A request is either a command line ("draft json ...") or one service method ("draft.get").
  const commandKey = args.length === 1 ? args[0].replace(".", " ") : args.slice(0, 2).join(" ");
  const itemIndex = args.indexOf("--id");
  const itemId = itemIndex >= 0 ? args[itemIndex + 1] : undefined;
  const isSuggest = commandKey === "draft suggest";
  const isConventionalCommit = commandKey === "commit conventional" || args[0] === "commit.conventional" || running.label.includes("commit.conventional");
  const isPreview = commandKey === "draft preview";
  const isDraftJson = commandKey === "draft json" || commandKey === "draft get";
  const isReview = commandKey === "draft review";
  const isApply = commandKey === "draft apply";
  const isRefresh = commandKey.startsWith("state") || running?.command === "git" || running?.command === "gh";
  const liveProgress = running ? activeRequestProgress(running) : {};
  if (isSuggest) {
    const scope = itemId ? "one change" : "every change";
    return {
      kind: "suggest",
      label: itemId ? "Asking the model for better wording" : "Asking the model for better wording",
      detail: `Suggesting wording for ${scope} with ${modelBadgeLabel(state.modelSettings)}`,
      requestId: running?.id,
      isModelWork: true,
      ...liveProgress,
    };
  }
  if (isConventionalCommit) {
    const shaIndex = args.indexOf("--sha");
    const sha = shaIndex >= 0 ? args[shaIndex + 1] : undefined;
    return {
      kind: "suggest",
      label: "Suggesting a commit message",
      detail: `${sha ? sha.slice(0, 7) : "selected commit"} with ${modelBadgeLabel(state.modelSettings)}`,
      requestId: running?.id,
      isModelWork: true,
      ...liveProgress,
    };
  }
  if (isApply) {
    return {
      kind: "apply",
      label: "Writing release notes",
      detail: `${state.range.version ?? "Unreleased"}, ${state.range.base} to ${state.range.head ?? "HEAD"}`,
      requestId: running?.id,
      isModelWork: false,
      ...liveProgress,
    };
  }
  if (isReview) {
    return {
      kind: "command",
      label: "Saving your review",
      detail: state.range.version ?? "Unreleased",
      requestId: running?.id,
      isModelWork: false,
      ...liveProgress,
    };
  }
  if (isPreview || isDraftJson) {
    return {
      kind: "scan",
      label: "Drafting release notes",
      detail: `Reading commits from ${state.range.base} to ${state.range.head ?? "HEAD"}`,
      requestId: running?.id,
      isModelWork: false,
      ...liveProgress,
    };
  }
  return {
    kind: isRefresh ? "refresh" : "command",
    label: isRefresh ? "Reading tags, branches and commits" : "Working",
    detail: running?.label || `${state.range.base} to ${state.range.head ?? "HEAD"}`,
    requestId: running?.id,
    isModelWork: false,
    ...liveProgress,
  };
}

function activeRequestProgress(request: CommandRequestSnapshot): Partial<ActiveOperationProgress> {
  const output = request.stderr || request.stdout || request.error || "";
  const activity = request.activity?.length ? request.activity : parseActivityFromOutput(output);
  const progressIndex = latestActivityIndex(activity, (entry) => entry.category === "progress");
  const modelStreamIndex = latestActivityIndex(
    activity,
    (entry) => entry.category === "model" && entry.event === "stream_chunk",
  );
  const modelSubheading = modelStreamIndex >= 0 ? formatActivityMessage(activity[modelStreamIndex]) : undefined;

  if (progressIndex < 0) {
    return modelSubheading ? { subheading: modelSubheading } : {};
  }

  const progressEntry = activity[progressIndex];
  const progressRange = progressValue(progressEntry);
  return {
    subheading: modelStreamIndex > progressIndex && modelSubheading
      ? modelSubheading
      : formatProgressSubheading(progressEntry),
    progressText: formatProgressText(progressEntry),
    progressValue: progressRange?.value,
    progressMax: progressRange?.max,
  };
}

function latestActivityIndex(
  activity: NonNullable<CommandRequestSnapshot["activity"]>,
  predicate: (entry: NonNullable<CommandRequestSnapshot["activity"]>[number]) => boolean,
): number {
  for (let index = activity.length - 1; index >= 0; index -= 1) {
    if (predicate(activity[index])) {
      return index;
    }
  }
  return -1;
}

function formatProgressSubheading(entry: NonNullable<CommandRequestSnapshot["activity"]>[number]): string {
  const attrs = entry.attributes ?? {};
  const label = stringAttr(attrs, "label") ?? formatActivityMessage(entry);
  const detail = stringAttr(attrs, "detail");
  if (!detail || label.includes(detail)) {
    return label;
  }
  return `${label} - ${detail}`;
}

function formatProgressText(entry: NonNullable<CommandRequestSnapshot["activity"]>[number]): string | undefined {
  const attrs = entry.attributes ?? {};
  const current = optionalNumberAttr(attrs, "current");
  const total = optionalNumberAttr(attrs, "total");
  const unit = stringAttr(attrs, "unit") ?? "step";
  const batch = optionalNumberAttr(attrs, "batch");
  const batchTotal = optionalNumberAttr(attrs, "batch_total");
  const elapsed = optionalNumberAttr(attrs, "elapsed_ms");
  const model = optionalNumberAttr(attrs, "model_ms");
  const queue = optionalNumberAttr(attrs, "queue_ms");
  const promptEval = optionalNumberAttr(attrs, "prompt_eval_ms");
  const evalMs = optionalNumberAttr(attrs, "eval_ms");
  const parts: string[] = [];
  if (current !== undefined && total !== undefined) {
    parts.push(`${unit} ${current}/${total}`);
  }
  if (unit !== "batch" && batch !== undefined && batchTotal !== undefined) {
    parts.push(`batch ${batch}/${batchTotal}`);
  }
  if (elapsed !== undefined) {
    parts.push(`elapsed ${formatDurationMs(elapsed)}`);
  }
  if (model !== undefined) {
    parts.push(`model ${formatDurationMs(model)}`);
  }
  if (queue !== undefined && queue > 0) {
    parts.push(`queue ${formatDurationMs(queue)}`);
  }
  if (promptEval !== undefined) {
    parts.push(`prompt ${formatDurationMs(promptEval)}`);
  }
  if (evalMs !== undefined) {
    parts.push(`gen ${formatDurationMs(evalMs)}`);
  }
  return parts.length ? parts.join(" | ") : undefined;
}

function formatDurationMs(value: number): string {
  if (value < 1000) {
    return `${Math.max(0, Math.round(value))}ms`;
  }
  if (value < 60000) {
    return `${(value / 1000).toFixed(value < 10000 ? 1 : 0)}s`;
  }
  return `${(value / 60000).toFixed(1)}m`;
}

function formatCacheAge(seconds: number): string {
  const safeSeconds = Math.max(0, Math.round(seconds));
  if (safeSeconds < 60) {
    return `${safeSeconds}s`;
  }
  if (safeSeconds < 3600) {
    return `${Math.round(safeSeconds / 60)}m`;
  }
  if (safeSeconds < 86400) {
    return `${Math.round(safeSeconds / 3600)}h`;
  }
  return `${Math.round(safeSeconds / 86400)}d`;
}

function progressValue(entry: NonNullable<CommandRequestSnapshot["activity"]>[number]): { value: number; max: number } | undefined {
  const attrs = entry.attributes ?? {};
  const current = optionalNumberAttr(attrs, "current");
  const total = optionalNumberAttr(attrs, "total");
  if (current === undefined || total === undefined || total <= 0) {
    return undefined;
  }
  return { value: Math.min(Math.max(current, 0), total), max: total };
}

function renderProgressStrip(progress: ActiveOperationProgress | undefined): string {
  if (!progress) {
    return "";
  }
  const progressBar = progress.progressValue !== undefined && progress.progressMax !== undefined
    ? `<vscode-progress-bar value="${progress.progressValue}" max="${progress.progressMax}"></vscode-progress-bar>`
    : `<vscode-progress-bar long-running-threshold="1000"></vscode-progress-bar>`;
  const subheading = progress.subheading
    ? `<small class="progress-subheading">${escapeHtml(progress.subheading)}</small>`
    : "";
  const meta = progress.progressText || (!progress.subheading ? progress.detail : "");
  const metaLine = meta ? `<small class="progress-meta">${escapeHtml(meta)}</small>` : "";
  const stopAction = progress.requestId === undefined
    ? `<button class="progress-stop" data-action="cancel" title="Stop what is running">${renderIcon("stop")}<span>Stop</span></button>`
    : `<button class="progress-stop" data-action="cancelRequest" data-request="${progress.requestId}" title="Stop this request">${renderIcon("stop")}<span>Stop</span></button>`;
  return `<section class="progress-strip ${escapeHtml(progress.kind)}${progress.isModelWork ? " model-work" : ""}" aria-live="polite">
    ${progressBar}
    <div class="progress-copy">
      <strong>${escapeHtml(progress.label)}</strong>
      ${subheading}
      ${metaLine}
    </div>
    ${stopAction}
  </section>`;
}

function refOptionsForState(state: ReleaseControlRenderState, slot: "base" | "head"): { value: string; label: string; group: string; relatedRefs: string[]; selectAllRoot?: boolean; selected: boolean }[] {
  const current = slot === "base" ? state.range.base : state.range.head ?? "HEAD";
  const options = releaseRefOptions(state.overview, slot);
  const hasCurrent = options.some((option) => option.value === current);
  return [
    ...(!hasCurrent ? [{ value: current, label: current, group: "Selected", relatedRefs: [current] }] : []),
    ...options,
  ].map((option) => ({ ...option, selected: option.value === current }));
}

function renderNativeRefOptions(state: ReleaseControlRenderState, slot: "base" | "head"): string {
  const rendered = refOptionsForState(state, slot);
  return rendered.map((option, index, all) => {
    const previous = all[index - 1];
    const next = all[index + 1];
    const openGroup = previous?.group !== option.group ? `<optgroup label="${escapeHtml(option.group)}">` : "";
    const closeGroup = next?.group !== option.group ? "</optgroup>" : "";
    const selectAllRoot = option.selectAllRoot ? ` data-release-root="true"` : "";
    return `${openGroup}<option value="${escapeHtml(option.value)}" data-related-refs="${escapeHtml(option.relatedRefs.join(","))}"${selectAllRoot}${option.selected ? " selected" : ""}>${escapeHtml(option.label)}</option>${closeGroup}`;
  }).join("");
}

function releaseRefOptions(
  overview: RepositoryOverview | undefined,
  slot: "base" | "head",
): { value: string; label: string; group: string; relatedRefs: string[]; selectAllRoot?: boolean }[] {
  const options: { value: string; label: string; group: string; relatedRefs: string[]; selectAllRoot?: boolean }[] = [];
  if (slot === "head") {
    options.push({ value: "HEAD", label: "HEAD", group: "Current commit", relatedRefs: ["HEAD"] });
  }
  if (!overview) {
    if (slot === "base") {
      options.push({ value: "HEAD~10", label: "10 commits back", group: "Selected", relatedRefs: ["HEAD~10"] });
    }
    return options;
  }
  const prsByNumber = pullRequestsByNumber(overview);
  const unreleasedCommits = visibleCommitsForPullRequestState(
    overview.commits.filter((commit) => commit.release === null),
    prsByNumber,
  );
  if (slot === "base") {
    if (!overview.tags.length) {
      options.push({ value: ROOT_BASE, label: "Start of history", group: "First release", relatedRefs: [ROOT_BASE] });
    }
    options.push(...overview.tags.map((tag) => ({
      value: tag.name,
      label: tag.name,
      group: "Tags",
      relatedRefs: [tag.name],
    })));
    options.push(...groupCommitsByPr(unreleasedCommits, prsByNumber).filter((pr) => shouldShowPullRequest(pr.pullRequest)).map((pr) => ({
      value: pr.commits[0].sha,
      label: `PR #${pr.prNumber} (${pr.commits.length === 1 ? pr.commits[0].subject : `${pr.commits.length} commits`})`,
      group: "Pull requests",
      relatedRefs: pr.commits.map((commit) => commit.sha),
      selectAllRoot: true,
    })));
  }
  options.push(...overview.branches.map((branch) => ({
    value: branch.name,
    label: branch.name,
    group: "Branches",
    relatedRefs: [
      branch.name,
      ...commitAndEarlierRefs(branch.detail ?? "", unreleasedCommits),
    ],
  })));
  options.push(...unreleasedCommits.map((commit) => ({
    value: commit.sha,
    label: `${commit.sha.slice(0, 7)} ${commit.subject}`,
    group: "Commits",
    relatedRefs: commitAndEarlierRefs(commit.sha, unreleasedCommits),
    selectAllRoot: commit.prNumber === null,
  })));
  return dedupeRefOptions(options);
}

function dedupeRefOptions(
  options: { value: string; label: string; group: string; relatedRefs: string[]; selectAllRoot?: boolean }[],
): { value: string; label: string; group: string; relatedRefs: string[]; selectAllRoot?: boolean }[] {
  const seen = new Set<string>();
  return options.filter((option) => {
    if (seen.has(option.value)) {
      return false;
    }
    seen.add(option.value);
    return true;
  });
}

function modelBadgeLabel(settings: ModelSettings): string {
  if (settings.provider === "ollama") {
    return settings.model || "Ollama";
  }
  if (settings.provider === "github-copilot") {
    return "GitHub model";
  }
  if (settings.provider === "litellm") {
    return "LiteLLM";
  }
  if (settings.provider === "plugin") {
    return "Model plugin";
  }
  if (settings.provider === "configured") {
    return "Configured";
  }
  return settings.provider;
}

function modelDetail(settings: ModelSettings): string {
  const suggestionModel = settings.suggestionModel.trim() || "same as main";
  const providerDetail = settings.provider === "ollama"
    ? `${settings.model} at ${settings.endpoint}`
    : `fanout guard ${settings.maxModelItems}`;
  return [
    `Provider: ${settings.provider}`,
    `Service mode: ${settings.serviceMode}`,
    `Model: ${providerDetail}`,
    `Suggestion model: ${suggestionModel}`,
    `Tone: ${settings.suggestionTone}`,
    `Suggestions: ${settings.suggestionCount}`,
    `Parallelism: ${settings.suggestionParallelism}`,
    `Batch size: ${settings.suggestionBatchSize}`,
    `Strategy: ${settings.suggestionStrategy}`,
    `Privacy: ${settings.modelPrivacy ?? "metadata-only"}`,
    `Remote patches: ${settings.allowRemotePatches ? "allowed" : "blocked"}`,
    `Commit intent inference: ${settings.commitIntentInference ? "on" : "off"}`,
    `Auto-warm cache: ${settings.suggestionAutoWarmCache ? "on" : "off"}`,
    `Prompt profile: ${settings.suggestionPromptProfile}`,
    `Adaptive advice: ${settings.suggestionAdaptiveRecommendations ? "on" : "off"}`,
    `Streaming: ${settings.ollamaStreamResponses ? "on" : "off"}`,
    `Prompt payloads: ${settings.includePromptPayloads ? "on" : "off"}`,
    `Reasoning payloads: ${settings.includeReasoningPayloads ? "on" : "off"}`,
    `Redaction: ${settings.redactPayloads ? "on" : "off"}`,
  ].join("\n");
}

function renderOllamaDoctor(result: OllamaDoctorResult | undefined): string {
  if (!result) {
    return "";
  }
  const firstProbe = result.probes.find((probe) => probe.ok) ?? result.probes[0];
  const timings = firstProbe?.timings;
  const timingParts = [
    typeof timings?.model_ms === "number" ? `model ${formatDurationMs(timings.model_ms)}` : "",
    typeof timings?.queue_ms === "number" && timings.queue_ms > 0 ? `queue ${formatDurationMs(timings.queue_ms)}` : "",
    typeof timings?.load_ms === "number" && timings.load_ms > 0 ? `load ${formatDurationMs(timings.load_ms)}` : "",
    typeof timings?.prompt_eval_ms === "number" && timings.prompt_eval_ms > 0 ? `prompt ${formatDurationMs(timings.prompt_eval_ms)}` : "",
    typeof timings?.eval_ms === "number" && timings.eval_ms > 0 ? `gen ${formatDurationMs(timings.eval_ms)}` : "",
  ].filter(Boolean).join(" | ");
  const recommendations = result.summary.recommendations.slice(0, 2);
  const settings = renderDoctorRecommendedSettings(result.summary.recommended_settings);
  const diagnostics = result.summary.diagnostics.slice(0, 2);
  const runtime = renderOllamaRuntime(result.runtime);
  const modelLine = renderOllamaDoctorModels(result.config);
  return `<div class="doctor-result ${escapeHtml(result.summary.status)}">
    <div><strong>Ollama health</strong><span>${escapeHtml(result.summary.status)} | ${escapeHtml(result.summary.bottleneck.replace("_", " "))}${result.summary.warmed_up ? " | warmed" : ""}</span></div>
    ${modelLine ? `<small>${escapeHtml(modelLine)}</small>` : ""}
    ${timingParts ? `<small>${escapeHtml(timingParts)}</small>` : ""}
    ${runtime ? `<small>${escapeHtml(runtime)}</small>` : ""}
    ${diagnostics.map((diagnostic) => `<small>${escapeHtml(diagnostic)}</small>`).join("")}
    ${settings ? `<small>${escapeHtml(settings)}</small>` : ""}
    ${renderAdaptiveRecommendations(result.adaptive_recommendations)}
    ${recommendations.length ? `<ul>${recommendations.map((item) => `<li>${escapeHtml(item)}</li>`).join("")}</ul>` : ""}
  </div>`;
}

function renderOllamaDoctorModels(config: OllamaDoctorResult["config"]): string {
  const model = config.model || "configured model";
  const effective = config.effective_suggest_model || config.suggest_model || model;
  if (effective === model) {
    return `Model: ${model}`;
  }
  return `Model: ${model} | suggestion ${effective}`;
}

function renderOllamaRuntime(runtime: OllamaDoctorResult["runtime"]): string {
  const selected = runtime?.selected_model;
  if (!selected) {
    return "";
  }
  const model = selected.model || selected.name || "configured model";
  if (selected.loaded === false) {
    return `Runtime: ${model} not loaded`;
  }
  if (selected.loaded !== true) {
    return runtime?.api_ps?.ok === false ? "Runtime: /api/ps unavailable" : "";
  }
  const parts = [`Runtime: ${model} loaded`];
  if (typeof selected.context_length === "number") {
    parts.push(`ctx ${selected.context_length}`);
  }
  if (typeof selected.size_vram === "number" && selected.size_vram > 0) {
    parts.push(`vram ${formatBytes(selected.size_vram)}`);
  } else if (typeof selected.size === "number" && selected.size > 0) {
    parts.push(`size ${formatBytes(selected.size)}`);
  }
  if (selected.processor) {
    parts.push(String(selected.processor));
  }
  const expiry = formatRuntimeExpiry(selected.expires_at);
  if (expiry) {
    parts.push(`expires ${expiry}`);
  }
  return parts.join(" | ");
}

function renderDoctorRecommendedSettings(settings: OllamaDoctorResult["summary"]["recommended_settings"]): string {
  if (!settings) {
    return "";
  }
  const parts = [
    typeof settings.suggestion_parallelism === "number" ? `try parallelism ${settings.suggestion_parallelism}` : "",
    typeof settings.suggest_num_predict === "number" ? `try suggest cap ${settings.suggest_num_predict}` : "",
    typeof settings.suggest_model === "string" ? `try suggestion model ${settings.suggest_model}` : "",
  ].filter(Boolean);
  return parts.length ? `Recommendation: ${parts.join(", ")}` : "";
}

function formatBytes(value: number): string {
  const safeValue = Math.max(0, value);
  if (safeValue < 1024) {
    return `${Math.round(safeValue)}B`;
  }
  const units = ["KB", "MB", "GB", "TB"];
  let amount = safeValue / 1024;
  let unit = units[0];
  for (let index = 1; index < units.length && amount >= 1024; index += 1) {
    amount /= 1024;
    unit = units[index];
  }
  return `${amount >= 10 ? amount.toFixed(0) : amount.toFixed(1)}${unit}`;
}

function formatRuntimeExpiry(value: unknown): string {
  if (typeof value !== "string" || !value.trim()) {
    return "";
  }
  const timestamp = Date.parse(value);
  if (!Number.isFinite(timestamp)) {
    return value;
  }
  const seconds = Math.round((timestamp - Date.now()) / 1000);
  return seconds <= 0 ? "expired" : `in ${formatCacheAge(seconds)}`;
}

function renderOllamaQueueWarning(preview: DraftSuggestionPreview): string {
  const parallelism = preview.performance?.parallelism ?? 1;
  if (parallelism <= 1) {
    return "";
  }
  const queued = preview.items.some((item) => {
    const queueMs = item.timings?.queue_ms ?? 0;
    const modelMs = item.timings?.model_ms ?? 0;
    return item.provider.startsWith("ollama:") && queueMs >= 250 && (modelMs <= 0 || queueMs / modelMs >= 0.2);
  });
  if (!queued) {
    return "";
  }
  return `<div class="model-diagnostic">${renderIcon("intent")}<span>Ollama queue time detected with parallelism ${parallelism}; the server may be serializing requests.</span></div>`;
}

function renderSuggestionBatching(preview: DraftSuggestionPreview): string {
  const batchSize = preview.performance?.batch_size ?? 1;
  const saved = preview.performance?.model_calls_saved ?? 0;
  const batchedCalls = preview.performance?.batched_model_calls ?? 0;
  const bulkCalls = preview.performance?.bulk_model_calls ?? 0;
  const fallbackItems = preview.performance?.fallback_item_count ?? 0;
  const strategy = preview.performance?.strategy;
  const fullDiffFiles = preview.performance?.full_diff_file_count ?? 0;
  const fullDiffPatchChars = preview.performance?.full_diff_patch_chars ?? 0;
  if (batchSize <= 1 && saved <= 0 && batchedCalls <= 0 && bulkCalls <= 0 && !strategy) {
    return "";
  }
  const parts = [
    strategy ? `${strategy}` : "",
    batchSize > 1 ? `batched ${batchSize}/item` : "",
    bulkCalls > 0 && fullDiffFiles > 0 ? `${fullDiffFiles} file${fullDiffFiles === 1 ? "" : "s"}` : "",
    bulkCalls > 0 && fullDiffPatchChars > 0 ? `${formatCompactCount(fullDiffPatchChars)} patch` : "",
    saved > 0 ? `saved ${saved} call${saved === 1 ? "" : "s"}` : "",
    batchedCalls > 0 ? `${batchedCalls} batch call${batchedCalls === 1 ? "" : "s"}` : "",
    fallbackItems > 0 ? `fallback ${fallbackItems} item${fallbackItems === 1 ? "" : "s"}` : "",
  ].filter(Boolean);
  return parts.length ? `<div class="model-diagnostic">${renderIcon("intent")}<span>${escapeHtml(parts.join(" | "))}</span></div>` : "";
}

function renderAdaptiveRecommendations(
  adaptive: DraftSuggestionPreview["adaptive_recommendations"] | OllamaDoctorResult["adaptive_recommendations"],
): string {
  const recommendations = adaptive?.recommendations?.slice(0, 2) ?? [];
  if (!recommendations.length) {
    return "";
  }
  const text = recommendations
    .map((item) => `${item.title}${item.confidence ? ` (${item.confidence})` : ""}: ${item.detail}`)
    .join(" | ");
  return `<div class="model-diagnostic">${renderIcon("intent")}<span>Adaptive advice: ${escapeHtml(text)}</span></div>`;
}

function renderAiRunDetails(preview: DraftSuggestionPreview): string {
  const privacy = preview.privacy;
  const performance = preview.performance;
  const parts = [
    privacy?.mode ? `mode ${privacy.mode}` : "",
    privacy?.provider ? `provider ${privacy.provider}` : "",
    typeof privacy?.raw_patch_chars_available === "number" ? `${formatCompactCount(privacy.raw_patch_chars_available)} patch chars available` : "",
    typeof privacy?.raw_patch_chars_sent === "number" ? `${formatCompactCount(privacy.raw_patch_chars_sent)} patch chars sent` : "",
    typeof performance?.prompt_chars === "number" ? `${formatCompactCount(performance.prompt_chars)} prompt chars` : "",
    typeof performance?.model_call_count === "number" ? `${performance.model_call_count} request${performance.model_call_count === 1 ? "" : "s"}` : "",
  ].filter(Boolean);
  if (!parts.length) {
    return "";
  }
  const willSend = privacy?.will_send?.length ? `<small>Will send: ${escapeHtml(privacy.will_send.join(", "))}</small>` : "";
  const willNotSend = privacy?.will_not_send?.length ? `<small>Will not send: ${escapeHtml(privacy.will_not_send.join(", "))}</small>` : "";
  return `<details class="ai-run-details">
    <summary>${renderIcon("intent")}<span>AI Run Details</span><small>${escapeHtml(parts.join(" | "))}</small></summary>
    ${willSend}
    ${willNotSend}
  </details>`;
}

function renderItemAiDetails(item: DraftSuggestionItem): string {
  const request = item.ai_request;
  const response = item.ai_response;
  if (!request && !response && !item.request_envelope) {
    return "";
  }
  const summary = [
    request?.privacy_mode ? `mode ${request.privacy_mode}` : "",
    request?.request_hash ? `request ${request.request_hash.slice(0, 12)}` : "",
    typeof request?.prompt_chars === "number" ? `${formatCompactCount(request.prompt_chars)} prompt chars` : "",
    typeof request?.raw_patch_chars_sent === "number" ? `${formatCompactCount(request.raw_patch_chars_sent)} patch chars sent` : "",
    response?.parse_result ? `parse ${response.parse_result}` : "",
  ].filter(Boolean).join(" | ");
  const envelope = item.request_envelope
    ? `<details class="payload"><summary>Payload preview</summary><pre tabindex="0">${escapeHtml(JSON.stringify(item.request_envelope, null, 2))}</pre></details>`
    : "";
  return `<details class="evidence ai-item-details">
    <summary>AI request <span>${escapeHtml(summary || item.item_id)}</span></summary>
    ${request ? `<pre>${escapeHtml(JSON.stringify(request, null, 2))}</pre>` : ""}
    ${response ? `<pre>${escapeHtml(JSON.stringify(response, null, 2))}</pre>` : ""}
    ${envelope}
  </details>`;
}

function renderSuggestionCacheBadge(item: DraftSuggestionItem): string {
  if (!item.cache?.hit) {
    return "";
  }
  const age = typeof item.cache.age_seconds === "number" ? ` ${formatCacheAge(item.cache.age_seconds)}` : "";
  return `<span class="badge cached">cached${escapeHtml(age)}</span>`;
}

function renderSuggestionProvisionalBadge(item: DraftSuggestionItem): string {
  if (item.provisional) {
    return `<span class="badge provisional">provisional</span>`;
  }
  return "";
}

function renderSuggestionDiagnostics(item: DraftSuggestionItem): string {
  const timings = item.timings;
  const budgetText = formatSuggestionPromptBudget(item.prompt_budget, timings);
  const fullDiffText = formatSuggestionFullDiff(item);
  const evidenceText = [budgetText ? `Prompt budget: ${budgetText}` : "", fullDiffText].filter(Boolean).join(" | ");
  if (!timings || !item.provider.startsWith("ollama:")) {
    return evidenceText
      ? `<small class="suggestion-diagnostics">${escapeHtml(evidenceText)}</small>`
      : "";
  }
  const candidates = suggestionTimingCandidates(timings);
  if (!candidates.length) {
    return evidenceText
      ? `<small class="suggestion-diagnostics">${escapeHtml(evidenceText)}</small>`
      : "";
  }
  const dominant = candidates.reduce((best, entry) => entry.value > best.value ? entry : best, candidates[0]);
  const tokenRate = typeof timings.tokens_per_second === "number" ? ` | ${timings.tokens_per_second.toFixed(1)} tok/s` : "";
  const tokenCounts = typeof timings.prompt_tokens === "number" || typeof timings.eval_tokens === "number"
    ? ` | ${timings.prompt_tokens ?? 0}/${timings.eval_tokens ?? 0} tok`
    : "";
  const evidence = evidenceText ? ` | ${evidenceText}` : "";
  return `<small class="suggestion-diagnostics">Ollama bottleneck: ${escapeHtml(dominant.label)} ${formatDurationMs(dominant.value)}${tokenRate}${tokenCounts}${escapeHtml(evidence)}</small>`;
}

function formatSuggestionFullDiff(item: DraftSuggestionItem): string {
  const fullDiff = item.full_diff;
  const timings = item.timings;
  const fileCount = fullDiff?.file_count ?? timings?.file_count;
  const patchChars = fullDiff?.patch_chars ?? timings?.patch_chars;
  const missingPatchCount = fullDiff?.missing_patch_count ?? timings?.missing_patch_count;
  if (typeof fileCount !== "number" && typeof patchChars !== "number") {
    return "";
  }
  const parts = [
    typeof fileCount === "number" ? `full diff ${fileCount} file${fileCount === 1 ? "" : "s"}` : "full diff",
    typeof patchChars === "number" ? `${formatCompactCount(patchChars)} patch chars` : "",
    typeof missingPatchCount === "number" && missingPatchCount > 0 ? `${missingPatchCount} missing patch${missingPatchCount === 1 ? "" : "es"}` : "",
  ].filter(Boolean);
  return parts.join(", ");
}

function suggestionTimingCandidates(timings: DraftSuggestionItem["timings"]): { label: string; value: number }[] {
  if (!timings) {
    return [];
  }
  return [
    { label: "queue", value: timings.queue_ms },
    { label: "load", value: timings.load_ms },
    { label: "prompt eval", value: timings.prompt_eval_ms },
    { label: "generation", value: timings.eval_ms },
  ].filter((entry): entry is { label: string; value: number } => typeof entry.value === "number" && entry.value > 0);
}

function formatSuggestionPromptBudget(
  budget: DraftSuggestionItem["prompt_budget"],
  timings?: DraftSuggestionItem["timings"],
): string {
  if (!budget) {
    return "";
  }
  const parts: string[] = [];
  if (typeof budget.prompt_chars === "number") {
    parts.push(`${formatCompactCount(budget.prompt_chars)} chars`);
  }
  parts.push(...formatBudgetRatio("files", budget.files_included, budget.files_total));
  parts.push(...formatBudgetRatio("hunks", budget.hunks_included, budget.hunks_total));
  if (isPromptEvalDominant(timings)) {
    const skipped = [
      formatSkippedBudget("files", budget.files_skipped),
      formatSkippedBudget("hunks", budget.hunks_skipped),
    ].filter(Boolean);
    if (skipped.length) {
      parts.push(`skipped ${skipped.join(", ")}`);
    }
  }
  return parts.join(" | ");
}

function formatBudgetRatio(label: string, included?: number, total?: number): string[] {
  if (typeof included !== "number" || typeof total !== "number" || total <= 0) {
    return [];
  }
  return [`${label} ${included}/${total}`];
}

function formatSkippedBudget(label: string, skipped?: number): string {
  return typeof skipped === "number" && skipped > 0 ? `${skipped} ${label}` : "";
}

function isPromptEvalDominant(timings?: DraftSuggestionItem["timings"]): boolean {
  const candidates = suggestionTimingCandidates(timings);
  if (!candidates.length) {
    return false;
  }
  const dominant = candidates.reduce((best, entry) => entry.value > best.value ? entry : best, candidates[0]);
  return dominant.label === "prompt eval";
}

function formatCompactCount(value: number): string {
  if (Math.abs(value) < 1000) {
    return String(Math.round(value));
  }
  return `${(value / 1000).toFixed(value < 10000 ? 1 : 0)}k`;
}

const SEMANTIC_VERDICT_LABELS: Record<string, string> = {
  "style-only": "style only",
  "refactor-only": "refactor only",
  additive: "additive",
  behavioral: "behavioral",
  unreviewed: "unreviewed",
};

const SEMANTIC_GROUP_LABELS: [keyof SemanticEvidence["group_counts"], string][] = [
  ["MEANINGFUL_CHANGE", "meaningful"],
  ["REFACTORING", "refactoring"],
  ["MOVED_CODE", "moved"],
  ["IGNORED_STYLE", "style"],
  ["NOISE_SUPPRESSED", "noise"],
];

export function renderSemanticVerdictBadge(semantic: SemanticEvidence | null | undefined): string {
  if (!semantic) {
    return "";
  }
  const verdict = String(semantic.verdict || "unreviewed");
  const label = SEMANTIC_VERDICT_LABELS[verdict] ?? verdict;
  const title = `IntentumDiff ${semantic.engine_version || ""}: ${semantic.summary}`.trim();
  return `<span class="badge semantic semantic-${escapeHtml(verdict)}" title="${escapeHtml(title)}">${escapeHtml(label)}</span>`;
}

function semanticSymbolNames(entries: string[] | undefined): string[] {
  return (entries ?? []).map((entry) => entry.split(" in ")[0]);
}

function renderSemanticSymbolRow(label: string, entries: string[] | undefined): string {
  const names = semanticSymbolNames(entries);
  if (!names.length) {
    return "";
  }
  return `<div class="semantic-symbols"><span>${escapeHtml(label)}</span>${names
    .map((name) => `<code title="${escapeHtml(name)}">${escapeHtml(name)}</code>`)
    .join("")}</div>`;
}

export function renderSemanticEvidence(item: DraftItem): string {
  const semantic = item.semantic;
  if (!semantic) {
    return "";
  }
  const counts = SEMANTIC_GROUP_LABELS
    .filter(([kind]) => (semantic.group_counts?.[kind] ?? 0) > 0)
    .map(([kind, label]) => `<span class="semantic-count ${escapeHtml(label)}">${escapeHtml(label)} ${semantic.group_counts[kind]}</span>`)
    .join("");
  const alerts: string[] = [];
  if (semantic.guardrails?.length) {
    const rules = [...new Set(semantic.guardrails.map((violation) => `${violation.rule_id} (${violation.severity})`))];
    alerts.push(`Protected config guardrail: ${rules.slice(0, 3).join(", ")}`);
  }
  if (item.commit_signals?.includes("semantic:api-break-candidate")) {
    alerts.push("Public symbols were removed, renamed, or changed signature; confirm whether this is breaking.");
  }
  if (item.commit_signals?.includes("semantic:conflict")) {
    alerts.push("The commit message claims a behavior change, but IntentumDiff found formatting-only edits.");
  }
  if (semantic.files_unreviewed > 0) {
    alerts.push(`${semantic.files_unreviewed} file(s) could not be semantically reviewed.`);
  }
  const crossFile = (semantic.cross_file ?? []).map((change) =>
    `${change.symbol_name}: ${change.old_file} -> ${change.new_file}`,
  );
  const verdict = SEMANTIC_VERDICT_LABELS[String(semantic.verdict)] ?? String(semantic.verdict);
  const scope = `${plural(semantic.files_reviewed, "file")}${semantic.languages?.length ? `, ${semantic.languages.slice(0, 4).join(", ")}` : ""}`;
  return `<details class="semantic-evidence${alerts.length ? " has-alerts" : ""}">
    <summary>What changed <span>${escapeHtml(verdict)}, ${escapeHtml(scope)}</span></summary>
    ${counts ? `<div class="semantic-counts">${counts}</div>` : ""}
    ${alerts.map((alert) => `<div class="semantic-alert">${renderIcon("warning")}<span>${escapeHtml(alert)}</span></div>`).join("")}
    ${renderSemanticSymbolRow("Added", semantic.added_symbols)}
    ${renderSemanticSymbolRow("Removed", semantic.removed_symbols)}
    ${renderSemanticSymbolRow("Renamed", semantic.renamed_symbols)}
    ${renderSemanticSymbolRow("Signature", semantic.signature_changes)}
    ${renderSemanticSymbolRow("Optional params", semantic.extended_signatures)}
    ${renderSemanticSymbolRow("Cross-file", crossFile)}
    ${semantic.style_only_files?.length ? `<div class="semantic-files">Style-only: ${escapeHtml(semantic.style_only_files.slice(0, 5).join(", "))}</div>` : ""}
    <small class="semantic-engine">Reviewed by IntentumDiff ${escapeHtml(semantic.engine_version || "")}${semantic.complete ? "" : " (partial review)"}</small>
  </details>`;
}

function renderChangesetCommits(
  item: DraftItem,
  commitsBySha: Map<string, RepositoryCommit> = new Map(),
  conventionalCommits: Record<string, ConventionalCommitDraft> | undefined = undefined,
  conventionalCommitErrors: Record<string, string> | undefined = undefined,
  modelBusy = false,
): string {
  const shas = item.commit_shas ?? [];
  if (!shas.length) {
    return `<div class="changeset-commits empty">No commits are linked to this change.</div>`;
  }
  const visibleShas = shas.slice(0, 50);
  const hiddenCount = shas.length - visibleShas.length;
  const reason = changesetGroupingReason(item);
  const derivedBySha = derivedConventionalBySha(item);
  return `<details class="changeset-commits">
    <summary>Commits <span>${shas.length}</span></summary>
    <div class="changeset-reason">${escapeHtml(reason)}</div>
    <ol>
      ${visibleShas.map((sha) => {
        const commit = commitForSha(commitsBySha, sha);
        const subject = commit?.subject ?? "Commit message not loaded yet. Refresh to load it.";
        const fullSha = escapeHtml(commit?.sha ?? sha);
        const derived = derivedBySha.get(sha);
        const conventionalDraft = conventionalDraftForSha(conventionalCommits, sha);
        const conventionalError = conventionalErrorForSha(conventionalCommitErrors, sha);
        return `<li>
          <button class="commit-ref" data-action="openCommit" data-sha="${fullSha}" title="Open this commit">
            <code>${escapeHtml(sha.slice(0, 7))}</code>
          </button>
          <div class="commit-message" title="${escapeHtml(subject)}">
            <span>${escapeHtml(subject)}</span>
            ${derived ? `<code class="derived-conventional" title="${escapeHtml(derivedCommitTitle(derived))}">${escapeHtml(derived.message ?? derivedCommitMessage(derived))}</code>` : ""}
            ${conventionalDraft ? renderConventionalCommitDraft(conventionalDraft) : ""}
            ${conventionalError ? renderConventionalCommitError(conventionalError) : ""}
          </div>
          <small>${commit?.prNumber ? escapeHtml(`PR #${commit.prNumber}`) : ""}</small>
          <details class="menu">
            <summary title="More actions for this commit" aria-label="More actions for commit ${escapeHtml(sha.slice(0, 7))}">${renderIcon("more")}</summary>
            <div class="menu-list">
              <button class="commit-generate model-action" data-action="inferConventionalCommit" data-sha="${fullSha}"${modelBusy ? " disabled" : ""} title="Write a Conventional Commits message from this commit's diff and copy it">Suggest a commit message</button>
              <hr>
              <button data-action="useBase" data-ref="${fullSha}" title="Draft notes for everything after this commit">Start the range after this commit</button>
              <button class="commit-head" data-action="useHead" data-ref="${fullSha}" title="Draft notes for everything up to this commit">End the range at this commit</button>
            </div>
          </details>
        </li>`;
      }).join("")}
    </ol>
    ${hiddenCount > 0 ? `<small>${hiddenCount} more commit(s) in this change.</small>` : ""}
  </details>`;
}

function conventionalDraftForSha(
  conventionalCommits: Record<string, ConventionalCommitDraft> | undefined,
  sha: string,
): ConventionalCommitDraft | undefined {
  if (!conventionalCommits) {
    return undefined;
  }
  return conventionalCommits[sha]
    ?? Object.entries(conventionalCommits).find(([candidate]) => candidate.startsWith(sha) || sha.startsWith(candidate))?.[1];
}

function conventionalErrorForSha(
  conventionalCommitErrors: Record<string, string> | undefined,
  sha: string,
): string | undefined {
  if (!conventionalCommitErrors) {
    return undefined;
  }
  return conventionalCommitErrors[sha]
    ?? Object.entries(conventionalCommitErrors).find(([candidate]) => candidate.startsWith(sha) || sha.startsWith(candidate))?.[1];
}

function renderConventionalCommitDraft(draft: ConventionalCommitDraft): string {
  const message = draft.message || [draft.header, "", ...(draft.body ?? []).map((line) => `- ${line}`)].join("\n").trim();
  const confidence = typeof draft.confidence === "number" ? `confidence ${draft.confidence.toFixed(2)}` : "generated";
  const provider = draft.privacy?.provider || draft.model || "configured";
  const privacyMode = draft.privacy?.mode || "metadata-only";
  const patchChars = typeof draft.privacy?.raw_patch_chars_sent === "number" ? draft.privacy.raw_patch_chars_sent : 0;
  const evidenceMode = draft.evidence_mode || "subject-hint";
  const requestPayload = draft.ai_request && Object.keys(draft.ai_request).length
    ? JSON.stringify(draft.ai_request, null, 2)
    : "";
  return `<details class="conventional-draft" open>
    <summary><span>${escapeHtml(draft.header)}</span><small>${escapeHtml([evidenceMode, provider, confidence, `privacy ${privacyMode}`, `${patchChars} patch chars sent`].join(" | "))}</small><button class="copy" data-action="copyText" data-copy-label="conventional commit" title="Copy conventional commit">${renderIcon("copy")}<span>Copy</span></button></summary>
    <pre>${escapeHtml(message)}</pre>
    ${requestPayload ? `<details class="conventional-ai-request"><summary>AI request</summary><pre>${escapeHtml(requestPayload)}</pre></details>` : ""}
  </details>`;
}

function renderConventionalCommitError(error: string): string {
  return `<div class="conventional-error">${renderIcon("warning")}<span>${escapeHtml(error)}</span></div>`;
}

function derivedConventionalBySha(item: DraftItem): Map<string, NonNullable<DraftItem["derived_conventional_commits"]>[number]> {
  const bySha = new Map<string, NonNullable<DraftItem["derived_conventional_commits"]>[number]>();
  (item.derived_conventional_commits ?? []).forEach((entry) => {
    if (entry.sha) {
      bySha.set(entry.sha, entry);
    }
  });
  return bySha;
}

function derivedCommitMessage(entry: NonNullable<DraftItem["derived_conventional_commits"]>[number]): string {
  const scope = entry.scope ? `(${entry.scope})` : "";
  const breaking = entry.breaking ? "!" : "";
  return `${entry.type ?? "chore"}${scope}${breaking}: ${entry.description ?? "update commit diff"}`;
}

function derivedCommitTitle(entry: NonNullable<DraftItem["derived_conventional_commits"]>[number]): string {
  const base = entry.initial_commit ? "initial commit" : `previous ${entry.previous_sha ?? "unknown"}`;
  const confidence = typeof entry.confidence === "number" ? `; confidence ${entry.confidence.toFixed(2)}` : "";
  const model = entry.model ? `; ${entry.model}` : "";
  return `Derived from diff against ${base}${confidence}${model}`;
}

function changesetGroupingReason(item: DraftItem): string {
  if (item.grouping_reason?.trim()) {
    return item.grouping_reason.trim();
  }
  if (item.pr_number) {
    return `Grouped because they belong to pull request #${item.pr_number}.`;
  }
  if ((item.commit_shas?.length ?? 0) > 1) {
    return "Grouped because these commits share a Conventional Commits scope.";
  }
  return "One commit, so it stands on its own.";
}

function renderPublishedReleaseNotes(items: { id: string; title: string; summary: string; status?: string; source?: string }[]): string {
  if (!items.length) {
    return renderEmptyState("document", "No notes recorded", "This release has no notes saved with it.");
  }
  return `<div class="release-note-list">${items.map((item) => `<p>
    <strong>${escapeHtml(item.title)}</strong>
    <span>${escapeHtml(item.summary)}</span>
    <small>${escapeHtml([item.status, item.source].filter(Boolean).join(" | ") || item.id)}</small>
  </p>`).join("")}</div>`;
}

function renderReleaseCommits(commits: { sha: string; subject: string; prNumber: number | null }[], title: string): string {
  if (!commits.length) {
    return "";
  }
  return `<details class="sub-panel">
    <summary>${escapeHtml(title)}<span>${commits.length}</span></summary>
    ${commits.slice(0, 12).map((commit) => `<div class="source-row release-commit">
      <button class="source-main" data-action="useBase" data-ref="${escapeHtml(commit.sha)}" title="Draft notes for everything after this commit">
        <span>${escapeHtml(commit.prNumber ? `PR #${commit.prNumber}` : commit.sha.slice(0, 7))}</span>
        <small>${escapeHtml(commit.subject)}</small>
      </button>
      <button class="source-slot" data-action="useHead" data-ref="${escapeHtml(commit.sha)}" title="Draft notes for everything up to this commit">End here</button>
    </div>`).join("")}
    ${commits.length > 12 ? `<small>${commits.length - 12} more in the Repository view.</small>` : ""}
  </details>`;
}

function renderSuggestionComparison(item: DraftSuggestionItem): string {
  const first = item.suggestion_details?.[0];
  const suggested = first?.comparison?.suggested ?? item.suggestions[0] ?? "";
  if (!suggested) {
    return `<small>${escapeHtml(item.current_summary)}</small>`;
  }
  return `<div class="compare">
    <div><strong>Current</strong><span>${escapeHtml(item.current_summary)}</span></div>
    <div><strong>Suggested</strong><span>${escapeHtml(suggested)}</span></div>
  </div>`;
}

function renderProviderReasoning(item: DraftSuggestionItem): string {
  const reasoning = item.provider_reasoning?.trim();
  if (!reasoning) {
    return "";
  }
  return `<details class="reasoning">
    <summary>Provider reasoning <span>${reasoning.length}</span><button class="copy" data-action="copyText" data-copy-label="provider reasoning" title="Copy provider reasoning">${renderIcon("copy")}<span>Copy</span></button></summary>
    <pre>${escapeHtml(reasoning)}</pre>
  </details>`;
}

function renderSuggestionEvidence(item: DraftSuggestionItem): string {
  const evidence = item.source_evidence ?? [];
  if (!evidence.length) {
    return "";
  }
  return `<details class="evidence">
    <summary>Evidence <span>${evidence.length}</span></summary>
    ${evidence.slice(0, 8).map((entry) => `<div class="evidence-row">
      <span>${escapeHtml(entry.kind)}</span>
      <strong>${escapeHtml(entry.label)}</strong>
      <small>${escapeHtml(entry.detail)}</small>
    </div>`).join("")}
  </details>`;
}

function renderSimilarity(item: DraftSuggestionItem, suggestion: string): string {
  const detail = item.suggestion_details?.find((entry) => entry.summary === suggestion);
  if (!detail) {
    return "";
  }
  const specificity = typeof detail.specificity_score === "number"
    ? ` - ${Math.round(detail.specificity_score * 100)}% specific`
    : "";
  return `<small>${Math.round(detail.similarity_to_current * 100)}% similar to current${specificity}</small>`;
}

function renderRejectedSuggestions(item: DraftSuggestionItem): string {
  const rejected = item.rejected_candidates ?? [];
  if (!rejected.length) {
    return "";
  }
  return `<details class="rejected">
    <summary>Rejected <span>${rejected.length}</span></summary>
    ${rejected.slice(0, 5).map((entry) => `<div class="rejected-row">
      <strong>${escapeHtml(entry.reason)}</strong>
      <span>${Math.round((entry.specificity_score ?? entry.similarity_to_current) * 100)}%</span>
      <small>${escapeHtml(entry.summary)}</small>
    </div>`).join("")}
  </details>`;
}

function renderRequests(requests: CommandRequestSnapshot[], openWhenIdle = false): string {
  if (!requests.length) {
    return "";
  }
  const runningCount = requests.filter((request) => request.status === "running").length;
  return `<details class="section tree-section requests" ${runningCount || openWhenIdle ? "open" : ""}>
    <summary class="section-title">REQUESTS <span>${runningCount ? `${runningCount} running` : `${requests.length} recent`}</span></summary>
    ${requests.slice(0, 8).map(renderRequest).join("")}
  </details>`;
}

function renderRequest(request: CommandRequestSnapshot): string {
  const command = [request.command, ...request.args].join(" ");
  const output = request.stderr || request.stdout || request.error || "";
  const activity = request.activity?.length ? request.activity : parseActivityFromOutput(output);
  return `<details class="request" ${request.status === "running" ? "open" : ""}>
    <summary>
      <span class="request-label">${escapeHtml(request.label || request.command)}</span>
      ${renderRequestStatus(request.status)}
      ${request.status === "running" ? `<button class="request-stop" data-action="cancelRequest" data-request="${request.id}" title="Stop this request">Stop</button>` : ""}
    </summary>
    <div class="sub-panel command-panel"><code>${escapeHtml(command)}</code></div>
    ${activity.length ? renderActivity(request.id, activity) : `<div class="sub-panel"><small>No model activity yet.</small></div>`}
    ${output ? `<details class="sub-panel raw"><summary>Raw output</summary><pre tabindex="0" data-scroll-key="request-${request.id}-raw">${escapeHtml(output)}</pre></details>` : ""}
  </details>`;
}

function renderRequestStatus(status: CommandRequestSnapshot["status"]): string {
  const spinner = status === "running" ? `<span class="spinner" aria-hidden="true"></span>` : "";
  return `<span class="badge request-status ${escapeHtml(status)}">${spinner}<span>${escapeHtml(status)}</span></span>`;
}

function renderActivity(requestId: number, activity: NonNullable<CommandRequestSnapshot["activity"]>): string {
  const latest = activity.slice(-20).reverse();
  return `<section class="sub-panel activity-panel">
    <div class="sub-panel-title">Latest activity</div>
    <ol class="activity">
    ${latest.map((entry) => `<li class="${escapeHtml(entry.category)}">
      <time>${escapeHtml(formatActivityTime(entry.receivedAt))}</time>
      <span>
        ${escapeHtml(formatActivityMessage(entry))}
        ${entry.payload ? renderActivityPayload(requestId, entry) : ""}
      </span>
    </li>`).join("")}
    </ol>
  </section>`;
}

function renderActivityPayload(requestId: number, entry: NonNullable<CommandRequestSnapshot["activity"]>[number]): string {
  const label = formatPayloadLabel(entry);
  const open = "";
  const streamClass = entry.event === "stream_chunk" ? " stream-payload" : "";
  const scrollKey = activityPayloadScrollKey(requestId, entry);
  const scrollClass = entry.event === "stream_chunk" ? " class=\"stream-scroll\"" : "";
  return `<details class="payload${streamClass}"${open}><summary>${escapeHtml(label)}<button class="copy" data-action="copyText" data-copy-label="${escapeHtml(label.toLowerCase())}" title="Copy payload">${renderIcon("copy")}<span>Copy</span></button></summary><pre${scrollClass} tabindex="0" data-scroll-key="${escapeHtml(scrollKey)}">${escapeHtml(entry.payload ?? "")}</pre></details>`;
}

function activityPayloadScrollKey(requestId: number, entry: NonNullable<CommandRequestSnapshot["activity"]>[number]): string {
  if (entry.event === "stream_chunk") {
    const task = String(entry.attributes?.task ?? "task");
    const kind = String(entry.attributes?.kind ?? "stream");
    return `request-${requestId}-stream-${task}-${kind}`;
  }
  return `request-${requestId}-payload-${entry.id}`;
}

function scrollStateScript(): string {
  return `
    const SCROLL_THRESHOLD = 12;
    let restoringScroll = false;
    function getStoredState() {
      return vscode.getState() || {};
    }
    function getScrollState() {
      const state = getStoredState();
      return state.scrollState || { windowY: 0, panes: {} };
    }
    function isPinnedToBottom(element) {
      return element.scrollHeight - element.scrollTop - element.clientHeight <= SCROLL_THRESHOLD;
    }
    function saveScrollState() {
      if (restoringScroll) return;
      const scrollState = { windowY: window.scrollY, panes: {} };
      document.querySelectorAll('[data-scroll-key]').forEach((element) => {
        const key = element.dataset.scrollKey;
        if (!key) return;
        scrollState.panes[key] = {
          top: element.scrollTop,
          pinned: isPinnedToBottom(element),
        };
      });
      vscode.setState({ ...getStoredState(), scrollState });
    }
    function restoreScrollState() {
      restoringScroll = true;
      const scrollState = getScrollState();
      document.querySelectorAll('[data-scroll-key]').forEach((element) => {
        const key = element.dataset.scrollKey;
        const saved = key ? scrollState.panes[key] : undefined;
        if (element.classList.contains('stream-scroll') && (!saved || saved.pinned)) {
          element.scrollTop = element.scrollHeight;
          return;
        }
        if (saved) {
          element.scrollTop = saved.top;
        }
      });
      if (typeof scrollState.windowY === 'number') {
        window.scrollTo(0, scrollState.windowY);
      }
      requestAnimationFrame(() => {
        restoringScroll = false;
      });
    }
    window.addEventListener('scroll', saveScrollState, { passive: true });
    document.addEventListener('scroll', saveScrollState, { capture: true, passive: true });
    window.addEventListener('beforeunload', saveScrollState);
    requestAnimationFrame(restoreScrollState);
  `;
}

function parseActivityFromOutput(output: string): NonNullable<CommandRequestSnapshot["activity"]> {
  const entries: NonNullable<CommandRequestSnapshot["activity"]> = [];
  output.split(/\r?\n/).forEach((line, index) => {
    const trimmed = line.trim();
    if (trimmed) {
      const parsed = parseActivityLine(trimmed);
      entries.push({
        id: index,
        stream: "stderr",
        category: activityCategory(trimmed),
        ...parsed,
        receivedAt: "",
      });
    }
  });
  return mergeStreamActivity(entries);
}

function formatActivityMessage(entry: NonNullable<CommandRequestSnapshot["activity"]>[number]): string {
  if (entry.category === "progress") {
    const attrs = entry.attributes ?? {};
    const label = stringAttr(attrs, "label") ?? entry.message;
    const detail = stringAttr(attrs, "detail");
    const text = detail && !label.includes(detail) ? `${label} - ${detail}` : label;
    const counts = formatProgressText(entry);
    return counts ? `${text} (${counts})` : text;
  }
  if (entry.event === "prompt_budget") {
    return formatPromptBudget(entry);
  }
  if (entry.event === "stream_chunk") {
    const kind = streamKindLabel(String(entry.attributes?.kind ?? "model"));
    const chunks = typeof entry.attributes?.chunks === "number" ? entry.attributes.chunks : 1;
    return `${capitalize(kind)} streaming... ${chunks} chunk${chunks === 1 ? "" : "s"}`;
  }
  if (entry.event && entry.payload) {
    return entry.event.replace(/_/g, " ");
  }
  return entry.message.replace(/^\[verlato:model\]\s*/, "");
}

function formatPromptBudget(entry: NonNullable<CommandRequestSnapshot["activity"]>[number]): string {
  const attrs = entry.attributes ?? {};
  return [
    "prompt budget",
    `files=${numberAttr(attrs, "files_included")}/${numberAttr(attrs, "files_total")}`,
    `commits=${numberAttr(attrs, "commits_included")}/${numberAttr(attrs, "commits_total")}`,
    `hunks=${numberAttr(attrs, "hunks_included")}/${numberAttr(attrs, "hunks_total")}`,
    `chars=${numberAttr(attrs, "prompt_chars")}`,
  ].join(" ");
}

function numberAttr(attrs: Record<string, unknown>, key: string): number {
  return typeof attrs[key] === "number" ? attrs[key] : 0;
}

function optionalNumberAttr(attrs: Record<string, unknown>, key: string): number | undefined {
  return typeof attrs[key] === "number" && Number.isFinite(attrs[key]) ? attrs[key] : undefined;
}

function stringAttr(attrs: Record<string, unknown>, key: string): string | undefined {
  return typeof attrs[key] === "string" ? attrs[key] : undefined;
}

function formatPayloadLabel(entry: NonNullable<CommandRequestSnapshot["activity"]>[number]): string {
  if (entry.event === "stream_chunk") {
    const kind = streamKindLabel(String(entry.attributes?.kind ?? "stream"));
    const chars = typeof entry.attributes?.chars === "number" ? ` ${entry.attributes.chars} chars` : "";
    return `${capitalize(kind)} stream${chars}${entry.attributes?.redacted ? " redacted" : ""}`;
  }
  const chars = typeof entry.attributes?.chars === "number" ? ` ${entry.attributes.chars} chars` : "";
  return `Payload${chars}${entry.attributes?.redacted ? " redacted" : ""}`;
}

function activityCategory(line: string): "model" | "progress" | "suggestion" | "process" {
  if (line.startsWith("[verlato:model]")) {
    return "model";
  }
  if (line.startsWith("[verlato:progress]")) {
    return "progress";
  }
  if (line.startsWith("[verlato:suggestion]")) {
    return "suggestion";
  }
  return "process";
}

function parseActivityLine(line: string): {
  message: string;
  event?: string;
  attributes?: Record<string, unknown>;
  payload?: string;
} {
  const progress = parseProgressActivityLine(line);
  if (progress) {
    return progress;
  }
  const suggestion = parseSuggestionActivityLine(line);
  if (suggestion) {
    return suggestion;
  }
  const jsonPrefix = "[verlato:model] json ";
  if (!line.startsWith(jsonPrefix)) {
    const streamChunk = parseStreamChunkLine(line);
    if (streamChunk) {
      return streamChunk;
    }
    return { message: line };
  }
  try {
    const parsed = JSON.parse(line.slice(jsonPrefix.length)) as {
      event?: unknown;
      message?: unknown;
      attributes?: unknown;
      payload?: unknown;
    };
    return {
      message: typeof parsed.message === "string" ? parsed.message : line,
      event: typeof parsed.event === "string" ? parsed.event : undefined,
      attributes: isRecord(parsed.attributes) ? parsed.attributes : undefined,
      payload: typeof parsed.payload === "string" ? parsed.payload : undefined,
    };
  } catch {
    return { message: line };
  }
}

function parseProgressActivityLine(line: string): {
  message: string;
  event: string;
  attributes: Record<string, unknown>;
} | undefined {
  const jsonPrefix = "[verlato:progress] json ";
  if (!line.startsWith(jsonPrefix)) {
    return undefined;
  }
  try {
    const parsed = JSON.parse(line.slice(jsonPrefix.length)) as Record<string, unknown>;
    const label = typeof parsed.label === "string" ? parsed.label : "Progress update";
    const detail = typeof parsed.detail === "string" ? parsed.detail : "";
    return {
      message: detail ? `${label} - ${detail}` : label,
      event: typeof parsed.event === "string" ? parsed.event : "progress",
      attributes: parsed,
    };
  } catch {
    return {
      message: line,
      event: "progress",
      attributes: {},
    };
  }
}

function parseSuggestionActivityLine(line: string): {
  message: string;
  event: string;
  attributes: Record<string, unknown>;
} | undefined {
  const jsonPrefix = "[verlato:suggestion] json ";
  if (!line.startsWith(jsonPrefix)) {
    return undefined;
  }
  try {
    const parsed = JSON.parse(line.slice(jsonPrefix.length)) as Record<string, unknown>;
    const event = typeof parsed.event === "string" ? parsed.event : "suggestion";
    return {
      message: suggestionActivityMessage(event, parsed, line),
      event,
      attributes: parsed,
    };
  } catch {
    return {
      message: line,
      event: "suggestion",
      attributes: {},
    };
  }
}

function suggestionActivityMessage(event: string, attrs: Record<string, unknown>, fallback: string): string {
  const itemId = typeof attrs.item_id === "string" ? attrs.item_id : undefined;
  if (event === "suggestion_preview_started") {
    const total = typeof attrs.total === "number" ? ` for ${attrs.total} item(s)` : "";
    return `Suggestion preview started${total}`;
  }
  if (event === "suggestion_item_result") {
    return itemId ? `Generated suggestion for ${itemId}` : "Generated suggestion";
  }
  if (event === "suggestion_item_provisional") {
    return itemId ? `Prepared suggestion evidence for ${itemId}` : "Prepared suggestion evidence";
  }
  if (event === "suggestion_item_failed") {
    return itemId ? `Suggestion failed for ${itemId}` : "Suggestion failed";
  }
  return fallback;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function parseStreamChunkLine(line: string): {
  message: string;
  event: "stream_chunk";
  attributes: Record<string, unknown>;
  payload: string;
} | undefined {
  const match = line.match(/^\[verlato:model\]\s+stream-chunk\s+provider=(\S+)\s+task=(\S+)\s+kind=(\S+)\s+chars=(\d+)(?:\s+redacted=(\S+))?\s+text=(.*)$/);
  if (!match) {
    return undefined;
  }
  const [, provider, task, kind, chars, redacted, text] = match;
  return {
    message: line,
    event: "stream_chunk",
    attributes: {
      provider,
      task,
      kind,
      chars: Number(chars),
      chunks: 1,
      redacted: redacted === "true",
    },
    payload: text,
  };
}

function mergeStreamActivity(entries: CommandRequestSnapshot["activity"]): NonNullable<CommandRequestSnapshot["activity"]> {
  const merged: NonNullable<CommandRequestSnapshot["activity"]> = [];
  for (const entry of entries ?? []) {
    if (entry.event !== "stream_chunk") {
      merged.push(entry);
      continue;
    }
    const kind = entry.attributes?.kind;
    const task = entry.attributes?.task;
    const prior = [...merged].reverse().find(
      (candidate) =>
        candidate.event === "stream_chunk" &&
        candidate.attributes?.kind === kind &&
        candidate.attributes?.task === task,
    );
    if (!prior) {
      merged.push(entry);
      continue;
    }
    const priorChars = typeof prior.attributes?.chars === "number" ? prior.attributes.chars : 0;
    const nextChars = typeof entry.attributes?.chars === "number" ? entry.attributes.chars : 0;
    const priorChunks = typeof prior.attributes?.chunks === "number" ? prior.attributes.chunks : 1;
    const nextChunks = typeof entry.attributes?.chunks === "number" ? entry.attributes.chunks : 1;
    prior.attributes = {
      ...(prior.attributes ?? {}),
      chars: priorChars + nextChars,
      chunks: priorChunks + nextChunks,
      redacted: Boolean(prior.attributes?.redacted) || Boolean(entry.attributes?.redacted),
    };
    prior.payload = trimStreamPayload(`${prior.payload ?? ""}${entry.payload ?? ""}`);
    prior.message = `[verlato:model] stream ${String(kind)} chunks=${priorChunks + nextChunks} chars=${priorChars + nextChars}`;
    prior.receivedAt = entry.receivedAt;
  }
  return merged;
}

function trimStreamPayload(value: string): string {
  return value.length > 6000 ? value.slice(value.length - 6000) : value;
}

function capitalize(value: string): string {
  return value ? `${value[0].toUpperCase()}${value.slice(1)}` : value;
}

function streamKindLabel(kind: string): string {
  return kind === "content" ? "response" : kind;
}

function formatActivityTime(value: string): string {
  if (!value) {
    return "--:--:--";
  }
  const parsed = new Date(value);
  if (Number.isNaN(parsed.getTime())) {
    return "--:--:--";
  }
  return parsed.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
}

function countVisibleItems(document: DraftDocument | undefined): number {
  return document?.sections.reduce((sum, section) => sum + section.items.filter((item) => !item.hidden).length, 0) ?? 0;
}

function countDraftCommits(document: DraftDocument | undefined): number {
  const shas = new Set<string>();
  document?.sections.forEach((section) => {
    section.items.forEach((item) => {
      (item.commit_shas ?? []).forEach((sha) => shas.add(sha));
    });
  });
  return shas.size;
}

function commitLookup(overview: RepositoryOverview | undefined): Map<string, RepositoryCommit> {
  const lookup = new Map<string, RepositoryCommit>();
  (overview?.commits ?? []).forEach((commit) => lookup.set(commit.sha, commit));
  return lookup;
}

function commitForSha(commitsBySha: Map<string, RepositoryCommit>, sha: string): RepositoryCommit | undefined {
  return commitsBySha.get(sha)
    ?? Array.from(commitsBySha.entries()).find(([candidate]) => candidate.startsWith(sha) || sha.startsWith(candidate))?.[1];
}

function pullRequestsByNumber(overview: RepositoryOverview): Map<number, RepositoryPullRequest> {
  return new Map((overview.pullRequests ?? []).map((pr) => [pr.number, pr]));
}

function shouldShowPullRequest(pr: RepositoryPullRequest | undefined): boolean {
  return !pr || pr.state !== "CLOSED" || Boolean(pr.mergedAt);
}

function visibleCommitsForPullRequestState(commits: RepositoryCommit[], prsByNumber: Map<number, RepositoryPullRequest>): RepositoryCommit[] {
  return commits.filter((commit) => commit.prNumber === null || shouldShowPullRequest(prsByNumber.get(commit.prNumber)));
}

function groupCommitsByPr(
  commits: RepositoryCommit[],
  prsByNumber = new Map<number, RepositoryPullRequest>(),
): { prNumber: number; commits: RepositoryCommit[]; pullRequest?: RepositoryPullRequest }[] {
  const groups = new Map<number, { prNumber: number; commits: RepositoryCommit[]; pullRequest?: RepositoryPullRequest }>();
  commits.forEach((commit) => {
    if (commit.prNumber === null) {
      return;
    }
    const group = groups.get(commit.prNumber) ?? { prNumber: commit.prNumber, commits: [], pullRequest: prsByNumber.get(commit.prNumber) };
    group.commits.push(commit);
    groups.set(commit.prNumber, group);
  });
  return Array.from(groups.values());
}

function commitAndEarlierRefs(
  ref: string,
  commits: { sha: string }[],
): string[] {
  const index = commits.findIndex((commit) => commit.sha === ref || commit.sha.startsWith(ref));
  if (index < 0) {
    return [];
  }
  return commits.slice(index).map((commit) => commit.sha);
}

function escapeHtml(value: string): string {
  return value
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}
