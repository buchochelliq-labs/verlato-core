import * as vscode from "vscode";

import { RepositoryCommit, RepositoryOverview, RepositoryRef } from "../client/types";

type SourceNode = SourceGroupNode | RefNode | CommitNode | ReleaseNode | EmptyNode;

export class ReleaseSourcesProvider implements vscode.TreeDataProvider<SourceNode> {
  private readonly onDidChangeTreeDataEmitter = new vscode.EventEmitter<SourceNode | undefined>();
  readonly onDidChangeTreeData = this.onDidChangeTreeDataEmitter.event;
  private overview: RepositoryOverview | undefined;

  refresh(overview?: RepositoryOverview): void {
    if (overview) {
      this.overview = overview;
    }
    this.onDidChangeTreeDataEmitter.fire(undefined);
  }

  getTreeItem(element: SourceNode): vscode.TreeItem {
    return element;
  }

  getChildren(element?: SourceNode): SourceNode[] {
    if (!this.overview) {
      return [new EmptyNode("Reading the repository...")];
    }
    if (!element) {
      return [
        new SourceGroupNode("Pull Requests", "prs", this.prCommits().length),
        new SourceGroupNode("Tags", "tags", this.overview.tags.length),
        new SourceGroupNode("Branches", "branches", this.overview.branches.length),
        new SourceGroupNode("Recent Commits", "commits", this.overview.commits.length),
        new SourceGroupNode("Releases", "releases", this.overview.releases.length + 1),
      ].filter((node) => node.count > 0);
    }
    if (element instanceof SourceGroupNode && element.kind === "prs") {
      return this.prCommits().map((commit) => new CommitNode(commit, "pull-request"));
    }
    if (element instanceof SourceGroupNode && element.kind === "tags") {
      return this.overview.tags.map((tag) => new RefNode(tag, "tag"));
    }
    if (element instanceof SourceGroupNode && element.kind === "branches") {
      return this.overview.branches.map((branch) => new RefNode(branch, "branch"));
    }
    if (element instanceof SourceGroupNode && element.kind === "commits") {
      return this.overview.commits.map((commit) => new CommitNode(commit, "commit"));
    }
    if (element instanceof SourceGroupNode && element.kind === "releases") {
      return [
        new ReleaseNode("Not released yet", this.overview.unpublishedCount, this.commitsForRelease(null).length),
        ...this.overview.releases.map((release) => new ReleaseNode(
          release.version,
          release.itemCount,
          this.commitsForRelease(release.version).length,
        )),
      ];
    }
    if (element instanceof ReleaseNode) {
      const commits = this.commitsForRelease(element.version === "Not released yet" ? null : element.version);
      if (!commits.length) {
        return [new EmptyNode("No recent commits belong to this release.")];
      }
      return commits.map((commit) => new CommitNode(commit, "commit"));
    }
    return [];
  }

  private prCommits(): RepositoryCommit[] {
    return (this.overview?.commits ?? []).filter((commit) => commit.prNumber !== null);
  }

  private commitsForRelease(version: string | null): RepositoryCommit[] {
    return (this.overview?.commits ?? []).filter((commit) => commit.release === version);
  }
}

class SourceGroupNode extends vscode.TreeItem {
  constructor(readonly labelText: string, readonly kind: string, readonly count: number) {
    super(labelText, vscode.TreeItemCollapsibleState.Expanded);
    this.description = String(count);
    this.contextValue = `verlato.source.group.${kind}`;
    this.iconPath = new vscode.ThemeIcon(groupIcon(kind));
  }
}

class RefNode extends vscode.TreeItem {
  /** The git ref the range commands use. */
  readonly ref: string;

  constructor(ref: RepositoryRef, kind: "branch" | "tag") {
    super(ref.name, vscode.TreeItemCollapsibleState.None);
    this.ref = ref.name;
    this.description = ref.detail;
    this.tooltip = `${kind}: ${ref.name}${ref.detail ? `\n${ref.detail}` : ""}`;
    this.contextValue = `verlato.source.${kind}`;
    this.iconPath = new vscode.ThemeIcon(kind === "tag" ? "tag" : "git-branch");
  }
}

class CommitNode extends vscode.TreeItem {
  /** The git ref the range commands use. */
  readonly ref: string;
  readonly sha: string;

  constructor(commit: RepositoryCommit, kind: "commit" | "pull-request") {
    super(kind === "pull-request" ? `PR #${commit.prNumber}` : commit.sha.slice(0, 7), vscode.TreeItemCollapsibleState.None);
    this.ref = commit.sha;
    this.sha = commit.sha;
    this.description = commit.release ? `released in ${commit.release}` : commit.subject;
    this.tooltip = [
      commit.subject,
      commit.author,
      `Commit: ${commit.sha}`,
      commit.prNumber ? `PR #${commit.prNumber}` : undefined,
      commit.release ? `Release: ${commit.release}` : "Unreleased",
    ].filter(Boolean).join("\n");
    this.contextValue = `verlato.source.${kind}`;
    this.iconPath = new vscode.ThemeIcon(kind === "pull-request" ? "git-pull-request" : "git-commit");
    this.command = {
      command: "verlato.openCommit",
      title: "Open Commit",
      arguments: [commit.sha],
    };
  }
}

class ReleaseNode extends vscode.TreeItem {
  constructor(readonly version: string, itemCount: number, commitCount: number) {
    super(version, commitCount > 0 ? vscode.TreeItemCollapsibleState.Collapsed : vscode.TreeItemCollapsibleState.None);
    this.description = `${itemCount} ${itemCount === 1 ? "note" : "notes"}`;
    this.contextValue = "verlato.source.group.release";
    this.iconPath = new vscode.ThemeIcon(version === "Not released yet" ? "circle-slash" : "package");
    this.tooltip = [
      `${version}: ${itemCount} release-note item(s)`,
      commitCount ? `${commitCount} recent commit(s) available to open.` : "No recent commits are currently mapped here.",
    ].join("\n");
  }
}

class EmptyNode extends vscode.TreeItem {
  constructor(label: string) {
    super(label, vscode.TreeItemCollapsibleState.None);
    this.contextValue = "verlato.source.empty";
    this.iconPath = new vscode.ThemeIcon("info");
  }
}

function groupIcon(kind: string): string {
  return {
    prs: "git-pull-request",
    tags: "tag",
    branches: "git-branch",
    commits: "git-commit",
    releases: "package",
  }[kind] ?? "list-tree";
}
