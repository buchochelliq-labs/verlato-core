// VS Code "Dark Modern" and "Light Modern" theme variables used by Verlato's webviews, plus the
// frame around each view, so screenshots look like the views do inside VS Code.
"use strict";

const variables = {
  "font-family": "Inter, 'Segoe UI', system-ui, sans-serif",
  "font-size": "13px",
  "editor-font-family": "'JetBrains Mono', 'DejaVu Sans Mono', monospace",
  foreground: "#cccccc",
  descriptionForeground: "#9d9d9d",
  "editor-background": "#1f1f1f",
  "editor-foreground": "#cccccc",
  "sideBar-background": "#181818",
  "sideBarTitle-foreground": "#cccccc",
  "sideBarSectionHeader-border": "#2b2b2b",
  "input-background": "#313131",
  "input-foreground": "#cccccc",
  "input-border": "#3c3c3c",
  focusBorder: "#0078d4",
  "button-background": "#0078d4",
  "button-foreground": "#ffffff",
  "button-hoverBackground": "#026ec1",
  "button-secondaryBackground": "#313131",
  "button-secondaryForeground": "#cccccc",
  "button-secondaryHoverBackground": "#3c3c3c",
  "badge-background": "#616161",
  "badge-foreground": "#f8f8f8",
  "list-hoverBackground": "#2a2d2e",
  "list-activeSelectionBackground": "#04395e",
  "textLink-foreground": "#4daafc",
  "charts-green": "#89d185",
  "charts-blue": "#3794ff",
  "charts-yellow": "#cca700",
  errorForeground: "#f85149",
  "textBlockQuote-background": "#2b2b2b",
  "progressBar-background": "#0078d4",
  "icon-foreground": "#cccccc",
  "editorWidget-border": "#313131",
  "editorWidget-background": "#202020",
  "dropdown-background": "#313131",
  "dropdown-foreground": "#cccccc",
  "dropdown-border": "#3c3c3c",
  "editorWarning-foreground": "#cca700",
  "textCodeBlock-background": "#2b2b2b",
  "widget-border": "#313131",
  "widget-shadow": "rgba(0, 0, 0, .36)",
  "menu-background": "#1f1f1f",
  "menu-foreground": "#cccccc",
  "menu-border": "#454545",
  "menu-selectionBackground": "#0078d4",
  "menu-selectionForeground": "#ffffff",
  "list-activeSelectionForeground": "#ffffff",
  "toolbar-hoverBackground": "rgba(90, 93, 94, .31)",
  "panelTitle-activeBorder": "#0078d4",
  "inputValidation-errorBackground": "#5a1d1d",
  "inputValidation-errorBorder": "#be1100",
  "editor-findMatchHighlightBackground": "rgba(234, 92, 0, .33)",
};

const lightVariables = {
  ...variables,
  foreground: "#3b3b3b",
  descriptionForeground: "#6e6e6e",
  "editor-background": "#ffffff",
  "editor-foreground": "#3b3b3b",
  "sideBar-background": "#f8f8f8",
  "sideBarTitle-foreground": "#3b3b3b",
  "sideBarSectionHeader-border": "#e5e5e5",
  "input-background": "#ffffff",
  "input-foreground": "#3b3b3b",
  "input-border": "#cecece",
  focusBorder: "#005fb8",
  "button-background": "#005fb8",
  "button-foreground": "#ffffff",
  "button-hoverBackground": "#0258a8",
  "button-secondaryBackground": "#e5e5e5",
  "button-secondaryForeground": "#3b3b3b",
  "button-secondaryHoverBackground": "#cccccc",
  "badge-background": "#cccccc",
  "badge-foreground": "#3b3b3b",
  "list-hoverBackground": "#f2f2f2",
  "list-activeSelectionBackground": "#e8e8e8",
  "list-activeSelectionForeground": "#000000",
  "textLink-foreground": "#005fb8",
  "charts-green": "#388a34",
  "charts-blue": "#1a85ff",
  "charts-yellow": "#bf8803",
  errorForeground: "#d1242f",
  "editorWarning-foreground": "#bf8803",
  "textBlockQuote-background": "#f2f2f2",
  "textCodeBlock-background": "#ebebeb",
  "progressBar-background": "#005fb8",
  "icon-foreground": "#3b3b3b",
  "editorWidget-border": "#c8c8c8",
  "editorWidget-background": "#f8f8f8",
  "dropdown-background": "#ffffff",
  "dropdown-foreground": "#3b3b3b",
  "dropdown-border": "#cecece",
  "widget-border": "#e5e5e5",
  "widget-shadow": "rgba(0, 0, 0, .16)",
  "menu-background": "#ffffff",
  "menu-foreground": "#3b3b3b",
  "menu-border": "#cecece",
  "menu-selectionBackground": "#005fb8",
  "menu-selectionForeground": "#ffffff",
  "toolbar-hoverBackground": "rgba(184, 184, 184, .31)",
  "panelTitle-activeBorder": "#005fb8",
  "inputValidation-errorBackground": "#f2dede",
  "inputValidation-errorBorder": "#be1100",
  "editor-findMatchHighlightBackground": "rgba(234, 92, 0, .33)",
};

const themes = { dark: variables, light: lightVariables };

function themeStyle(background, theme = "dark") {
  const lines = Object.entries(themes[theme] || variables).map(([name, value]) => `  --vscode-${name}: ${value};`);
  return `<style id="screenshot-theme">
:root {
${lines.join("\n")}
}
html, body { background: ${background}; color: var(--vscode-foreground); font-family: var(--vscode-font-family); font-size: var(--vscode-font-size); margin: 0; }
body { padding: 0; }
</style>`;
}

/** Insert the theme and a stub of the webview API into a webview's HTML. */
function themed(html, background, theme = "dark") {
  background = background || (themes[theme] || variables)["sideBar-background"];
  const stub = "<script>window.acquireVsCodeApi = () => ({ postMessage() {}, getState() { return undefined; }, setState() {} });</script>";
  return html.replace(/<head>/i, `<head>\n${themeStyle(background, theme)}\n${stub}`);
}

/** A VS Code side bar view title above a view's body. */
function sideBarFrame(title, bodyHtml, theme = "dark") {
  const palette = themes[theme] || variables;
  return `<!DOCTYPE html><html><head><meta charset="utf-8">${themeStyle(palette["sideBar-background"], theme)}
<style>
  body { padding: 0; }
  .view-title { height: 35px; display: flex; align-items: center; padding: 0 12px; font-size: 11px; font-weight: 600;
    letter-spacing: .04em; text-transform: uppercase; color: var(--vscode-sideBarTitle-foreground); border-bottom: 1px solid ${palette["sideBarSectionHeader-border"]}; }
</style></head><body><div class="view-title">${title}</div>${bodyHtml}</body></html>`;
}

module.exports = { variables, lightVariables, themes, themed, sideBarFrame, themeStyle };
