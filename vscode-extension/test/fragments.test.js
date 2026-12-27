const assert = require("node:assert/strict");
const test = require("node:test");

const {
  FRAGMENT_SECTIONS,
  canDescribe,
  describeConsumedFragments,
  fragmentName,
  fragmentPaths,
  isStandaloneFragment,
  promptForFragment,
} = require("../dist/fragments");

function item(overrides = {}) {
  return {
    id: "ci_1",
    title: "Add CSV export",
    summary: "Added CSV export.",
    kind: "added",
    area: "general",
    audience: "external",
    semver: "minor",
    confidence: 0.9,
    pr_number: 12,
    commit_shas: ["3f2a9c1d4e5f60718293a4b5c6d7e8f901234567"],
    base_ref: "v1.0.0",
    head_ref: "HEAD",
    files: [],
    commit_signals: [],
    status: "ready",
    reviewed_by: null,
    reviewed_at: null,
    edited_summary: null,
    hidden: false,
    ...overrides,
  };
}

function documentWith(items, sections = undefined) {
  return {
    version: "Unreleased",
    generated_on: "2026-12-27",
    base_ref: "v1.0.0",
    head_ref: "HEAD",
    targets: [],
    sections: sections ?? [{ kind: "added", title: "Added", items }],
    rendered: {},
    item_count: items.length,
  };
}

/** Scripted answers: each pick answers with the option whose label (or value) matches. */
function scripted(answers) {
  const asked = [];
  return {
    asked,
    prompts: {
      pick(options, meta) {
        asked.push({ kind: "pick", placeHolder: meta.placeHolder, labels: options.map((o) => o.label) });
        const answer = answers.shift();
        if (answer === undefined) return Promise.resolve(undefined);
        return Promise.resolve(options.find((o) => o.label === answer || o.description === answer));
      },
      input(options) {
        asked.push({ kind: "input", prompt: options.prompt, value: options.value, invalidEmpty: options.validateInput("  ") });
        return Promise.resolve(answers.shift());
      },
    },
  };
}

test("a new entry of its own asks for a section and the text", async () => {
  const { prompts, asked } = scripted(["fixed", "Handle empty exports"]);
  const request = await promptForFragment(prompts, undefined);
  assert.deepEqual(request, { text: "Handle empty exports", section: "fixed" });
  assert.deepEqual(asked.map((a) => a.kind), ["pick", "input"]);
  assert.equal(asked[1].invalidEmpty, "A fragment needs some text.");
});

test("a fragment for a change names its PR, and replacing starts from its line", async () => {
  const { prompts, asked } = scripted(["Replace its line", "Keep its section", "Export a board as CSV."]);
  const request = await promptForFragment(prompts, documentWith([item()]), item());
  assert.deepEqual(request, { text: "Export a board as CSV.", pr: 12 });
  assert.equal(asked[2].value, "Added CSV export.");
  assert.equal(asked[1].labels[0], "Keep its section");
});

test("appending to a commit-only change names the commit and can move its section", async () => {
  const target = item({ pr_number: null });
  const { prompts } = scripted(["Add to its line", "security", "Escapes cell values."]);
  const request = await promptForFragment(prompts, documentWith([target]), target);
  assert.deepEqual(request, { text: "Escapes cell values.", section: "security", commit: "3f2a9c1d4e5f", append: true });
});

test("from the command palette, it offers the draft's changes but not fragment entries", async () => {
  const fragmentEntry = item({ id: "fr_abc", pr_number: null, commit_shas: [], title: "Standalone" });
  const { prompts, asked } = scripted(["#12 Add CSV export", "Replace its line", "Added", "Export boards."]);
  const request = await promptForFragment(prompts, documentWith([item(), fragmentEntry]));
  assert.deepEqual(request, { text: "Export boards.", section: "added", pr: 12 });
  assert.deepEqual(asked[0].labels, ["$(add) A new entry of its own", "#12 Add CSV export"]);
});

test("the section list uses the draft's own section titles", async () => {
  const doc = documentWith([item()], [{ kind: "added", title: "Features", items: [item()] }]);
  const { prompts, asked } = scripted(["$(add) A new entry of its own", "Features", "New."]);
  const request = await promptForFragment(prompts, doc);
  assert.equal(request.section, "added");
  assert.ok(asked[1].labels.includes("Features"));
  assert.equal(asked[1].labels.length, FRAGMENT_SECTIONS.length);
});

test("cancelling at any step writes nothing", async () => {
  for (const answers of [[], ["Replace its line"], ["Replace its line", "Keep its section"]]) {
    const { prompts } = scripted([...answers]);
    assert.equal(await promptForFragment(prompts, documentWith([item()]), item()), undefined);
  }
});

test("fragment helpers read paths, names and what writing did", () => {
  assert.deepEqual(fragmentPaths(item({ fragments: ["changelog.d/a.md"] })), ["changelog.d/a.md"]);
  assert.deepEqual(fragmentPaths(item({ commit_signals: ["semantic:additive", "fragment:changelog.d/b.md"] })), ["changelog.d/b.md"]);
  assert.equal(fragmentName("changelog.d/12.fixed.md"), "12.fixed.md");
  assert.equal(isStandaloneFragment(item({ id: "fr_123" })), true);
  assert.equal(canDescribe(item({ pr_number: null, commit_shas: [] })), false);
  const result = { target: "changelog", path: "CHANGELOG.md", format: "changelog", action: "updated", bytes_written: 10 };
  assert.equal(describeConsumedFragments(result), undefined);
  assert.equal(describeConsumedFragments({ ...result, fragments: { action: "deleted", paths: ["changelog.d/a.md"] } }), "Deleted the release-note fragment it used.");
  assert.equal(describeConsumedFragments({ ...result, fragments: { action: "archived", paths: ["a", "b"] } }), "Archived the 2 release-note fragments it used.");
});
