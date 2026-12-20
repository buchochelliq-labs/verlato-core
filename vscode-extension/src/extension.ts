import * as vscode from "vscode";

import { registerCommands } from "./commands/registerCommands";
import { VerlatoClient } from "./client/verlatoClient";
import { McpServerController } from "./mcpServer";
import { ReleaseSourcesProvider } from "./tree/releaseSourcesProvider";
import { ReleaseActivityViewProvider } from "./webview/releaseActivityView";
import { PreviewPanel } from "./webview/previewPanel";
import { ReleaseControlViewProvider } from "./webview/releaseControlView";
import { ReleaseReleasesViewProvider } from "./webview/releaseReleasesView";
import { RuntimeManager } from "./runtimeManager";

export function activate(context: vscode.ExtensionContext): void {
  const workspaceFolder = vscode.workspace.workspaceFolders?.[0];
  if (!workspaceFolder) {
    activateWithoutFolder(context);
    return;
  }

  const output = vscode.window.createOutputChannel("Verlato");
  const client = new VerlatoClient(workspaceFolder, context.extensionPath, output);
  const runtime = new RuntimeManager(context, workspaceFolder.uri.fsPath, output);
  client.setRuntimePreparation(() => runtime.prepare());
  const mcpServer = new McpServerController(workspaceFolder);
  const previewPanel = new PreviewPanel();
  const releaseSourcesProvider = new ReleaseSourcesProvider();
  const statusBarItem = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 100);
  let clientDetail = "";
  let releaseReleasesView: ReleaseReleasesViewProvider;
  let releaseControlView: ReleaseControlViewProvider | undefined;

  // The status bar says what needs doing next, not which process is running underneath.
  const updateStatusBar = () => {
    const running = client.getCommandRequests().some((request) => request.status === "running");
    const summary = releaseControlView?.getReviewSummary();
    let text = "$(tag) Verlato";
    let tooltip = "Draft release notes from the commits since your last release";
    if (running) {
      text = "$(sync~spin) Verlato";
      tooltip = "Verlato is working. Click to see progress.";
    } else if (summary && summary.needsReview > 0) {
      text = `$(checklist) Verlato: ${summary.needsReview} to review`;
      tooltip = `${summary.needsReview} of ${summary.publishable} changes in the draft need your review`;
    } else if (summary && summary.publishable > 0) {
      text = "$(check) Verlato: ready to write";
      tooltip = `All ${summary.publishable} changes are reviewed. Write the notes to your changelog.`;
    }
    statusBarItem.text = text;
    statusBarItem.tooltip = clientDetail ? `${tooltip}\n\n${clientDetail}` : tooltip;
  };

  releaseControlView = new ReleaseControlViewProvider(context.extensionUri, client, previewPanel, mcpServer, (document, overview, _modelSettings, suggestions) => {
    releaseSourcesProvider.refresh(overview);
    releaseReleasesView.refresh(document, overview, suggestions);
    updateStatusBar();
  });
  const controlView = releaseControlView;
  releaseReleasesView = new ReleaseReleasesViewProvider((ref, slot) => {
    controlView.useRef(ref, slot);
  });
  const releaseActivityView = new ReleaseActivityViewProvider(client);
  const releaseViewState = {
    refresh: (...args: Parameters<ReleaseControlViewProvider["refresh"]>) => {
      const [_document, overview] = args;
      controlView.refresh(...args);
      releaseSourcesProvider.refresh(overview);
    },
    getDocument: () => controlView.getDocument(),
  };
  statusBarItem.name = "Verlato";
  statusBarItem.command = "verlato.openControl";
  updateStatusBar();
  statusBarItem.show();

  context.subscriptions.push(
    output,
    client,
    mcpServer,
    statusBarItem,
    vscode.window.registerWebviewViewProvider("verlato.control", controlView),
    vscode.window.registerWebviewViewProvider("verlato.releases", releaseReleasesView),
    vscode.window.registerWebviewViewProvider("verlato.activity", releaseActivityView),
    vscode.window.createTreeView("verlato.sources", { treeDataProvider: releaseSourcesProvider }),
    vscode.commands.registerCommand("verlato.openControl", () => {
      void vscode.commands.executeCommand("verlato.control.focus");
    }),
    vscode.commands.registerCommand("verlato.openActivity", () => {
      releaseActivityView.reveal();
    }),
    vscode.commands.registerCommand("verlato.downloadRuntime", async () => {
      const executable = await runtime.download();
      if (executable) {
        client.useRuntime(executable);
        await client.initialize();
      }
    }),
  );

  client.onDidChangeStatus((status) => {
    clientDetail = status.detail;
    updateStatusBar();
  });
  client.onDidChangeRequests(() => updateStatusBar());

  registerCommands(context, client, releaseViewState, previewPanel, mcpServer, controlView);
  releaseViewState.refresh(undefined, undefined, client.getModelSettings());
  void client.initialize();
}

/**
 * With no folder open there is nothing to read, but the extension should still explain itself:
 * the Get Started view shows its welcome content, and every command says what to do instead of
 * failing with "command not found".
 */
function activateWithoutFolder(context: vscode.ExtensionContext): void {
  const emptyTree: vscode.TreeDataProvider<never> = {
    getTreeItem: (element) => element,
    getChildren: () => [],
  };
  context.subscriptions.push(vscode.window.createTreeView("verlato.welcome", { treeDataProvider: emptyTree }));

  const manifest = context.extension?.packageJSON as { contributes?: { commands?: { command: string }[] } } | undefined;
  for (const { command } of manifest?.contributes?.commands ?? []) {
    if (command === "verlato.openWalkthrough") {
      context.subscriptions.push(vscode.commands.registerCommand(command, () =>
        vscode.commands.executeCommand("workbench.action.openWalkthrough", `${context.extension.id}#verlato.getStarted`, false)));
      continue;
    }
    if (command === "verlato.openSettings") {
      context.subscriptions.push(vscode.commands.registerCommand(command, () =>
        vscode.commands.executeCommand("workbench.action.openSettings", `@ext:${context.extension.id}`)));
      continue;
    }
    context.subscriptions.push(vscode.commands.registerCommand(command, async () => {
      const action = await vscode.window.showInformationMessage(
        "Verlato drafts release notes from a git repository. Open a folder that has one to start.",
        "Open Folder",
      );
      if (action === "Open Folder") {
        await vscode.commands.executeCommand("vscode.openFolder");
      }
    }));
  }
}

export function deactivate(): void {}
