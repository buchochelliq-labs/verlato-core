const assert = require("node:assert/strict");
const test = require("node:test");

const fs = require("node:fs");
const path = require("node:path");

const {
  buildReleaseActivityHtml,
  buildReleaseControlHtml,
  buildReleaseReleasesHtml,
  explainProblem,
  semanticFlags,
  suggestNextVersion,
} = require("../dist/webview/releaseControlMarkup");
const manifest = require("../package.json");

const modelSettings = {
  provider: "mock",
  model: "mock-model",
  suggestionModel: "",
  endpoint: "http://127.0.0.1:11434/api/chat",
  ollamaTimeoutSeconds: 120,
  maxModelItems: 25,
  suggestionCount: 1,
  suggestionParallelism: 2,
  suggestionBatchSize: 2,
  suggestionStrategy: "auto",
  commitIntentInference: false,
  suggestionAutoWarmCache: false,
  suggestionPromptProfile: "conservative",
  suggestionAdaptiveRecommendations: false,
  suggestionTone: "release-note",
  styleGuidance: "",
  projectVocabulary: [],
  bannedPhrases: [],
  specificityFloor: 0,
  feedbackIncludeText: false,
  includePromptPayloads: false,
  includeReasoningPayloads: false,
  redactPayloads: true,
  debugModelLogPath: "",
  ollamaStreamResponses: true,
};

const range = { base: "v1.0.0", head: "HEAD", version: "Unreleased" };

