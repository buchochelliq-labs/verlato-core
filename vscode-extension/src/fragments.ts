/**
 * Release-note fragments in the extension: the guided "Add a release-note fragment" flow and the
 * small helpers the Release Notes view uses to show fragments in a draft.
 *
 * Nothing here writes files. The runtime's `fragment.new` writes the fragment in the repository's
 * configured folder and format (`changelog.fragments.directory`), and `draft.apply` consumes the
 * fragments a release used (`changelog.fragments.on_apply`), exactly as the CLI does.
 */
import { ApplyResult, DraftDocument, DraftItem, NewFragmentRequest } from "./client/types";

/** The fragment signal prefix the runtime records on an item (`fragment:<path>`). */
const FRAGMENT_SIGNAL = "fragment:";

/** Changelog sections, in the runtime's order, with their default titles. */
export const FRAGMENT_SECTIONS: { kind: string; title: string; detail?: string }[] = [
  { kind: "added", title: "Added", detail: "New features" },
  { kind: "changed", title: "Changed", detail: "Changes to existing behaviour" },
  { kind: "fixed", title: "Fixed", detail: "Bug fixes" },
  { kind: "breaking", title: "Breaking Changes", detail: "Marks the change as breaking (a major version)" },
  { kind: "deprecated", title: "Deprecated" },
  { kind: "removed", title: "Removed" },
  { kind: "security", title: "Security" },
  { kind: "performance", title: "Performance" },
  { kind: "documentation", title: "Documentation" },
  { kind: "refactoring", title: "Refactoring" },
  { kind: "tests", title: "Tests" },
  { kind: "build", title: "Build" },
  { kind: "internal", title: "Internal" },
  { kind: "other", title: "Other" },
];

export interface FragmentPick<T> {
  label: string;
  description?: string;
  detail?: string;
  value: T;
}

/** The questions the flow asks; VS Code's quick pick and input box in the extension. */
export interface FragmentPrompts {
  pick<T>(items: FragmentPick<T>[], options: { title: string; placeHolder: string }): Promise<FragmentPick<T> | undefined>;
  input(options: {
    title: string;
    prompt: string;
    value?: string;
    placeHolder?: string;
    validateInput(value: string): string | undefined;
  }): Promise<string | undefined>;
}

/** The fragment paths that shaped an item (`fragments`, or its `fragment:` signals). */
export function fragmentPaths(item: DraftItem): string[] {
  if (item.fragments?.length) {
    return item.fragments;
  }
  return (item.commit_signals ?? [])
    .filter((signal) => signal.startsWith(FRAGMENT_SIGNAL))
    .map((signal) => signal.slice(FRAGMENT_SIGNAL.length));
}

/** Whether the item is a fragment's own entry (not a detected change a fragment rewrote). */
export function isStandaloneFragment(item: DraftItem): boolean {
  return item.id.startsWith("fr_");
}

/** Whether a fragment can name this item: it needs a pull request or a commit to point at. */
export function canDescribe(item: DraftItem): boolean {
  return !isStandaloneFragment(item) && (item.pr_number != null || (item.commit_shas?.length ?? 0) > 0);
}

/** "changelog.d/export.md" -> "export.md", for short labels. */
export function fragmentName(path: string): string {
  return path.split("/").pop() || path;
}

function sectionTitles(document: DraftDocument | undefined): Map<string, string> {
  // The draft's own section titles (`changelog.sections`) win over the defaults.
  return new Map((document?.sections ?? []).map((section) => [section.kind, section.title]));
}

function itemLabel(item: DraftItem): string {
  const ref = item.pr_number != null ? `#${item.pr_number}` : item.commit_shas?.[0]?.slice(0, 7) ?? "";
  return ref ? `${ref} ${item.title}` : item.title;
}

/**
 * Ask what the fragment says and which change it is for, and return the `fragment.new` request,
 * or undefined if the person cancelled. With `target`, the fragment describes that change.
 */
export async function promptForFragment(
  prompts: FragmentPrompts,
  document: DraftDocument | undefined,
  target?: DraftItem,
): Promise<NewFragmentRequest | undefined> {
  const title = "Add a release-note fragment";
  let item = target && canDescribe(target) ? target : undefined;
  if (!target) {
    const candidates = (document?.sections ?? []).flatMap((section) => section.items).filter(canDescribe);
    if (candidates.length) {
      const choice = await prompts.pick<DraftItem | undefined>(
        [
          { label: "$(add) A new entry of its own", detail: "Adds a line to the notes that no commit describes", value: undefined },
          ...candidates.map((candidate) => ({
            label: itemLabel(candidate),
            description: candidate.kind,
            detail: candidate.summary,
            value: candidate,
          })),
        ],
        { title, placeHolder: "What is the fragment for? A change in this draft, or a new entry" },
      );
      if (!choice) {
        return undefined;
      }
      item = choice.value;
    }
  }

  let append = false;
  if (item) {
    const mode = await prompts.pick<boolean>(
      [
        { label: "Replace its line", detail: "Your text becomes the change's line in the notes", value: false },
        { label: "Add to its line", detail: "Your text follows the generated line", value: true },
      ],
      { title, placeHolder: `How should the fragment change “${item.title}”?` },
    );
    if (!mode) {
      return undefined;
    }
    append = mode.value;
  }

  const titles = sectionTitles(document);
  const sections: FragmentPick<string | undefined>[] = FRAGMENT_SECTIONS.map((section) => ({
    label: titles.get(section.kind) ?? section.title,
    description: section.kind,
    detail: section.detail,
    value: section.kind,
  }));
  if (item) {
    sections.unshift({
      label: "Keep its section",
      description: item.kind,
      detail: "Only the wording changes",
      value: undefined,
    });
  }
  const section = await prompts.pick(sections, {
    title,
    placeHolder: item ? "Which section should the change be in?" : "Which section is the entry in?",
  });
  if (!section) {
    return undefined;
  }

  const text = await prompts.input({
    title,
    prompt: append ? "The text that follows the change's line" : "The line, as it should read in the notes",
    value: item && !append ? item.summary : undefined,
    placeHolder: "Export a board as CSV, including each task's tags.",
    validateInput: (value) => (value.trim() ? undefined : "A fragment needs some text."),
  });
  if (text === undefined || !text.trim()) {
    return undefined;
  }

  const request: NewFragmentRequest = { text: text.trim() };
  if (section.value) {
    request.section = section.value;
  }
  if (item) {
    if (item.pr_number != null) {
      request.pr = item.pr_number;
    } else if (item.commit_shas?.[0]) {
      request.commit = item.commit_shas[0].slice(0, 12);
    }
    if (append) {
      request.append = true;
    }
  }
  return request;
}

/** What writing did with the draft's fragments, as a sentence, or undefined if nothing. */
export function describeConsumedFragments(result: ApplyResult): string | undefined {
  const consumed = result.fragments;
  if (!consumed?.paths.length) {
    return undefined;
  }
  const count = consumed.paths.length;
  const noun = count === 1 ? "release-note fragment" : "release-note fragments";
  switch (consumed.action) {
    case "deleted":
      return `Deleted the ${count === 1 ? "" : `${count} `}${noun} it used.`;
    case "archived":
      return `Archived the ${count === 1 ? "" : `${count} `}${noun} it used.`;
    case "kept":
      return `Kept the ${count === 1 ? "" : `${count} `}${noun} it used (changelog.fragments.on_apply is "keep").`;
    default:
      return undefined;
  }
}