test("renders sticky scan progress inside the release control view", () => {
  const html = buildReleaseControlHtml({
    modelSettings,
    range,
    busy: true,
    requests: [
      {
        id: 7,
        command: "verlato",
        args: ["draft", "json", "--base", "v1.0.0"],
        label: "draft json",
        status: "running",
        startedAt: "2026-05-03T12:00:00.000Z",
        stdout: "",
        stderr: "",
      },
    ],
  });

  assert.match(html, /class="progress-strip scan"/);
  assert.match(html, /<vscode-progress-bar long-running-threshold="1000"><\/vscode-progress-bar>/);
  assert.match(html, /Drafting release notes/);
  assert.match(html, /Reading commits from v1\.0\.0 to HEAD/);
  assert.match(html, /\.progress-strip \{\s+position: sticky;/);
  assert.doesNotMatch(html, /class="process-rail"/);
  assert.match(html, /class="progress-stop"/);
  assert.match(html, /data-action="cancelRequest" data-request="7"/);
  assert.match(html, /Stop/);
});

test("renders model suggestion progress without generic scan copy", () => {
  const html = buildReleaseControlHtml({
    modelSettings: { ...modelSettings, provider: "ollama", model: "gemma4:latest" },
    range,
    busy: true,
    requests: [
      {
        id: 11,
        command: "verlato",
        args: ["draft", "suggest", "--preview", "--all-visible"],
        label: "draft suggest",
        status: "running",
        startedAt: "2026-05-03T12:00:00.000Z",
        stdout: "",
        stderr: "",
      },
    ],
  });

  assert.match(html, /data-model-busy="true"/);
  assert.match(html, /class="progress-strip suggest model-work"/);
  assert.match(html, /Asking the model for better wording/);
  assert.match(html, /Suggesting wording for every change with gemma4:latest/);
  assert.doesNotMatch(html, /Drafting release notes/);
  assert.match(html, /body\[data-model-busy="true"\] \.model-action/);
  assert.match(html, /MODEL_ACTIONS = \['suggestAll', 'suggest'/);
});

test("renders running substatus and determinate progress when progress telemetry is available", () => {
  const html = buildReleaseControlHtml({
    modelSettings,
    range,
    busy: true,
    requests: [
      {
        id: 12,
        command: "verlato",
        args: ["draft", "suggest", "--preview", "--all-visible"],
        label: "draft suggest",
        status: "running",
        startedAt: "2026-05-03T12:00:00.000Z",
        stdout: "",
        stderr: "",
        activity: [
          {
            id: 1,
            stream: "stderr",
            category: "progress",
            message: "Prompting model for ci_1",
            event: "progress",
            attributes: {
              label: "Prompting model for ci_1",
              current: 2,
              total: 6,
              unit: "item",
              batch: 1,
              batch_total: 3,
              elapsed_ms: 1250,
              model_ms: 1100,
              queue_ms: 300,
              prompt_eval_ms: 450,
              eval_ms: 500,
            },
            receivedAt: "2026-05-03T12:00:01.000Z",
          },
        ],
      },
    ],
  });

  assert.match(html, /Prompting model for ci_1/);
  assert.match(html, /item 2\/6 \| batch 1\/3 \| elapsed 1\.3s \| model 1\.1s \| queue 300ms \| prompt 450ms \| gen 500ms/);
  assert.match(html, /<vscode-progress-bar value="2" max="6"><\/vscode-progress-bar>/);
  assert.doesNotMatch(html, /long-running-threshold="1000"/);
});

test("keeps unknown running commands indeterminate", () => {
  const html = buildReleaseControlHtml({
    modelSettings,
    range,
    busy: true,
    requests: [
      {
        id: 13,
        command: "verlato",
        args: ["unknown"],
        label: "unknown",
        status: "running",
        startedAt: "2026-05-03T12:00:00.000Z",
        stdout: "",
        stderr: "",
      },
    ],
  });

  assert.match(html, /<strong>Working<\/strong>/);
  assert.match(html, /<vscode-progress-bar long-running-threshold="1000"><\/vscode-progress-bar>/);
  assert.doesNotMatch(html, /value="\d+"/);
});

test("does not show running controls when busy has no active request", () => {
  const html = buildReleaseControlHtml({
    modelSettings,
    range,
    busy: true,
    requests: [
      {
        id: 15,
        command: "verlato",
        args: ["draft", "json"],
        label: "draft json",
        status: "completed",
        startedAt: "2026-05-03T12:00:00.000Z",
        endedAt: "2026-05-03T12:00:01.000Z",
        stdout: "{}",
        stderr: "",
      },
    ],
  });

  assert.doesNotMatch(html, /<strong>Working<\/strong>/);
  assert.doesNotMatch(html, /class="progress-strip/);
  assert.doesNotMatch(html, /class="stop" data-action="cancel"/);
  assert.doesNotMatch(html, /class="progress-stop"/);
});

test("uses model streaming as compact substatus without exposing payloads", () => {
  const html = buildReleaseControlHtml({
    modelSettings,
    range,
    busy: true,
    requests: [
      {
        id: 14,
        command: "verlato",
        args: ["draft", "suggest", "--preview", "--id", "ci_1"],
        label: "draft suggest",
        status: "running",
        startedAt: "2026-05-03T12:00:00.000Z",
        stdout: "",
        stderr: "",
        activity: [
          {
            id: 1,
            stream: "stderr",
            category: "progress",
            message: "Prompting model for ci_1",
            event: "progress",
            attributes: {
              label: "Prompting model for ci_1",
              current: 1,
              total: 2,
              unit: "item",
            },
            receivedAt: "2026-05-03T12:00:01.000Z",
          },
          {
            id: 2,
            stream: "stderr",
            category: "model",
            message: "[verlato:model] stream content chunks=2 chars=18",
            event: "stream_chunk",
            attributes: { kind: "content", chunks: 2, chars: 18 },
            payload: "Do not show this payload",
            receivedAt: "2026-05-03T12:00:02.000Z",
          },
        ],
      },
    ],
  });

  assert.match(html, /Response streaming\.\.\. 2 chunks/);
  assert.match(html, /item 1\/2/);
  assert.doesNotMatch(html, /Do not show this payload/);
});

test("renders prompt payload telemetry toggle in the model panel", () => {
  const disabledHtml = buildReleaseControlHtml({
    modelSettings,
    range,
    busy: false,
  });
  const enabledHtml = buildReleaseControlHtml({
    modelSettings: { ...modelSettings, includePromptPayloads: true },
    range,
    busy: false,
  });

  assert.match(disabledHtml, /data-action="togglePromptPayloads"/);
  assert.match(disabledHtml, /data-action="toggleReasoningPayloads"/);
  assert.match(disabledHtml, /data-action="togglePayloadRedaction"/);
  assert.match(disabledHtml, /<details class="panel model-panel">/);
  assert.match(disabledHtml, /Wording and model/);
  assert.match(disabledHtml, /Show prompts in the Activity Log/);
  assert.match(disabledHtml, /Show the model's reasoning/);
  assert.match(disabledHtml, /Hide likely secrets in logged prompts/);
  assert.match(disabledHtml, /data-action="togglePromptPayloads" aria-pressed="false">Off<\/button>/);
  assert.match(enabledHtml, /data-action="togglePromptPayloads" aria-pressed="true">On<\/button>/);
  assert.match(disabledHtml, /data-action="togglePayloadRedaction" aria-pressed="true">On<\/button>/);
});

test("renders MCP server status and start control", () => {
  const notRunningHtml = buildReleaseControlHtml({
    modelSettings,
    range,
    busy: false,
    mcpServerStatus: {
      state: "not-running",
      label: "Not running",
      detail: "No Verlato MCP server has been started.",
      command: "verlato serve",
      configPath: ".vscode/mcp.json",
    },
  });
  const runningHtml = buildReleaseControlHtml({
    modelSettings,
    range,
    busy: false,
    mcpServerStatus: {
      state: "running",
      label: "Running",
      detail: "Started from the Verlato UI.",
      command: "verlato serve",
      configPath: ".vscode/mcp.json",
      startedAt: "2026-05-03T12:00:00.000Z",
    },
  });

  assert.match(notRunningHtml, /class="setting-row mcp-status not-running"/);
  assert.match(notRunningHtml, /MCP server/);
  assert.match(notRunningHtml, /Not running/);
  assert.match(notRunningHtml, /data-action="startMcpServer"/);
  assert.match(notRunningHtml, /data-action="startMcpServer">Start<\/button>/);
  assert.match(runningHtml, /class="setting-row mcp-status running"/);
  assert.match(runningHtml, /Running/);
  assert.match(runningHtml, /data-action="startMcpServer">Show terminal<\/button>/);
});

test("shows the current model with a change control and full settings on hover", () => {
  const html = buildReleaseControlHtml({
    modelSettings: { ...modelSettings, provider: "ollama", model: "gemma4:latest", suggestionCount: 3 },
    range,
    busy: false,
  });

  assert.match(html, /<summary>Wording and model<span>gemma4:latest, release note tone<\/span><\/summary>/);
  assert.match(html, /<div><span>Model<\/span><small>gemma4:latest, running on this machine<\/small><\/div>\s+<button data-action="changeModel">Change<\/button>/);
  assert.match(html, /Provider: ollama/);
  assert.match(html, /Suggestions: 3/);
  assert.match(html, /Parallelism: 2/);
  assert.match(html, /Streaming: on/);
  assert.match(html, /class="selected" aria-pressed="true" data-action="setTone" data-tone="release-note">Release note</);
  assert.match(html, /data-command="verlato\.openSettings" data-query="verlato\.modelPrivacy"/);
});

test("offers repository refs in the range pickers and a dismissible status notice", () => {
  const html = buildReleaseControlHtml({
    modelSettings,
    range,
    busy: false,
    overview: {
      branches: [{ name: "main", detail: "abc1234" }],
      tags: [{ name: "v1.0.0", detail: "2026-05-01" }],
      commits: [
        {
          sha: "f954ba2",
          subject: "Add release control UX",
          author: "n1ckyb, 2026-05-03",
          prNumber: 12,
          release: null,
        },
      ],
      releases: [],
      unpublishedCount: 3,
    },
    statusMessage: "Up to date: 1 tag, 1 branch, 1 recent commit.",
  });
  const base = html.match(/<select id="base"[\s\S]*?<\/select>/)?.[0] ?? "";
  const head = html.match(/<select id="head"[\s\S]*?<\/select>/)?.[0] ?? "";

  assert.match(html, /<div class="notice" role="status">/);
  assert.match(html, /Up to date: 1 tag, 1 branch, 1 recent commit\./);
  assert.match(html, /data-action="dismissNotice"/);
  assert.match(html, /<label for="base">Since<\/label>/);
  assert.match(html, /<label for="head">Up to<\/label>/);
  assert.match(base, /<optgroup label="Tags"><option value="v1\.0\.0" data-related-refs="v1\.0\.0" selected>v1\.0\.0<\/option><\/optgroup>/);
  assert.match(base, /<optgroup label="Pull requests"><option value="f954ba2"[^>]*>PR #12 \(Add release control UX\)<\/option>/);
  assert.match(base, /<optgroup label="Branches"><option value="main"/);
  assert.match(head, /<optgroup label="Current commit"><option value="HEAD" data-related-refs="HEAD" selected>HEAD<\/option>/);
  assert.match(head, /<option value="f954ba2"[^>]*>f954ba2 Add release control UX<\/option>/);
  assert.doesNotMatch(html, /id="sources-panel"/);
  assert.doesNotMatch(html, /type="checkbox"/);
});

test("orders the draft screen as range, review list, wording panel, then write bar", () => {
  const html = buildReleaseControlHtml({
    modelSettings,
    range,
    busy: false,
    document: {
      version: "Unreleased",
      base_ref: "v1.0.0",
      head_ref: "HEAD",
      item_count: 1,
      rendered: { "github-release": "", changelog: "" },
      sections: [{ title: "Added", items: [draftItem({ id: "ci_1", title: "Add CSV export" })] }],
    },
    overview: {
      branches: [],
      tags: [],
      commits: [],
      releases: [],
      unpublishedCount: 0,
    },
  });
  const rangeIndex = html.indexOf('id="range-panel"');
  const changesIndex = html.indexOf('id="changes-panel"');
  const modelIndex = html.indexOf('class="panel model-panel"');
  const writeIndex = html.indexOf('<footer class="write-bar">');

  assert.match(html, /<body[^>]* data-screen="draft"[^>]*>/);
  assert.match(html, /<body[^>]* data-has-footer="true"[^>]*>/);
  assert.doesNotMatch(html, /class="workspace"/);
  assert.doesNotMatch(html, /class="process-rail"/);
  assert.doesNotMatch(html, /id="sources-panel"/);
  assert.doesNotMatch(html, /id="releases-panel"/);
  assert.ok(rangeIndex > -1);
  assert.ok(changesIndex > rangeIndex);
  assert.ok(modelIndex > changesIndex);
  assert.ok(writeIndex > modelIndex);
});

test("welcomes a first-time user when nothing is drafted yet", () => {
  const html = buildReleaseControlHtml({
    modelSettings,
    range,
    busy: false,
    overview: { branches: [], tags: [{ name: "v1.0.0" }], commits: [], releases: [], unpublishedCount: 0 },
  });

  assert.match(html, /<body[^>]* data-screen="welcome"[^>]*>/);
  assert.doesNotMatch(html, /<body[^>]* data-has-footer/);
  assert.match(html, /<h1>Release notes from what your code actually changed<\/h1>/);
  assert.match(html, /<button class="primary wide" data-action="scan">Draft release notes<\/button>/);
  assert.match(html, /<ol class="steps">/);
  assert.match(html, /No model, account or network needed/);
  assert.match(html, /data-command="verlato\.openWalkthrough"/);
  assert.match(html, /data-action="changeModel">Choose an AI model</);
  assert.doesNotMatch(html, /<footer class="write-bar">/);
  assert.doesNotMatch(html, /id="changes-panel"/);
});

test("shows a loading state before the repository has been read", () => {
  const html = buildReleaseControlHtml({ modelSettings, range, busy: true });

  assert.match(html, /<body[^>]* data-screen="loading"[^>]*>/);
  assert.match(html, /Reading tags, branches and commits/);
  assert.doesNotMatch(html, /class="panel model-panel"/);
});

test("explains that the range starts ten commits back when there are no tags", () => {
  const html = buildReleaseControlHtml({
    modelSettings,
    range: { base: "HEAD~10", head: "HEAD", version: "Unreleased" },
    busy: false,
    overview: { branches: [], tags: [], commits: [], releases: [], unpublishedCount: 0 },
  });

  assert.match(html, /class="field-hint">[^<]*no tags[^<]*10 commits back/i);
  assert.match(html, /<option value="HEAD~10" data-related-refs="HEAD~10" selected>HEAD~10<\/option>/);
});

test("offers the start of history as the base of a first release", () => {
  const commits = [
    { sha: "bbb2222", subject: "Add row counts", author: "demo", prNumber: null, release: null },
    { sha: "aaa1111", subject: "Initial model store", author: "demo", prNumber: null, release: null },
  ];
  const html = buildReleaseControlHtml({
    modelSettings,
    range: { base: "(root)", head: "HEAD", version: "Unreleased" },
    busy: false,
    overview: { branches: [], tags: [], commits, releases: [], unpublishedCount: 0 },
  });

  assert.match(html, /<option value="\(root\)" data-related-refs="\(root\)" selected>Start of history<\/option>/);
  assert.match(html, /class="field-hint">[^<]*no tags[^<]*whole history, first commit included/i);

  // With a tag, the start of history is not offered.
  const tagged = buildReleaseControlHtml({
    modelSettings,
    range: { base: "v1.0.0", head: "HEAD", version: "Unreleased" },
    busy: false,
    overview: { branches: [], tags: [{ name: "v1.0.0", detail: "2026-05-01" }], commits, releases: [], unpublishedCount: 0 },
  });
  assert.doesNotMatch(tagged, /Start of history/);
});

test("renders draft range refs as selections and excludes released commits", () => {
  const html = buildReleaseControlHtml({
    modelSettings,
    range: { base: "v1.0.0", head: "HEAD", version: "Unreleased" },
    busy: false,
    overview: {
      branches: [{ name: "main", detail: "abc1234" }, { name: "maintenance", detail: "ccc3333" }],
      tags: [{ name: "v1.0.0", detail: "2026-05-01" }],
      commits: [
        { sha: "cls1111", subject: "Closed without merge", author: "drew", prNumber: 13, release: null },
        { sha: "abc1234", subject: "Unreleased work", author: "alice", prNumber: 12, release: null },
        { sha: "bbb2222", subject: "Earlier unreleased work", author: "alice", prNumber: 12, release: null },
        { sha: "opn1111", subject: "Open PR work", author: "oscar", prNumber: 14, release: null },
        { sha: "ccc3333", subject: "Independent older work", author: "casey", prNumber: null, release: null },
        { sha: "def5678", subject: "Already shipped", author: "bob", prNumber: 10, release: "v0.9.0" },
      ],
      pullRequests: [
        { number: 12, title: "Merged feature", state: "MERGED", mergedAt: "2026-05-03T10:00:00Z" },
        { number: 13, title: "Closed experiment", state: "CLOSED", mergedAt: null },
        { number: 14, title: "Open feature", state: "OPEN", mergedAt: null },
      ],
      releases: [],
      unpublishedCount: 1,
    },
  });
  const base = html.match(/<select id="base"[\s\S]*?<\/select>/)?.[0] ?? "";
  const head = html.match(/<select id="head"[\s\S]*?<\/select>/)?.[0] ?? "";

  assert.doesNotMatch(base, / multiple/);
  assert.doesNotMatch(html, /<vscode-tree/);
  assert.doesNotMatch(html, /<vscode-multi-select id="base"/);
  assert.doesNotMatch(html, /<input id="base"/);
  assert.doesNotMatch(html, /<input id="head"/);
  assert.doesNotMatch(html, /type="checkbox"/);
  assert.match(base, /<optgroup label="Tags"><option value="v1\.0\.0" data-related-refs="v1\.0\.0" selected>v1\.0\.0<\/option><\/optgroup>/);
  assert.match(base, /<optgroup label="Pull requests"><option value="abc1234" data-related-refs="abc1234,bbb2222" data-release-root="true">PR #12 \(2 commits\)<\/option>/);
  assert.match(base, /<option value="opn1111" data-related-refs="opn1111" data-release-root="true">PR #14 \(Open PR work\)<\/option>/);
  assert.match(base, /<optgroup label="Branches"><option value="main" data-related-refs="main,abc1234,bbb2222,opn1111,ccc3333">main<\/option><option value="maintenance" data-related-refs="maintenance,ccc3333">maintenance<\/option><\/optgroup>/);
  assert.match(base, /<optgroup label="Commits"><option value="bbb2222" data-related-refs="bbb2222,opn1111,ccc3333">bbb2222 Earlier unreleased work<\/option>/);
  assert.match(base, /<option value="ccc3333" data-related-refs="ccc3333" data-release-root="true">ccc3333 Independent older work<\/option>/);
  assert.equal((base.match(/value="ccc3333"/g) ?? []).length, 1);
  assert.doesNotMatch(html, /PR #13/);
  assert.doesNotMatch(html, /Closed without merge/);
  assert.doesNotMatch(html, /Already shipped/);
  assert.match(head, /<optgroup label="Current commit"><option value="HEAD" data-related-refs="HEAD" selected>HEAD<\/option><\/optgroup>/);
  assert.match(head, /<option value="abc1234" data-related-refs="abc1234,bbb2222,opn1111,ccc3333">abc1234 Unreleased work<\/option>/);
  assert.doesNotMatch(head, /label="Tags"/);
  assert.match(html, /vscode\.postMessage\(\{ type: 'setRange', base: base\.value, head: head\.value, version: version\.value \}\)/);
});

test("keeps a typed or unknown base ref selectable in the Since picker", () => {
  const html = buildReleaseControlHtml({
    modelSettings,
    range: { base: "release/2026.05", head: "HEAD", version: "Unreleased" },
    busy: false,
    overview: {
      branches: [],
      tags: [{ name: "v1.0.0", detail: "2026-05-01" }],
      commits: [],
      releases: [],
      unpublishedCount: 0,
    },
  });
  const base = html.match(/<select id="base"[\s\S]*?<\/select>/)?.[0] ?? "";

  assert.match(base, /<optgroup label="Selected"><option value="release\/2026\.05" data-related-refs="release\/2026\.05" selected>release\/2026\.05<\/option><\/optgroup>/);
  assert.match(base, /<option value="v1\.0\.0" data-related-refs="v1\.0\.0">v1\.0\.0<\/option>/);
  assert.doesNotMatch(html, /baseSelectionTouched/);
  assert.doesNotMatch(html, /ensureSelection\(base/);
});

test("loads VSCode Elements bundle when a webview asset URI is provided", () => {
  const html = buildReleaseControlHtml({ modelSettings, range, busy: false }, {
    webviewElementsScriptUri: "vscode-resource:/extension/media/vendor/vscode-elements.bundled.js",
  });

  assert.match(html, /<script type="module" nonce="\d+" src="vscode-resource:\/extension\/media\/vendor\/vscode-elements\.bundled\.js"><\/script>/);
});

test("renders releases as a dedicated sub-panel with notes, commits, and suggestions", () => {
  const html = buildReleaseReleasesHtml({
    modelSettings,
    range,
    busy: false,
    document: {
      version: "Unreleased",
      generated_on: "2026-05-03",
      base_ref: "v1.0.0",
      head_ref: "HEAD",
      targets: [],
      rendered: { "github-release": "## Unreleased\n\n- Improve API review" },
      item_count: 1,
      sections: [{
        kind: "changed",
        title: "Changed",
        items: [draftItem({
          id: "ci_1",
          title: "Improve API",
          commit_shas: ["abc123456789", "def567890123"],
          derived_conventional_commits: [
            {
              sha: "abc123456789",
              previous_sha: "000000000000",
              message: "feat(api): improve review flow",
              type: "feat",
              scope: "api",
              description: "improve review flow",
              confidence: 0.88,
              model: "mock-local",
            },
          ],
          grouping_reason: "Grouped by PR #12.",
        })],
      }],
    },
    overview: {
      branches: [],
      tags: [],
      commits: [
        {
          sha: "abc1234",
          subject: "Improve API review",
          author: "alice, 2026-05-03",
          prNumber: 12,
          release: null,
        },
        {
          sha: "def5678",
          subject: "Ship previous release",
          author: "bob, 2026-05-02",
          prNumber: 10,
          release: "v1.0.0",
        },
      ],
      releases: [
        {
          version: "v1.0.0",
          itemCount: 2,
          items: [
            {
              id: "published_1",
              title: "Previous release note",
              summary: "Shipped the previous release",
              status: "accepted",
              source: "model-suggestion",
            },
          ],
        },
      ],
      unpublishedCount: 1,
    },
    suggestions: {
      base_ref: "v1.0.0",
      head_ref: "HEAD",
      provider: "mock",
      count: 1,
      items: [
        {
          item_id: "ci_1",
          title: "Improve API",
          current_summary: "A concise release note",
          provider: "mock-local",
          suggestions: ["Improve API review for release notes"],
        },
      ],
    },
  });

  assert.match(html, /<section class="releases-panel" id="releases-panel">/);
  assert.doesNotMatch(buildReleaseControlHtml({ modelSettings, range, busy: false }), /id="releases-panel"/);
  assert.match(html, /<details class="release-card" open data-release-state="unreleased">/);
  assert.match(html, /<strong>Unreleased<\/strong>\s+<span class="badge">Draft<\/span>\s+<small>1 note from 2 commits<\/small>/);
  assert.match(html, /data-action="copyText" data-copy-label="release notes"/);
  assert.match(html, /<pre class="release-note" tabindex="0" data-scroll-key="release-note-unreleased">## Unreleased/);
  assert.match(html, /<summary>Changes<span>1<\/span><\/summary>/);
  assert.match(html, /A concise release note/);
  assert.match(html, /<summary>Commits <span>2<\/span><\/summary>/);
  assert.match(html, /Grouped by PR #12\./);
  assert.match(html, /data-action="openCommit" data-sha="abc1234"/);
  assert.match(html, /<code>abc1234<\/code>/);
  assert.match(html, /<code>def5678<\/code>/);
  assert.match(html, /class="commit-message" title="Improve API review"/);
  assert.match(html, /feat\(api\): improve review flow/);
  assert.match(html, /Derived from diff against previous 000000000000; confidence 0\.88; mock-local/);
  assert.match(html, /data-action="useBase" data-ref="abc1234"/);
  assert.match(html, /data-action="useHead" data-ref="abc1234"/);
  // Suggestions are reviewed on each change in the Release Notes view, not here.
  assert.doesNotMatch(html, /Improve API review for release notes/);
  assert.doesNotMatch(html, /data-action="applySuggestion"/);
  assert.match(html, /<summary>Commits not in a release yet<span>1<\/span><\/summary>/);
  assert.match(html, /<details class="release-card" data-release-state="released">/);
  assert.match(html, /<strong>v1\.0\.0<\/strong>\s+<small>2 notes, 1 commit<\/small>/);
  assert.match(html, /Previous release note/);
  assert.match(html, /Shipped the previous release/);
  assert.match(html, /accepted \| model-suggestion/);
  assert.match(html, /<summary>Commits in this release<span>1<\/span><\/summary>/);
  assert.match(html, /data-action="useBase" data-ref="def5678"/);
  assert.doesNotMatch(html, /Associated Releases/);
});

test("invites drafting from the Releases view when there is no draft", () => {
  const html = buildReleaseReleasesHtml({});

  assert.match(html, /No draft yet/);
  assert.match(html, /<button class="primary" data-action="openControl">Open Release Notes<\/button>/);
  assert.match(html, /vscode\.postMessage\(\{ type: 'openControl' \}\)/);
});

test("renders a first-class conventional commit generator for changeset commits", () => {
  const html = buildReleaseControlHtml({
    modelSettings,
    range,
    busy: false,
    document: {
      version: "Unreleased",
      generated_on: "2026-05-03",
      base_ref: "v1.0.0",
      head_ref: "HEAD",
      targets: [],
      rendered: {},
      item_count: 1,
      sections: [{
        kind: "changed",
        title: "Changed",
        items: [draftItem({
          id: "ci_1",
          title: "Refactor settings",
          commit_shas: ["abc123456789"],
        })],
      }],
    },
    overview: {
      branches: [],
      tags: [],
      commits: [{ sha: "abc1234", subject: "Refactor Verlato extension settings", author: "n1ckyb", prNumber: null, release: null }],
      releases: [],
      unpublishedCount: 1,
    },
    conventionalCommits: {
      abc123456789: {
        sha: "abc123456789",
        header: "refactor(vscode): revise suggestion strategy settings",
        message: "refactor(vscode): revise suggestion strategy settings\n\n- Updated suggestion batch-size defaults.",
        body: ["Updated suggestion batch-size defaults."],
        type: "refactor",
        scope: "vscode",
        description: "revise suggestion strategy settings",
        confidence: 0.88,
      },
    },
  });

  assert.match(html, /<button class="commit-ref" data-action="openCommit" data-sha="abc1234" title="Open this commit">/);
  assert.match(html, /<details class="menu">\s+<summary title="More actions for this commit"/);
  assert.match(html, /class="commit-generate model-action" data-action="inferConventionalCommit" data-sha="abc1234"[^>]*>Suggest a commit message<\/button>/);
  assert.match(html, /<button data-action="useBase" data-ref="abc1234"/);
  assert.match(html, /<button class="commit-head" data-action="useHead" data-ref="abc1234"/);
  assert.match(html, /data-action="inferAllConventionalCommits"/);
  assert.match(html, /refactor\(vscode\): revise suggestion strategy settings/);
  assert.match(html, /Updated suggestion batch-size defaults/);
  assert.match(html, /data-copy-label="conventional commit"/);
});

test("renders conventional commit inference details and failures", () => {
  const html = buildReleaseControlHtml({
    modelSettings,
    range,
    busy: false,
    document: {
      version: "Unreleased",
      generated_on: "2026-05-03",
      base_ref: "v1.0.0",
      head_ref: "HEAD",
      targets: [],
      rendered: {},
      item_count: 1,
      sections: [{
        kind: "changed",
        title: "Changed",
        items: [draftItem({
          id: "ci_1",
          title: "Infer privacy settings",
          commit_shas: ["abc123456789", "def987654321"],
        })],
      }],
    },
    conventionalCommits: {
      abc123456789: {
        sha: "abc123456789",
        evidence_mode: "diff-only",
        header: "feat(commit-intent): add privacy settings",
        message: "feat(commit-intent): add privacy settings",
        body: [],
        type: "feat",
        scope: "commit-intent",
        description: "add privacy settings",
        confidence: 0.91,
        privacy: { mode: "metadata-only", provider: "mock", raw_patch_chars_sent: 0 },
        ai_request: { evidence_mode: "diff-only", raw_patch_chars_sent: 0 },
      },
    },
    conventionalCommitErrors: {
      def987654321: "provider failed",
    },
  });

  assert.match(html, /diff-only \| mock \| confidence 0\.91 \| privacy metadata-only \| 0 patch chars sent/);
  assert.match(html, /AI request/);
  assert.match(html, /provider failed/);
});

test("summarises review progress and filters changes by status", () => {
  const html = buildReleaseControlHtml({
    modelSettings,
    range,
    busy: false,
    document: {
      version: "Unreleased",
      generated_on: "2026-05-03",
      base_ref: "v1.0.0",
      head_ref: "HEAD",
      targets: [],
      rendered: {},
      item_count: 2,
      sections: [
        {
          kind: "changed",
          title: "Changed",
          items: [
            draftItem({ id: "visible", title: "Visible item", hidden: false, status: "needs-review", commit_shas: ["aaa111111111", "bbb222222222", "ccc333333333"] }),
            draftItem({ id: "hidden", title: "Hidden item", hidden: true, status: "hidden" }),
          ],
        },
      ],
    },
  });

  const filters = html.match(/<div class="filters"[\s\S]*?<\/div>/)?.[0] ?? "";

  assert.match(html, /<div class="ledger" role="group" aria-label="Review progress">/);
  assert.match(html, /<button class="seg review" data-action="jumpToItem" data-item="visible"/);
  assert.match(html, /<button class="seg hidden" data-action="jumpToItem" data-item="hidden"/);
  assert.match(html, /<p class="ledger-text"><strong>0 of 1<\/strong> ready to publish\. 1 needs your review\. 1 left out\.<\/p>/);
  assert.match(filters, /data-filter="all" aria-pressed="true">All<span class="count">2<\/span>/);
  assert.match(filters, /data-filter="review" aria-pressed="false">Needs review<span class="count">1<\/span>/);
  assert.match(filters, /data-filter="done" aria-pressed="false">Ready<span class="count">0<\/span>/);
  assert.match(filters, /data-filter="hidden" aria-pressed="false">Left out<span class="count">1<\/span>/);
  assert.match(html, /function applyFilter\(filter\)/);
  assert.match(html, /id="filter-empty" hidden/);
  assert.match(html, /<h3>Changed<span class="count">2<\/span><\/h3>/);
  assert.match(html, /data-action="clearWorkingState"/);
  assert.match(html, /Published releases are kept/);
  assert.doesNotMatch(html, /class="meta-card"/);
  assert.doesNotMatch(html, /class="release-math"/);
  assert.match(html, /<article class="item" data-item-id="visible" data-group="review" data-visibility="visible">/);
  assert.match(html, /<article class="item left-out" data-item-id="hidden" data-group="hidden" data-visibility="hidden">/);
  assert.match(html, /<span class="badge status needs-review"[^>]*>Needs review<\/span>/);
  assert.match(html, /<span class="badge status hidden"[^>]*>Left out<\/span>/);
  assert.match(html, /From: Visible item/);
  assert.match(html, /<span>3 commits<\/span>/);
  assert.match(html, /<code>aaa1111<\/code>/);
  assert.match(html, /From: Hidden item/);
  assert.match(html, /class="hidden-notice"/);
  assert.match(html, /data-action="unhide" data-item="hidden"/);
  assert.match(html, /<button class="primary" data-action="accept" data-item="visible"/);
  assert.match(html, /data-action="edit" data-item="visible"/);
  assert.match(html, /data-action="hide" data-item="visible"/);
  assert.doesNotMatch(html, /data-action="accept" data-item="hidden"/);
});

test("shows the write bar only when the draft has changes to write", () => {
  const base = {
    version: "v1.1.0",
    generated_on: "2026-05-03",
    base_ref: "v1.0.0",
    head_ref: "HEAD",
    targets: [],
    rendered: {},
  };
  const withNotes = buildReleaseControlHtml({
    modelSettings,
    range: { base: "v1.0.0", head: "HEAD", version: "v1.1.0" },
    busy: false,
    document: { ...base, item_count: 1, sections: [{ kind: "changed", title: "Changed", items: [draftItem({ id: "a", title: "A", status: "accepted" })] }] },
  });
  const allLeftOut = buildReleaseControlHtml({
    modelSettings,
    range: { base: "v1.0.0", head: "HEAD", version: "v1.1.0" },
    busy: false,
    document: { ...base, item_count: 1, sections: [{ kind: "changed", title: "Changed", items: [draftItem({ id: "a", title: "A", status: "hidden", hidden: true })] }] },
  });
  const empty = buildReleaseControlHtml({
    modelSettings,
    range: { base: "v1.0.0", head: "HEAD", version: "v1.1.0" },
    busy: false,
    document: { ...base, item_count: 0, sections: [] },
  });

  assert.match(withNotes, /<footer class="write-bar">/);
  assert.match(withNotes, /Write <strong>v1\.1\.0<\/strong> \(1 note\)/);
  assert.match(withNotes, /<button class="primary" data-action="applyChangelog"/);
  assert.match(withNotes, /data-action="applyRelease"/);
  assert.match(withNotes, /All 1 change reviewed/);
  assert.doesNotMatch(allLeftOut, /<footer class="write-bar">/);
  assert.doesNotMatch(empty, /<footer class="write-bar">/);
  assert.match(empty, /<details class="range-panel" id="range-panel" open>/);
  assert.match(empty, /No changes between v1\.0\.0 and HEAD/);
});

test("renders scanner errors in the view", () => {
  const html = buildReleaseControlHtml({
    modelSettings,
    range,
    busy: false,
    errorMessage: "Verlato CLI was not found",
  });

  assert.match(html, /notice error/);
  assert.match(html, /Verlato CLI was not found/);
});

test("renders suggestion actions and review variants", () => {
  const state = {
    modelSettings,
    range,
    busy: false,
    document: {
      version: "Unreleased",
      generated_on: "2026-05-03",
      base_ref: "v1.0.0",
      head_ref: "HEAD",
      targets: [],
      rendered: {},
      item_count: 1,
      sections: [{ kind: "changed", title: "Changed", items: [draftItem({ id: "ci_1", title: "Improve API" })] }],
    },
    suggestions: {
      base_ref: "v1.0.0",
      head_ref: "HEAD",
      provider: "mock",
      count: 3,
      items: [
        {
          item_id: "ci_1",
          title: "Improve API",
          current_summary: "A concise release note",
          provider: "mock-local",
          provider_reasoning: "Focused on the API response diff.",
          source_evidence: [
            { kind: "pull-request", label: "PR #12", detail: "Improve API" },
            { kind: "file", label: "src/api.ts", detail: "modified" },
          ],
          suggestion_details: [
            {
              summary: "Make API responses easier to inspect",
              similarity_to_current: 0.12,
              comparison: {
                current: "A concise release note",
                suggested: "Make API responses easier to inspect",
              },
            },
          ],
          rejected_candidates: [
            {
              summary: "A concise release note",
              reason: "too-similar-to-current",
              similarity_to_current: 1,
            },
          ],
          suggestions: ["Make API responses easier to inspect", "Refine API response details"],
        },
      ],
    },
  };
  const controlHtml = buildReleaseControlHtml(state);
  const html = controlHtml;
  const item = html.match(/<article class="item" data-item-id="ci_1"[\s\S]*?<\/article>/)?.[0] ?? "";

  assert.match(controlHtml, /data-action="suggestAll"/);
  assert.match(controlHtml, /data-action="suggest" data-item="ci_1"/);
  assert.match(item, /<div class="suggestion" data-suggestion-for="ci_1">/);
  assert.match(item, /<strong>Suggested wording<\/strong>/);
  assert.match(item, /<span class="use">Use this<\/span>/);
  assert.match(html, /<div class="suggestion-run suggestions">/);
  assert.doesNotMatch(buildReleaseReleasesHtml(state), /data-action="applySuggestion"/);
  assert.doesNotMatch(html, /confidence high/);
  assert.match(html, /Current/);
  assert.match(html, /Suggested/);
  assert.match(html, /Evidence/);
  assert.match(html, /Provider reasoning/);
  assert.match(html, /Focused on the API response diff/);
  assert.match(html, /data-copy-label="provider reasoning"/);
  assert.match(html, /src\/api\.ts/);
  assert.match(html, /Rejected/);
  assert.match(html, /too-similar-to-current/);
  assert.match(html, /Make API responses easier to inspect/);
  assert.match(html, /12% similar to current/);
  assert.match(html, /data-action="applySuggestion" data-item="ci_1" data-index="0"/);
  assert.match(html, /data-action="skipSuggestion" data-item="ci_1"/);
  assert.match(html, /data-action="regenerateSuggestion" data-item="ci_1"/);
  assert.match(html, /data-action="regenerateAll"/);
  assert.match(html, /data-action="feedbackPositive" data-item="ci_1"/);
  assert.match(html, /data-action="feedbackNegative" data-item="ci_1"/);
  assert.match(item, /data-action="applySuggestion" data-item="ci_1" data-index="1"/);
});

test("renders Ollama timing diagnostics and queue warning for suggestions", () => {
  const state = {
    modelSettings: { ...modelSettings, provider: "ollama" },
    range,
    busy: false,
    document: {
      version: "Unreleased",
      generated_on: "2026-05-03",
      base_ref: "v1.0.0",
      head_ref: "HEAD",
      targets: [],
      rendered: {},
      item_count: 1,
      sections: [{ kind: "changed", title: "Changed", items: [draftItem({ id: "ci_1", title: "Improve API" })] }],
    },
    suggestions: {
      base_ref: "v1.0.0",
      head_ref: "HEAD",
      provider: "ollama",
      count: 1,
      performance: { parallelism: 2, batch_size: 2, batched_model_calls: 1, model_calls_saved: 3 },
      adaptive_recommendations: {
        schema_version: "verlato.suggestion_adaptive.v1",
        recommendations: [
          {
            kind: "use-lean-prompt-profile",
            title: "Try the lean suggestion prompt profile",
            detail: "Prompt evaluation dominates suggestion time.",
            confidence: "medium",
          },
        ],
      },
      items: [
        {
          item_id: "ci_1",
          title: "Improve API",
          current_summary: "A concise release note",
          provider: "ollama:gemma4:latest",
          timings: {
            model_ms: 3000,
            queue_ms: 600,
            load_ms: 120,
            prompt_eval_ms: 1400,
            eval_ms: 900,
            prompt_tokens: 30,
            eval_tokens: 15,
            tokens_per_second: 16.7,
          },
          prompt_budget: {
            profile: "suggestion-conservative",
            prompt_chars: 1720,
            files_included: 8,
            files_total: 14,
            files_skipped: 6,
            hunks_included: 2,
            hunks_total: 7,
            hunks_skipped: 5,
          },
          cache: { hit: true, age_seconds: 90 },
          suggestions: ["Make API responses easier to inspect"],
        },
      ],
    },
  };

  const html = buildReleaseControlHtml(state);

  assert.match(html, /Ollama queue time detected with parallelism 2/);
  assert.match(html, /batched 2\/item \| saved 3 calls \| 1 batch call/);
  assert.match(html, /Adaptive advice: Try the lean suggestion prompt profile \(medium\): Prompt evaluation dominates suggestion time/);
  assert.match(html, /cached 2m/);
  assert.match(html, /Ollama bottleneck: prompt eval 1\.4s \| 16\.7 tok\/s \| 30\/15 tok \| Prompt budget: 1\.7k chars \| files 8\/14 \| hunks 2\/7 \| skipped 6 files, 5 hunks/);
});

test("renders Ollama doctor health recommendations", () => {
  const html = buildReleaseControlHtml({
    modelSettings: { ...modelSettings, provider: "ollama", model: "gemma4:latest" },
    range,
    busy: false,
    ollamaDoctor: {
      schema: "ollama_doctor.v1",
      provider: "ollama",
      config: { model: "gemma4:latest" },
      runtime: {
        api_ps: { ok: true, url: "http://127.0.0.1:11434/api/ps" },
        cli_ps: { ok: true, available: true, rows: [{ name: "gemma4:latest", processor: "100% GPU" }] },
        selected_model: {
          loaded: true,
          name: "gemma4:latest",
          model: "gemma4:latest",
          size_vram: 4 * 1024 * 1024 * 1024,
          context_length: 8192,
          processor: "100% GPU",
          expires_at: "2099-01-01T00:00:00Z",
        },
      },
      probes: [
        {
          name: "single",
          ok: true,
          elapsed_ms: 2000,
          prompt_chars: 120,
          timings: {
            model_ms: 2000,
            queue_ms: 700,
            eval_ms: 400,
          },
        },
      ],
      summary: {
        status: "warning",
        bottleneck: "queue",
        warmed_up: true,
        diagnostics: ["Ollama queue time reached 700ms during the probe."],
        recommendations: ["Set OLLAMA_NUM_PARALLEL before starting Ollama if your hardware has memory for parallel requests."],
        recommended_settings: { suggestion_parallelism: 1 },
      },
      adaptive_recommendations: {
        schema_version: "verlato.suggestion_adaptive.v1",
        recommendations: [
          {
            kind: "reduce-queueing",
            title: "Reduce Ollama queueing",
            detail: "Queue time suggests Ollama is serializing.",
            confidence: "medium",
          },
        ],
      },
    },
  });

  assert.match(html, /<details class="panel model-panel" open>/);
  assert.match(html, /<details class="subpanel" open>/);
  assert.match(html, /data-action="diagnoseOllama"/);
  assert.match(html, /data-action="warmupOllama"/);
  assert.match(html, /<strong>Ollama health<\/strong>/);
  assert.match(html, /warning \| queue \| warmed/);
  assert.match(html, /queue 700ms/);
  assert.match(html, /Runtime: gemma4:latest loaded \| ctx 8192 \| vram 4\.0GB \| 100% GPU \| expires in/);
  assert.match(html, /try parallelism 1/);
  assert.match(html, /Adaptive advice: Reduce Ollama queueing \(medium\): Queue time suggests Ollama is serializing/);
  assert.match(html, /OLLAMA_NUM_PARALLEL/);
});

test("keeps request inspection out of the release control view", () => {
  const html = buildReleaseControlHtml({
    modelSettings,
    range,
    busy: true,
    requests: [
      {
        id: 42,
        command: "verlato",
        args: ["draft", "suggest", "--all-visible"],
        label: "draft suggest",
        status: "running",
        startedAt: "2026-05-03T12:00:00.000Z",
        stdout: "",
        stderr: "[verlato:model] starting suggest provider=ollama title=Improve API",
      },
    ],
  });

  assert.doesNotMatch(html, /REQUESTS/);
  assert.doesNotMatch(html, /verlato draft suggest --all-visible/);
});

test("renders live request inspection and per-request stop controls in activity view", () => {
  const html = buildReleaseActivityHtml({
    modelSettings,
    range,
    busy: true,
    requests: [
      {
        id: 42,
        command: "verlato",
        args: ["draft", "suggest", "--all-visible"],
        label: "draft suggest",
        status: "running",
        startedAt: "2026-05-03T12:00:00.000Z",
        stdout: "",
        stderr: "[verlato:model] starting suggest provider=ollama title=Improve API",
      },
    ],
  });

  assert.match(html, /REQUESTS/);
  assert.match(html, /1 running/);
  assert.match(html, /<details class="section tree-section requests" open>/);
  assert.match(html, /<span class="badge request-status running"><span class="spinner" aria-hidden="true"><\/span><span>running<\/span><\/span>/);
  assert.match(html, /verlato draft suggest --all-visible/);
  assert.match(html, /starting suggest provider=ollama/);
  assert.match(html, /data-action="cancelRequest" data-request="42"/);
});

test("opens completed request groups in the dedicated activity view", () => {
  const html = buildReleaseActivityHtml({
    modelSettings,
    range,
    busy: false,
    requests: [
      {
        id: 45,
        command: "verlato",
        args: ["draft", "prompt"],
        label: "draft prompt",
        status: "completed",
        startedAt: "2026-05-03T12:00:00.000Z",
        stdout: "",
        stderr: "",
      },
    ],
  });

  assert.match(html, /<details class="section tree-section requests" open>/);
  assert.match(html, /<span class="badge request-status completed"><span>completed<\/span><\/span>/);
  assert.match(html, /1 recent/);
});

test("renders model activity newest first with raw output preserved", () => {
  const html = buildReleaseActivityHtml({
    modelSettings,
    range,
    busy: true,
    requests: [
      {
        id: 43,
        command: "verlato",
        args: ["draft", "suggest", "--id", "ci_1"],
        label: "draft suggest",
        status: "running",
        startedAt: "2026-05-03T12:00:00.000Z",
        stdout: "",
        stderr: "[verlato:model] provider=ollama task=suggest model=gemma4 endpoint=http://127.0.0.1 prompt_chars=123 evidence_keys=4",
        activity: [
          {
            id: 1,
            stream: "stderr",
            category: "model",
            message: "[verlato:model] provider=ollama task=suggest model=gemma4 endpoint=http://127.0.0.1 prompt_chars=123 evidence_keys=4",
            receivedAt: "2026-05-03T12:00:01.000Z",
          },
          {
            id: 2,
            stream: "stderr",
            category: "model",
            message: "[verlato:model] response provider=ollama task=suggest content_chars=88 empty=False",
            receivedAt: "2026-05-03T12:00:02.000Z",
          },
          {
            id: 3,
            stream: "stderr",
            category: "model",
            message: "prompt-preview",
            event: "prompt_preview",
            attributes: { chars: 34, redacted: true },
            payload: "Summarize the changed API behavior",
            receivedAt: "2026-05-03T12:00:03.000Z",
          },
          {
            id: 4,
            stream: "stderr",
            category: "model",
            message: "[verlato:model] prompt-budget chars=1692 files=12/24 commits=1/1 hunks=0/0 pr_body_chars=0/0 diff_summary_chars=300/300",
            event: "prompt_budget",
            attributes: {
              prompt_chars: 1692,
              files_included: 12,
              files_total: 24,
              commits_included: 1,
              commits_total: 1,
              hunks_included: 0,
              hunks_total: 0,
            },
            receivedAt: "2026-05-03T12:00:04.000Z",
          },
        ],
      },
    ],
  });

  assert.match(html, /<ol class="activity">/);
  assert.match(html, /Latest activity/);
  assert.ok(html.indexOf("prompt budget files=12/24") < html.indexOf("prompt preview"));
  assert.ok(html.indexOf("prompt preview") < html.indexOf("response provider=ollama"));
  assert.match(html, /provider=ollama task=suggest model=gemma4/);
  assert.match(html, /response provider=ollama task=suggest content_chars=88/);
  assert.match(html, /prompt preview/);
  assert.match(html, /prompt budget files=12\/24 commits=1\/1 hunks=0\/0 chars=1692/);
  assert.match(html, /Payload 34 chars redacted/);
  assert.match(html, /data-copy-label="payload 34 chars redacted"/);
  assert.match(html, /Summarize the changed API behavior/);
  assert.match(html, /Raw output/);
  assert.doesNotMatch(html, /\[verlato:model\] provider=ollama task=suggest model=gemma4<\/span>/);
});

test("renders structured suggestion activity events", () => {
  const html = buildReleaseActivityHtml({
    modelSettings,
    range,
    busy: true,
    requests: [
      {
        id: 46,
        command: "verlato",
        args: ["draft", "suggest", "--all-visible"],
        label: "draft suggest",
        status: "running",
        startedAt: "2026-05-03T12:00:00.000Z",
        stdout: "",
        stderr: [
          `[verlato:suggestion] json ${JSON.stringify({
            event: "suggestion_preview_started",
            total: 2,
            preview: { base_ref: "v1.0.0", head_ref: "HEAD", provider: "mock", count: 1, items: [] },
          })}`,
          `[verlato:suggestion] json ${JSON.stringify({
            event: "suggestion_item_result",
            order: 0,
            item_id: "ci_1",
            item: {
              item_id: "ci_1",
              title: "Improve API",
              current_summary: "Old summary",
              provider: "mock-local",
              suggestions: ["Improves API release note wording"],
            },
          })}`,
        ].join("\n"),
      },
    ],
  });

  assert.match(html, /Suggestion preview started for 2 item\(s\)/);
  assert.match(html, /Generated suggestion for ci_1/);
  assert.match(html, /<li class="suggestion">/);
});

test("renders semantic status badge colors and running spinner hooks", () => {
  const controlHtml = buildReleaseControlHtml({
    modelSettings,
    range,
    busy: true,
    document: {
      version: "Unreleased",
      generated_on: "2026-05-03",
      base_ref: "v1.0.0",
      head_ref: "HEAD",
      targets: [],
      rendered: {},
      item_count: 2,
      sections: [
        {
          kind: "changed",
          title: "Changed",
          items: [
            draftItem({ id: "ready", title: "Ready item", status: "ready" }),
            draftItem({ id: "review", title: "Review item", status: "needs-review" }),
          ],
        },
      ],
    },
    requests: [
      {
        id: 50,
        command: "verlato",
        args: ["draft", "preview"],
        label: "draft preview",
        status: "failed",
        startedAt: "2026-05-03T12:00:00.000Z",
        stdout: "",
        stderr: "failed",
      },
    ],
  });
  const activityHtml = buildReleaseActivityHtml({
    requests: [
      {
        id: 50,
        command: "verlato",
        args: ["draft", "preview"],
        label: "draft preview",
        status: "failed",
        startedAt: "2026-05-03T12:00:00.000Z",
        stdout: "",
        stderr: "failed",
      },
    ],
  });

  assert.match(controlHtml, /<span class="badge status ready"[^>]*>Ready<\/span>/);
  assert.match(controlHtml, /<span class="badge status needs-review"[^>]*>Needs review<\/span>/);
  assert.match(controlHtml, /\.badge\.needs-review \{ --v-tone: var\(--v-review\); \}/);
  assert.match(activityHtml, /<span class="badge request-status failed"><span>failed<\/span><\/span>/);
  assert.match(activityHtml, /\.badge\.request-status\.completed \{ --v-tone: var\(--v-done\); \}/);
  assert.match(activityHtml, /\.badge\.request-status\.running \{ --v-tone: var\(--v-info\); \}/);
  assert.match(activityHtml, /\.badge\.request-status\.failed \{ --v-tone: var\(--v-danger\); \}/);
  assert.match(activityHtml, /--v-done:/);
  assert.match(activityHtml, /--v-danger:/);
  assert.match(activityHtml, /@keyframes v-spin/);
});

test("renders coalesced stream chunk activity as live blocks", () => {
  const html = buildReleaseActivityHtml({
    modelSettings,
    range,
    busy: true,
    requests: [
      {
        id: 44,
        command: "verlato",
        args: ["draft", "suggest", "--id", "ci_1"],
        label: "draft suggest",
        status: "running",
        startedAt: "2026-05-03T12:00:00.000Z",
        stdout: "",
        stderr: "",
        activity: [
          {
            id: 1,
            stream: "stderr",
            category: "model",
            message: "[verlato:model] stream reasoning chunks=3 chars=18",
            event: "stream_chunk",
            attributes: { kind: "reasoning", chunks: 3, chars: 18 },
            payload: "Thinking through diff",
            receivedAt: "2026-05-03T12:00:01.000Z",
          },
          {
            id: 2,
            stream: "stderr",
            category: "model",
            message: "[verlato:model] stream content chunks=2 chars=19",
            event: "stream_chunk",
            attributes: { kind: "content", chunks: 2, chars: 19 },
            payload: "Adds model tracing",
            receivedAt: "2026-05-03T12:00:02.000Z",
          },
        ],
      },
    ],
  });

  assert.match(html, /Reasoning streaming\.\.\. 3 chunks/);
  assert.match(html, /Response streaming\.\.\. 2 chunks/);
  assert.match(html, /Reasoning stream 18 chars/);
  assert.match(html, /Response stream 19 chars/);
  assert.match(html, /<details class="payload stream-payload">/);
  assert.doesNotMatch(html, /<details class="payload stream-payload" open>/);
  assert.match(html, /<pre class="stream-scroll" tabindex="0" data-scroll-key="request-44-stream-task-reasoning">/);
  assert.match(html, /let restoringScroll = false;/);
  assert.match(html, /if \(restoringScroll\) return;/);
  assert.match(html, /\.stream-payload pre, \.stream-scroll \{ max-height:/);
  assert.match(html, /Thinking through diff/);
  assert.match(html, /Adds model tracing/);
});

test("contributes focused Verlato views and optional walkthrough", () => {
  const views = manifest.contributes.views.verlato;
  const settings = manifestSettings();

  assert.deepEqual(views.map((view) => view.id), [
    "verlato.welcome",
    "verlato.control",
    "verlato.releases",
    "verlato.sources",
    "verlato.activity",
  ]);
  assert.deepEqual(views.map((view) => view.name), ["Get Started", "Release Notes", "Releases", "Repository", "Activity Log"]);
  assert.equal(views[0].when, "workspaceFolderCount == 0");
  assert.ok(views.slice(1).every((view) => view.when === "workspaceFolderCount > 0"));
  assert.equal(views[1].visibility, undefined);
  assert.ok(views.slice(2).every((view) => view.visibility === "collapsed"));
  assert.equal(views[1].contextualTitle, "Verlato Release Notes");
  assert.equal(views[2].contextualTitle, "Verlato Releases");
  assert.equal(views[3].contextualTitle, "Verlato Repository");
  assert.equal(views[4].contextualTitle, "Verlato Activity Log");
  assert.equal(manifest.contributes.viewsWelcome[0].view, "verlato.welcome");
  assert.match(manifest.contributes.viewsWelcome[0].contents, /\[Open Folder\]\(command:vscode\.openFolder\)/);
  assert.ok(Array.isArray(manifest.contributes.configuration));
  assert.ok(manifest.contributes.configuration.every((section) => /^Verlato/.test(section.title)));
  assert.equal(settings["verlato.notifications.successLevel"].default, "visible");
  assert.deepEqual(settings["verlato.notifications.successLevel"].enum, [
    "visible",
    "quiet",
  ]);
  assert.equal(settings["verlato.suggestionParallelism"].default, 2);
  assert.equal(settings["verlato.suggestionParallelism"].maximum, 8);
  assert.equal(settings["verlato.suggestionBatchSize"].default, 5);
  assert.equal(settings["verlato.suggestionBatchSize"].maximum, 5);
  assert.equal(settings["verlato.suggestionStrategy"].default, "auto");
  assert.ok(settings["verlato.suggestionStrategy"].enum.includes("tool-retrieval"));
  assert.equal(settings["verlato.commitIntentInference"].default, false);
  assert.equal(settings["verlato.suggestionAutoWarmCache"].default, false);
  assert.equal(settings["verlato.suggestionInstantProvisional"], undefined);
  assert.equal(settings["verlato.ollamaSuggestionModel"].default, "");
  assert.equal(settings["verlato.suggestionPromptProfile"].default, "conservative");
  assert.equal(settings["verlato.suggestionAdaptiveRecommendations"].default, false);
  assert.equal(manifest.contributes.walkthroughs[0].title, "Get started with Verlato");
  assert.match(manifest.contributes.walkthroughs[0].description, /Draft, review and publish/);
  assert.deepEqual(
    manifest.contributes.walkthroughs[0].steps.map((step) => step.completionEvents[0]),
    [
      "onView:verlato.control",
      "onCommand:verlato.scanRepository",
      "onCommand:verlato.previewReleaseNotes",
      "onCommand:verlato.applyToChangelog",
      "onCommand:verlato.changeModel",
    ],
  );
  for (const step of manifest.contributes.walkthroughs[0].steps) {
    assert.ok(fs.existsSync(path.join(__dirname, "..", step.media.markdown)), step.media.markdown);
  }
});

test("contributes named commands with a title bar and working menus", () => {
  const commands = new Map(manifest.contributes.commands.map((command) => [command.command, command]));
  const title = manifest.contributes.menus["view/title"];
  const navigation = title.filter((entry) => entry.group.startsWith("navigation")).map((entry) => entry.command);

  assert.ok([...commands.values()].every((command) => command.category === "Verlato" && !command.title.startsWith("Verlato:")));
  assert.equal(commands.get("verlato.scanRepository").title, "Draft Release Notes");
  assert.deepEqual(navigation, ["verlato.scanRepository", "verlato.previewReleaseNotes", "verlato.refreshRepository"]);
  assert.ok(navigation.every((command) => /^\$\(.+\)$/.test(commands.get(command).icon)));
  assert.ok(title.every((entry) => commands.has(entry.command)));
  // Item menus target the Repository tree, never a webview view (where they could not appear).
  assert.ok(manifest.contributes.menus["view/item/context"].every((entry) => /view == verlato\.sources/.test(entry.when)));
  assert.deepEqual(
    manifest.contributes.menus.commandPalette.filter((entry) => entry.when === "false").map((entry) => entry.command).sort(),
    ["verlato.openCommit", "verlato.useAsBase", "verlato.useAsHead"],
  );
});

test("explains problems in plain language with a next step", () => {
  const ollama = explainProblem(
    "ollama request failed: error sending request for url (http://127.0.0.1:11434/api/chat): tcp connect error: Connection refused (os error 111)",
    { ...modelSettings, provider: "ollama" },
  );
  const notGit = explainProblem("fatal: not a git repository (or any of the parent directories): .git", modelSettings);
  const unknown = explainProblem("something odd happened", modelSettings);
  const html = buildReleaseControlHtml({ modelSettings, range, busy: false, errorMessage: "fatal: not a git repository" });

  assert.match(ollama.title, /Ollama/);
  assert.match(ollama.detail, /127\.0\.0\.1:11434/);
  assert.match(ollama.actions, /data-action="changeModel"/);
  assert.match(ollama.actions, /data-action="diagnoseOllama"/);
  assert.match(notGit.title, /not a git repository/);
  assert.match(notGit.actions, /data-command="git\.init"/);
  assert.match(unknown.actions, /data-command="verlato\.openActivity"/);
  assert.match(html, /<div class="notice error" role="alert">/);
  assert.match(html, /<details><summary>Error text<\/summary><pre>fatal: not a git repository<\/pre><\/details>/);
  assert.match(html, /data-command="git\.init"/);
});

test("suggests the next version from the largest SemVer impact", () => {
  const doc = (...semvers) => ({
    sections: [{ title: "Changed", items: semvers.map((semver, index) => draftItem({ id: `i${index}`, title: "t", semver })) }],
  });

  assert.equal(suggestNextVersion("v1.2.3", doc("patch", "minor")).version, "v1.3.0");
  assert.equal(suggestNextVersion("1.2.3", doc("patch")).version, "1.2.4");
  assert.equal(suggestNextVersion("v1.2.3", doc("minor", "major")).version, "v2.0.0");
  assert.equal(suggestNextVersion("main", doc("minor")), undefined);
  assert.equal(suggestNextVersion("v1.2.3", doc()), undefined);
  assert.equal(suggestNextVersion("v1.2.3", { sections: [{ title: "c", items: [draftItem({ id: "h", title: "t", semver: "major", hidden: true })] }] }), undefined);

  const html = buildReleaseControlHtml({
    modelSettings,
    range: { base: "v1.2.3", head: "HEAD", version: "Unreleased" },
    busy: false,
    document: { version: "Unreleased", base_ref: "v1.2.3", head_ref: "HEAD", item_count: 1, rendered: {}, ...doc("minor") },
  });
  const named = buildReleaseControlHtml({
    modelSettings,
    range: { base: "v1.2.3", head: "HEAD", version: "v9.9.9" },
    busy: false,
    document: { version: "v9.9.9", base_ref: "v1.2.3", head_ref: "HEAD", item_count: 1, rendered: {}, ...doc("minor") },
  });

  assert.match(html, /data-action="useVersion" data-version="v1\.3\.0">v1\.3\.0<\/button>/);
  assert.doesNotMatch(named, /data-action="useVersion"/);
});

test("surfaces review flags on the change itself", () => {
  const risky = draftItem({
    id: "risky",
    title: "wip",
    commit_signals: ["semantic:api-break-candidate"],
    semantic: {
      engine: "intentumdiff",
      engine_version: "1.0.0",
      verdict: "behavioral",
      complete: true,
      files_reviewed: 1,
      files_unreviewed: 2,
      group_counts: {},
      languages: ["python"],
      style_only_files: [],
      guardrails: [],
    },
  });
  const html = buildReleaseControlHtml({
    modelSettings,
    range,
    busy: false,
    document: { version: "Unreleased", base_ref: "v1.0.0", head_ref: "HEAD", item_count: 1, rendered: {}, sections: [{ title: "Changed", items: [risky] }] },
  });
  const beforeDetails = html.slice(html.indexOf('data-item-id="risky"'), html.indexOf('<details class="semantic-evidence'));

  assert.equal(semanticFlags(risky).length, 2);
  assert.match(semanticFlags(risky)[0], /breaking change/i);
  assert.match(semanticFlags(risky)[1], /2 files/);
  assert.deepEqual(semanticFlags(draftItem({ id: "calm", title: "calm" })), []);
  assert.match(beforeDetails, /<div class="flag"><svg class="verlato-icon warning"[\s\S]*breaking change/i);
});

test("renders backticked names in a note as code and keeps the raw text for editing", () => {
  const html = buildReleaseControlHtml({
    modelSettings,
    range,
    busy: false,
    document: {
      version: "Unreleased",
      base_ref: "v1.0.0",
      head_ref: "HEAD",
      item_count: 1,
      rendered: {},
      sections: [{ title: "Changed", items: [draftItem({ id: "ci_1", title: "t", summary: "Renamed `open_tasks` to <pending>." })] }],
    },
  });

  assert.match(html, /<p class="summary" data-text="Renamed `open_tasks` to &lt;pending&gt;\.">Renamed <code>open_tasks<\/code> to &lt;pending&gt;\.<\/p>/);
  assert.match(html, /summary\.dataset\.text \|\| summary\.textContent/);
  assert.match(html, /vscode\.postMessage\(\{ type: 'editSummary', itemId, text \}\)/);
});

function manifestSettings() {
  const sections = [].concat(manifest.contributes.configuration);
  return Object.assign({}, ...sections.map((section) => section.properties));
}

function draftItem(overrides) {
  return {
    id: overrides.id,
    title: overrides.title,
    summary: "A concise release note",
    kind: "changed",
    area: "backend",
    audience: "external",
    semver: "patch",
    confidence: 0.82,
    pr_number: null,
    commit_shas: ["abcdef123456"],
    base_ref: "v1.0.0",
    head_ref: "HEAD",
    files: ["verlato/cli/main.py"],
    commit_signals: ["diff-fallback"],
    status: "needs-review",
    reviewed_by: null,
    reviewed_at: null,
    edited_summary: null,
    ...overrides,
  };
}

test("uses Verlato's own palette by default and the editor theme on request", () => {
  const base = { modelSettings, range, busy: false };
  const brand = buildReleaseControlHtml(base);
  const editor = buildReleaseControlHtml({ ...base, appearance: "editor" });

  assert.match(brand, /<body[^>]* data-theme="verlato"/);
  assert.match(editor, /<body[^>]* data-theme="editor"/);
  assert.match(buildReleaseControlHtml({ ...base, appearance: "nonsense" }), /<body[^>]* data-theme="verlato"/);
  assert.match(buildReleaseActivityHtml({ requests: [] }), /<body data-theme="verlato">/);
  assert.match(buildReleaseReleasesHtml({ appearance: "editor" }), /<body data-theme="editor">/);
  // The brand palette is the original one.
  assert.match(brand, /body\[data-theme="verlato"\] \{[\s\S]*--verlato-bg: #020912;[\s\S]*--verlato-green: #22c55e;[\s\S]*--verlato-blue: #3b82f6;/);
  const appearance = manifest.contributes.configuration
    .map((section) => section.properties["verlato.appearance"])
    .find(Boolean);
  assert.equal(appearance.default, "verlato");
  assert.deepEqual(appearance.enum, ["verlato", "editor"]);
});

test("names what is happening when a request goes through the service", () => {
  const running = (method) => buildReleaseControlHtml({
    modelSettings,
    range,
    busy: true,
    requests: [{ id: 7, command: "verlato-service", args: [method], label: `service ${method}`, status: "running", startedAt: "2026-12-21T00:00:00Z", stdout: "", stderr: "" }],
  });

  assert.match(running("draft.get"), /class="progress-strip scan"[\s\S]*<strong>Drafting release notes<\/strong>/);
  assert.match(running("draft.review"), /<strong>Saving your review<\/strong>/);
  assert.match(running("draft.apply"), /<strong>Writing release notes<\/strong>/);
});

test("keeps rows at the top when a filter leaves little to show", () => {
  const html = buildReleaseControlHtml({ modelSettings, range, busy: false });

  assert.match(html, /main \{[^}]*align-content: start;/);
  assert.match(html, /Nothing left to review/);
});

test("explains an item's SemVer impact on hover with its bump reason", () => {
  const reason = "Major bump: a breaking change (marked by its commit or PR); `display_name` renamed to `full_name`.";
  const render = (item) => buildReleaseControlHtml({
    modelSettings,
    range,
    busy: false,
    document: {
      version: "Unreleased",
      base_ref: "v1.0.0",
      head_ref: "HEAD",
      item_count: 1,
      rendered: { "github-release": "", changelog: "" },
      sections: [{ title: "Breaking Changes", items: [item] }],
    },
    overview: { branches: [], tags: [], commits: [], releases: [], unpublishedCount: 0 },
  });
  const html = render(draftItem({ id: "ci_1", title: "Rename display name", semver: "major", bump_reason: reason }));
  assert.match(html, /<span title="Major bump: a breaking change \(marked by its commit or PR\); `display_name` renamed to `full_name`\.">major change<\/span>/);
  // Older runtimes send no reason: the chip has no tooltip.
  assert.match(render(draftItem({ id: "ci_1", title: "Rename display name", semver: "major" })), /<span>major change<\/span>/);
});

test("release-note fragments are marked in the draft, with open, delete and add actions", () => {
  const standalone = draftItem({
    id: "fr_0123456789ab",
    title: "Handle empty exports",
    summary: "Handle empty exports.",
    pr_number: null,
    commit_shas: [],
    status: "ready",
    commit_signals: ["fragment:changelog.d/empty-exports.md"],
    fragments: ["changelog.d/empty-exports.md"],
  });
  const shaped = draftItem({ id: "ci_1", title: "Add CSV export", pr_number: 12, fragments: ["changelog.d/12.added.md"] });
  const plain = draftItem({ id: "ci_2", title: "Tidy code" });
  const html = buildReleaseControlHtml({
    modelSettings,
    range,
    busy: false,
    document: {
      version: "Unreleased",
      base_ref: "v1.0.0",
      head_ref: "HEAD",
      item_count: 3,
      rendered: {},
      sections: [{ kind: "added", title: "Added", items: [standalone, shaped, plain] }],
      fragments: ["changelog.d/12.added.md", "changelog.d/empty-exports.md"],
    },
  });
  const card = (id) => html.slice(html.indexOf(`data-item-id="${id}"`), html.indexOf("</article>", html.indexOf(`data-item-id="${id}"`)));

  assert.match(card("fr_0123456789ab"), /<span class="badge fragment" title="A release-note fragment written by a person: changelog\.d\/empty-exports\.md">Fragment<\/span>/);
  assert.match(card("fr_0123456789ab"), /From the fragment changelog\.d\/empty-exports\.md/);
  assert.match(card("fr_0123456789ab"), /<button data-action="openFile" data-path="changelog\.d\/empty-exports\.md"[^>]*>Open the fragment empty-exports\.md<\/button>/);
  assert.match(card("fr_0123456789ab"), /data-action="removeFragment" data-path="changelog\.d\/empty-exports\.md"/);
  // A fragment's own entry names no change, so another fragment can't describe it.
  assert.doesNotMatch(card("fr_0123456789ab"), /data-action="addFragmentFor"/);

  assert.match(card("ci_1"), /<span class="badge fragment" title="Its line comes from a release-note fragment: changelog\.d\/12\.added\.md">From a fragment<\/span>/);
  assert.match(card("ci_1"), /From: Add CSV export/);
  assert.match(card("ci_1"), /data-action="addFragmentFor" data-item="ci_1">Write a release-note fragment for this change</);

  assert.doesNotMatch(card("ci_2"), /badge fragment|removeFragment/);
  assert.match(card("ci_2"), /data-action="addFragmentFor" data-item="ci_2"/);

  assert.match(html, /<button data-action="addFragment">Add a release-note fragment<\/button>/);
  assert.match(html, /<p class="write-note">Writing to CHANGELOG\.md uses 2 release-note fragments; Verlato then deletes, archives or keeps them/);
  assert.match(html, /addFragment: 'addFragment'/);
  assert.match(html, /addFragmentFor: 'addFragment'/);
  assert.match(html, /type: 'removeFragment', path: button\.dataset\.path/);
});

test("a draft without fragments has no fragment note in the write bar", () => {
  const html = buildReleaseControlHtml({
    modelSettings,
    range,
    busy: false,
    document: {
      version: "Unreleased", base_ref: "v1.0.0", head_ref: "HEAD", item_count: 1, rendered: {},
      sections: [{ kind: "changed", title: "Changed", items: [draftItem({ id: "ci_1", title: "t" })] }],
    },
  });
  assert.doesNotMatch(html, /class="write-note"/);
});

test("the Add a Release-Note Fragment command is contributed to the palette, view and walkthrough", () => {
  const command = manifest.contributes.commands.find((entry) => entry.command === "verlato.addFragment");
  assert.equal(command.title, "Add a Release-Note Fragment...");
  assert.ok(manifest.activationEvents.includes("onCommand:verlato.addFragment"));
  assert.ok(manifest.contributes.menus["view/title"].some((entry) => entry.command === "verlato.addFragment" && entry.when === "view == verlato.control"));
  const write = manifest.contributes.walkthroughs[0].steps.find((step) => step.id === "verlato.write");
  assert.match(write.description, /command:verlato\.addFragment/);
});
