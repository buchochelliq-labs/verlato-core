/**
 * The one stylesheet shared by Verlato's webview views (Release Notes, Releases, Activity Log).
 *
 * Rules use only `--v-*` tokens. Two token sets define them: "verlato" (the default), which is
 * Verlato's own navy, green and blue palette, and "editor", where every colour comes from the
 * active VS Code theme (light, dark or high contrast). `<body data-theme>` picks the set.
 */
export function viewStyles(): string {
  return `
    * { box-sizing: border-box; }
    html { scroll-padding-top: 48px; }
    /* Tokens for "editor": every colour comes from the active VS Code theme. */
    body {
      --v-bg: var(--vscode-sideBar-background, var(--vscode-editor-background));
      --v-page: transparent;
      --v-fg: var(--vscode-foreground);
      --v-muted: var(--vscode-descriptionForeground);
      --v-heading: var(--v-muted);
      --v-line: var(--vscode-contrastBorder, var(--vscode-sideBarSectionHeader-border, var(--vscode-widget-border, rgba(128, 128, 128, .28))));
      --v-raised: var(--vscode-editorWidget-background, var(--vscode-sideBar-background));
      --v-code-bg: var(--vscode-textCodeBlock-background, var(--vscode-textBlockQuote-background, rgba(128, 128, 128, .14)));
      --v-hover: var(--vscode-list-hoverBackground, rgba(128, 128, 128, .12));
      --v-tool-hover: var(--vscode-toolbar-hoverBackground, var(--v-hover));
      --v-focus: var(--vscode-focusBorder);
      --v-link: var(--vscode-textLink-foreground);
      --v-link-active: var(--vscode-textLink-activeForeground, var(--vscode-textLink-foreground));
      --v-btn-bg: var(--vscode-button-background, #0078d4);
      --v-btn-fg: var(--vscode-button-foreground, #fff);
      --v-btn-hover: var(--vscode-button-hoverBackground, #026ec1);
      --v-btn-border: var(--vscode-button-border, transparent);
      --v-btn2-bg: var(--vscode-button-secondaryBackground, rgba(128, 128, 128, .2));
      --v-btn2-fg: var(--vscode-button-secondaryForeground, var(--v-fg));
      --v-btn2-hover: var(--vscode-button-secondaryHoverBackground, rgba(128, 128, 128, .3));
      --v-input-bg: var(--vscode-input-background, transparent);
      --v-input-fg: var(--vscode-input-foreground, var(--v-fg));
      --v-input-border: var(--vscode-input-border, var(--vscode-dropdown-border, var(--v-line)));
      --v-input-placeholder: var(--vscode-input-placeholderForeground, var(--v-muted));
      --v-select-bg: var(--vscode-dropdown-background, var(--vscode-input-background));
      --v-select-fg: var(--vscode-dropdown-foreground, var(--v-fg));
      --v-menu-bg: var(--vscode-menu-background, var(--v-raised));
      --v-menu-fg: var(--vscode-menu-foreground, var(--v-fg));
      --v-menu-border: var(--vscode-menu-border, var(--v-line));
      --v-menu-active-bg: var(--vscode-menu-selectionBackground, var(--v-hover));
      --v-menu-active-fg: var(--vscode-menu-selectionForeground, inherit);
      --v-selected-bg: var(--vscode-list-activeSelectionBackground, var(--v-hover));
      --v-selected-fg: var(--vscode-list-activeSelectionForeground, var(--v-fg));
      --v-tab-active: var(--vscode-panelTitle-activeBorder, var(--v-focus));
      --v-shadow: var(--vscode-widget-shadow, rgba(0, 0, 0, .36));
      --v-error-bg: var(--vscode-inputValidation-errorBackground, var(--v-raised));
      --v-error-border: var(--vscode-inputValidation-errorBorder, var(--v-danger));
      --v-flash: var(--vscode-editor-findMatchHighlightBackground, var(--v-hover));
      --v-progress: var(--vscode-progressBar-background, var(--v-info));
      --v-review: var(--vscode-editorWarning-foreground, var(--vscode-charts-yellow, #b89500));
      --v-flag: var(--v-review);
      --v-done: var(--vscode-charts-green, var(--vscode-testing-iconPassed, #3f9142));
      --v-info: var(--vscode-charts-blue, var(--vscode-textLink-foreground, #2f7fd6));
      --v-model: var(--v-info);
      --v-danger: var(--vscode-errorForeground, #d1242f);
      --v-mono: var(--vscode-editor-font-family, ui-monospace, Menlo, Consolas, monospace);
      --v-small: calc(var(--vscode-font-size, 13px) - 1px);
      --v-tiny: max(11px, calc(var(--vscode-font-size, 13px) - 2px));
      margin: 0;
      padding: 0;
      color: var(--v-fg);
      background: var(--v-page);
      font: var(--vscode-font-weight, 400) var(--vscode-font-size, 13px)/1.45 var(--vscode-font-family, system-ui, sans-serif);
    }
    /*
     * Tokens for "verlato" (the default): Verlato's own palette, a deep navy with the green and
     * blue of its mark, purple for model work and red for removals. It is a dark surface in
     * every VS Code theme, so it carries its own text and control colours too.
     */
    body[data-theme="verlato"] {
      --verlato-bg: #020912;
      --verlato-panel: #08111d;
      --verlato-green: #22c55e;
      --verlato-blue: #3b82f6;
      --verlato-red: #ef4444;
      --verlato-purple: #8b5cf6;
      --verlato-neutral: #9ca3af;
      --verlato-text: #e5e7eb;
      --verlato-border: rgba(156, 163, 175, .22);
      --v-bg: var(--verlato-bg);
      --v-page: linear-gradient(180deg, #06101d 0, var(--verlato-bg) 320px) var(--verlato-bg);
      --v-fg: var(--verlato-text);
      --v-muted: var(--verlato-neutral);
      --v-heading: var(--verlato-green);
      --v-line: var(--vscode-contrastBorder, var(--verlato-border));
      --v-raised: var(--verlato-panel);
      --v-code-bg: rgba(59, 130, 246, .14);
      --v-hover: rgba(156, 163, 175, .12);
      --v-tool-hover: rgba(156, 163, 175, .18);
      --v-focus: var(--verlato-blue);
      --v-link: #7fb0ff;
      --v-link-active: #a9caff;
      --v-btn-bg: #2563eb;
      --v-btn-fg: #ffffff;
      --v-btn-hover: #1d4ed8;
      --v-btn-border: transparent;
      --v-btn2-bg: #152236;
      --v-btn2-fg: var(--verlato-text);
      --v-btn2-hover: #1d2f4a;
      --v-input-bg: #0c1726;
      --v-input-fg: var(--verlato-text);
      --v-input-border: rgba(156, 163, 175, .32);
      --v-input-placeholder: #6b7280;
      --v-select-bg: #0c1726;
      --v-select-fg: var(--verlato-text);
      --v-menu-bg: #0c1726;
      --v-menu-fg: var(--verlato-text);
      --v-menu-border: rgba(156, 163, 175, .32);
      --v-menu-active-bg: #2563eb;
      --v-menu-active-fg: #ffffff;
      --v-selected-bg: rgba(34, 197, 94, .18);
      --v-selected-fg: var(--verlato-text);
      --v-tab-active: var(--verlato-green);
      --v-shadow: rgba(0, 0, 0, .5);
      --v-error-bg: rgba(239, 68, 68, .12);
      --v-error-border: var(--verlato-red);
      --v-flash: rgba(59, 130, 246, .22);
      --v-progress: var(--verlato-green);
      --v-review: var(--verlato-blue);
      --v-flag: #f59e0b;
      --v-done: var(--verlato-green);
      --v-info: var(--verlato-blue);
      --v-model: var(--verlato-purple);
      --v-danger: var(--verlato-red);
      color-scheme: dark;
    }
    body[data-theme="verlato"] main { min-height: 100vh; }
    main { padding: 4px 12px 16px; display: grid; align-content: start; gap: 12px; min-width: 0; container-type: inline-size; }
    body[data-has-footer="true"] main { padding-bottom: 8px; }
    main, .review, .group, .item, .suggestion, .variants, .welcome, .range-form, .panel-body, .suggestion-run, .sub-panel {
      grid-template-columns: minmax(0, 1fr);
    }
    h1, h2, h3, p, ol, ul { margin: 0; }
    [hidden] { display: none !important; }
    small { font-size: var(--v-tiny); color: var(--v-muted); }
    code, pre { font-family: var(--v-mono); font-size: var(--v-small); }
    code { padding: 0 3px; border-radius: 3px; background: var(--v-code-bg); overflow-wrap: anywhere; }
    pre {
      margin: 4px 0 0;
      padding: 8px;
      max-height: 280px;
      overflow: auto;
      white-space: pre-wrap;
      overflow-wrap: anywhere;
      border-radius: 3px;
      background: var(--v-code-bg);
      color: var(--v-fg);
    }
    a, .link {
      color: var(--v-link);
      text-decoration: none;
      cursor: pointer;
    }
    a:hover, .link:hover { color: var(--v-link-active); text-decoration: underline; }
    :focus-visible { outline: 1px solid var(--v-focus); outline-offset: 1px; }

    /* ---- icons ---------------------------------------------------------- */
    .verlato-icon {
      flex: none;
      width: 16px;
      height: 16px;
      fill: none;
      stroke: currentColor;
      stroke-width: 1.25;
      stroke-linecap: round;
      stroke-linejoin: round;
      vertical-align: -3px;
    }
    .verlato-icon .solid { fill: currentColor; stroke: none; }

    /* ---- buttons -------------------------------------------------------- */
    button {
      display: inline-flex;
      align-items: center;
      justify-content: center;
      gap: 4px;
      min-height: 26px;
      padding: 2px 10px;
      border: 1px solid var(--v-btn-border);
      border-radius: 2px;
      color: var(--v-btn2-fg);
      background: var(--v-btn2-bg);
      font: inherit;
      font-size: var(--v-small);
      line-height: 1.3;
      cursor: pointer;
    }
    button:hover { background: var(--v-btn2-hover); }
    button.primary {
      color: var(--v-btn-fg);
      background: var(--v-btn-bg);
    }
    button.primary:hover { background: var(--v-btn-hover); }
    button.wide { width: 100%; min-height: 28px; }
    button:disabled, body[data-model-busy="true"] .model-action {
      opacity: .5;
      cursor: default;
    }
    button.ghost, button.link, button.icon-button, .menu > summary {
      border-color: transparent;
      background: transparent;
      color: var(--v-fg);
    }
    button.ghost:hover, button.icon-button:hover, .menu > summary:hover { background: var(--v-tool-hover); }
    button.link {
      display: inline;
      min-height: 0;
      padding: 0;
      color: var(--v-link);
      font-size: inherit;
      text-align: left;
    }
    button.link:hover { background: transparent; }
    button.icon-button, .menu > summary {
      width: 26px;
      min-width: 26px;
      height: 26px;
      min-height: 26px;
      padding: 0;
      border-radius: 4px;
    }
    button.copy {
      min-height: 20px;
      margin-left: auto;
      padding: 0 6px;
      border-color: transparent;
      background: transparent;
      color: var(--v-muted);
      font-size: var(--v-tiny);
    }
    button.copy:hover { color: var(--v-fg); background: var(--v-hover); }
    button.copy .verlato-icon { width: 14px; height: 14px; }

    /* ---- form fields ---------------------------------------------------- */
    input, select, textarea {
      width: 100%;
      min-width: 0;
      min-height: 26px;
      padding: 3px 6px;
      border: 1px solid var(--v-input-border);
      border-radius: 2px;
      color: var(--v-input-fg);
      background: var(--v-input-bg);
      font: inherit;
    }
    select {
      color: var(--v-select-fg);
      background: var(--v-select-bg);
      text-overflow: ellipsis;
    }
    textarea { resize: vertical; line-height: 1.45; }
    input:focus, select:focus, textarea:focus { outline: 1px solid var(--v-focus); outline-offset: -1px; border-color: var(--v-focus); }
    input::placeholder { color: var(--v-input-placeholder); }
    .field { display: grid; gap: 3px; min-width: 0; }
    .field > label { font-size: var(--v-small); color: var(--v-muted); }
    .field-hint { font-size: var(--v-tiny); color: var(--v-muted); }

    /* ---- badges --------------------------------------------------------- */
    .badge {
      display: inline-block;
      flex: none;
      padding: 0 6px;
      border: 1px solid var(--v-line);
      border-radius: 9px;
      color: var(--v-muted);
      font-size: var(--v-tiny);
      line-height: 16px;
      white-space: nowrap;
    }
    .badge::first-letter { text-transform: uppercase; }
    .badge.status { border-color: transparent; color: var(--v-fg); background: color-mix(in srgb, var(--v-tone, var(--v-muted)) 22%, transparent); }
    .badge.needs-review { --v-tone: var(--v-review); }
    .badge.ready, .badge.accepted, .badge.edited { --v-tone: var(--v-done); }
    .badge.hidden { --v-tone: var(--v-muted); color: var(--v-muted); }
    .badge.cached, .badge.provisional { border-style: dashed; }
    .badge.fragment { border-color: color-mix(in srgb, var(--v-info) 60%, var(--v-line)); }
    .write-note { margin: 0; color: var(--v-muted); font-size: var(--v-small); }
    .badge.semantic-behavioral { border-color: color-mix(in srgb, var(--v-review) 60%, var(--v-line)); }
    .badge.semantic-additive { border-color: color-mix(in srgb, var(--v-done) 60%, var(--v-line)); }
    .badge.request-status { display: inline-flex; align-items: center; gap: 4px; border-color: transparent; color: var(--v-fg); background: color-mix(in srgb, var(--v-tone, var(--v-muted)) 22%, transparent); }
    .badge.request-status.running { --v-tone: var(--v-info); }
    .badge.request-status.completed { --v-tone: var(--v-done); }
    .badge.request-status.failed { --v-tone: var(--v-danger); }
    .badge.request-status.cancelled { --v-tone: var(--v-muted); }
    .spinner {
      width: 9px;
      height: 9px;
      border: 1.5px solid currentColor;
      border-right-color: transparent;
      border-radius: 50%;
      animation: v-spin .8s linear infinite;
    }
    @keyframes v-spin { to { transform: rotate(360deg); } }

    /* ---- disclosure ----------------------------------------------------- */
    details > summary {
      display: flex;
      align-items: center;
      gap: 6px;
      min-width: 0;
      cursor: pointer;
      list-style: none;
      user-select: none;
    }
    details > summary::-webkit-details-marker { display: none; }
    details > summary::before {
      content: "";
      flex: none;
      width: 6px;
      height: 6px;
      margin: 0 3px 0 2px;
      border-right: 1.25px solid currentColor;
      border-bottom: 1.25px solid currentColor;
      opacity: .8;
      transform: rotate(-45deg);
      transition: transform .12s ease;
    }
    details[open] > summary::before { transform: rotate(45deg); }
    details > summary > span, details > summary > small { min-width: 0; color: var(--v-muted); font-weight: 400; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    details > summary:hover { color: var(--v-link-active); }

    /* ---- progress and notices ------------------------------------------ */
    .progress-strip {
      position: sticky;
      top: 0;
      z-index: 5;
      display: grid;
      grid-template-columns: minmax(0, 1fr) max-content;
      gap: 4px 8px;
      align-items: center;
      margin: 0 -12px;
      padding: 6px 12px 8px;
      border-bottom: 1px solid var(--v-line);
      background: var(--v-bg);
    }
    .progress-strip vscode-progress-bar { grid-column: 1 / -1; width: 100%; min-height: 2px; }
    /* One bar at a time: the element shows measured progress, the strip's own bar shows "working". */
    .progress-strip vscode-progress-bar:not([value]) { display: none; }
    .progress-strip:has(vscode-progress-bar[value])::before { display: none; }
    .progress-strip::before {
      content: "";
      grid-column: 1 / -1;
      height: 2px;
      margin: -6px -12px 2px;
      background: linear-gradient(90deg, transparent, var(--v-progress), transparent);
      background-size: 40% 100%;
      background-repeat: no-repeat;
      animation: v-slide 1.6s linear infinite;
    }
    @keyframes v-slide { from { background-position: -40% 0; } to { background-position: 140% 0; } }
    .progress-copy { display: grid; gap: 1px; min-width: 0; }
    .progress-copy strong, .progress-copy small { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .progress-copy strong { font-weight: 600; }
    .progress-stop { min-height: 22px; padding: 0 8px; }
    .progress-stop .verlato-icon { width: 12px; height: 12px; }
    .notice {
      display: grid;
      grid-template-columns: max-content minmax(0, 1fr) max-content;
      gap: 8px;
      align-items: start;
      padding: 6px 8px;
      border: 1px solid var(--v-line);
      border-radius: 3px;
      background: var(--v-raised);
      font-size: var(--v-small);
    }
    .notice > .verlato-icon { margin-top: 1px; color: var(--v-done); }
    .notice-body { display: grid; gap: 4px; min-width: 0; overflow-wrap: anywhere; }
    .notice-body strong { font-weight: 600; }
    .notice-actions { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 2px; }
    .notice .dismiss { width: 20px; min-width: 20px; height: 20px; min-height: 20px; }
    .notice.error {
      border-color: var(--v-error-border);
      background: var(--v-error-bg);
    }
    .notice.error > .verlato-icon { color: var(--v-danger); }
    .notice details { margin-top: 2px; }
    .notice details summary { font-size: var(--v-tiny); color: var(--v-muted); }

    /* ---- empty, loading and problem states ------------------------------ */
    .empty-state {
      display: grid;
      gap: 6px;
      justify-items: start;
      padding: 12px 0;
      color: var(--v-muted);
    }
    .empty-state strong { color: var(--v-fg); font-weight: 600; }
    .empty-state .verlato-icon { width: 20px; height: 20px; }
    .empty-state .actions { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 4px; }
    .loading { display: grid; gap: 10px; padding: 16px 0; }
    .loading p { color: var(--v-muted); }
    .skeleton { height: 10px; border-radius: 3px; background: var(--v-hover); animation: v-pulse 1.4s ease-in-out infinite; }
    .skeleton:nth-child(2) { width: 72%; }
    .skeleton:nth-child(3) { width: 88%; }
    .skeleton:nth-child(4) { width: 54%; }
    @keyframes v-pulse { 50% { opacity: .45; } }

    /* ---- welcome -------------------------------------------------------- */
    .welcome { display: grid; gap: 14px; padding-top: 8px; }
    .welcome h1 { font-size: calc(var(--vscode-font-size, 13px) + 5px); line-height: 1.25; font-weight: 600; letter-spacing: -.01em; text-wrap: balance; }
    .welcome > p { color: var(--v-muted); max-width: 62ch; }
    .brand-mark { width: 28px; height: 28px; }
    .brand-v-a { fill: var(--v-done); }
    .brand-v-b { fill: var(--v-info); }
    .brand-line { fill: none; stroke-width: 7; stroke-linecap: round; }
    .brand-line.add { stroke: var(--v-done); }
    .brand-line.same { stroke: var(--v-muted); }
    .brand-line.remove { stroke: var(--v-danger); }
    .example {
      display: grid;
      gap: 0;
      border: 1px solid var(--v-line);
      border-radius: 4px;
      overflow: hidden;
    }
    .example-caption { padding: 4px 8px; font-size: var(--v-tiny); color: var(--v-muted); border-bottom: 1px solid var(--v-line); }
    .example-commits { display: grid; gap: 2px; padding: 8px; font-family: var(--v-mono); font-size: var(--v-small); color: var(--v-muted); }
    .example-commits span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .example-commits b { font-weight: 400; color: var(--v-fg); opacity: .7; margin-right: 8px; }
    .example-note {
      position: relative;
      display: grid;
      gap: 4px;
      padding: 10px 8px 8px 11px;
      border-top: 1px solid var(--v-line);
      border-left: 3px solid var(--v-review);
      background: var(--v-raised);
    }
    .example-note::before {
      content: "";
      position: absolute;
      top: -6px;
      left: 14px;
      width: 10px;
      height: 10px;
      border-right: 1px solid var(--v-line);
      border-bottom: 1px solid var(--v-line);
      background: var(--v-bg);
      transform: rotate(45deg);
    }
    .example-note p { color: var(--v-fg); }
    .example-flag { display: flex; align-items: center; gap: 4px; color: var(--v-flag); font-size: var(--v-small); }
    .steps { display: grid; gap: 8px; padding: 0; list-style: none; counter-reset: step; }
    .steps li { display: grid; grid-template-columns: 20px minmax(0, 1fr); gap: 8px; counter-increment: step; color: var(--v-muted); }
    .steps li::before {
      content: counter(step);
      width: 20px;
      height: 20px;
      border: 1px solid var(--v-line);
      border-radius: 50%;
      color: var(--v-fg);
      font-size: var(--v-tiny);
      line-height: 18px;
      text-align: center;
    }
    .steps strong { color: var(--v-fg); font-weight: 600; }
    .quiet { color: var(--v-muted); font-size: var(--v-small); }

    /* ---- range ---------------------------------------------------------- */
    .range-form { display: grid; gap: 8px; }
    .range-row { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 8px; }
    @container (max-width: 240px) { .range-row { grid-template-columns: minmax(0, 1fr); } }
    .version-suggestion { display: flex; flex-wrap: wrap; align-items: baseline; gap: 4px; font-size: var(--v-tiny); color: var(--v-muted); }
    .range-panel { border-bottom: 1px solid var(--v-line); padding-bottom: 8px; }
    .range-panel > summary { min-height: 26px; }
    .range-panel > summary strong { font-size: calc(var(--vscode-font-size, 13px) + 2px); font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .range-panel > summary .range-text { flex: 1; }
    .range-panel > summary .summary-action { flex: none; color: var(--v-link); font-size: var(--v-small); }
    .range-panel[open] > summary .summary-action { visibility: hidden; }
    .range-panel > .range-form { padding-top: 8px; }

    /* ---- review: ledger, filters --------------------------------------- */
    .review { display: grid; gap: 10px; min-width: 0; }
    .ledger { display: grid; gap: 5px; }
    .ledger-bar { display: flex; gap: 2px; height: 8px; }
    .ledger-bar .seg {
      flex: 1 1 0;
      min-width: 2px;
      min-height: 0;
      height: 8px;
      padding: 0;
      border: 0;
      border-radius: 1px;
      background: var(--v-tone, var(--v-muted));
    }
    .ledger-bar .seg:first-child { border-radius: 4px 1px 1px 4px; }
    .ledger-bar .seg:last-child { border-radius: 1px 4px 4px 1px; }
    .ledger-bar .seg:only-child { border-radius: 4px; }
    .ledger-bar .seg:hover { filter: brightness(1.25); background: var(--v-tone, var(--v-muted)); }
    .seg.review, .item[data-group="review"] { --v-tone: var(--v-review); }
    .seg.done, .item[data-group="done"] { --v-tone: var(--v-done); }
    .seg.hidden, .item[data-group="hidden"] { --v-tone: color-mix(in srgb, var(--v-muted) 45%, transparent); }
    .ledger-text { font-size: var(--v-small); color: var(--v-muted); }
    .ledger-text strong { color: var(--v-fg); font-weight: 600; }
    .list-bar { display: flex; align-items: center; gap: 4px; min-width: 0; border-bottom: 1px solid var(--v-line); }
    .filters { display: flex; flex: 1; gap: 2px; min-width: 0; overflow-x: auto; scrollbar-width: none; }
    .filters button {
      flex: none;
      min-height: 28px;
      padding: 2px 8px;
      border: 0;
      border-bottom: 2px solid transparent;
      border-radius: 0;
      background: transparent;
      color: var(--v-muted);
    }
    .filters button:hover { color: var(--v-fg); background: transparent; }
    .filters button[aria-pressed="true"] { color: var(--v-fg); border-bottom-color: var(--v-tab-active); }
    .filters .count { margin-left: 2px; color: var(--v-muted); font-variant-numeric: tabular-nums; }
    .group { display: grid; gap: 0; }
    .group > h3 {
      display: flex;
      align-items: baseline;
      gap: 6px;
      padding: 2px 0 4px;
      font-size: var(--v-small);
      font-weight: 600;
      color: var(--v-heading);
    }
    .group > h3 .count { font-weight: 400; font-variant-numeric: tabular-nums; }

    /* ---- one change ----------------------------------------------------- */
    .item {
      position: relative;
      display: grid;
      gap: 6px;
      min-width: 0;
      padding: 10px 0 12px 11px;
      border-top: 1px solid var(--v-line);
    }
    .item::before {
      content: "";
      position: absolute;
      top: 10px;
      bottom: 12px;
      left: 0;
      width: 3px;
      border-radius: 2px;
      background: var(--v-tone, var(--v-muted));
    }
    .item.flash { animation: v-flash 1s ease-out; }
    @keyframes v-flash { from { background: var(--v-flash); } to { background: transparent; } }
    .item-head { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; min-width: 0; }
    .item-head .spacer { flex: 1; }
    .item-ref { color: var(--v-muted); font-size: var(--v-tiny); font-family: var(--v-mono); }
    .summary { color: var(--v-fg); font-size: calc(var(--vscode-font-size, 13px) + 1px); line-height: 1.4; overflow-wrap: anywhere; }
    .item.left-out .summary { color: var(--v-muted); text-decoration: line-through; text-decoration-color: color-mix(in srgb, var(--v-muted) 60%, transparent); }
    .item-title { color: var(--v-muted); font-size: var(--v-small); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .item-meta { display: flex; flex-wrap: wrap; gap: 2px 10px; color: var(--v-muted); font-size: var(--v-tiny); }
    .flag { display: flex; align-items: flex-start; gap: 5px; color: var(--v-fg); font-size: var(--v-small); }
    .flag .verlato-icon { margin-top: 1px; color: var(--v-flag); }
    .hidden-notice { color: var(--v-muted); font-size: var(--v-small); }
    .actions { display: flex; flex-wrap: wrap; align-items: center; gap: 4px; }
    .actions .spacer { flex: 1; }
    .editor { display: grid; gap: 6px; }
    .item:has(.editor) > .actions { display: none; }
    .editor-actions { display: flex; align-items: center; gap: 6px; }
    .editor-actions small { margin-left: auto; }
    .menu { position: relative; }
    .menu > summary { justify-content: center; }
    .menu > summary::before { display: none; }
    .menu-list {
      position: absolute;
      right: 0;
      z-index: 20;
      display: grid;
      min-width: 210px;
      margin-top: 2px;
      padding: 4px;
      border: 1px solid var(--v-menu-border);
      border-radius: 5px;
      color: var(--v-menu-fg);
      background: var(--v-menu-bg);
      box-shadow: 0 2px 8px var(--v-shadow);
    }
    .menu-list button {
      justify-content: flex-start;
      min-height: 24px;
      padding: 2px 8px;
      border: 0;
      border-radius: 3px;
      background: transparent;
      color: inherit;
      text-align: left;
      white-space: nowrap;
    }
    .menu-list button:hover, .menu-list button:focus-visible {
      color: var(--v-menu-active-fg);
      background: var(--v-menu-active-bg);
      outline: none;
    }
    .menu-list hr { width: 100%; margin: 4px 0; border: 0; border-top: 1px solid var(--v-menu-border); }

    /* ---- evidence inside a change -------------------------------------- */
    .semantic-evidence, .changeset-commits { font-size: var(--v-small); }
    .semantic-evidence > summary, .changeset-commits > summary { color: var(--v-fg); }
    .semantic-evidence[open], .changeset-commits[open] { padding-bottom: 2px; }
    .semantic-evidence > :not(summary), .changeset-commits > :not(summary) { margin: 6px 0 0 14px; }
    .semantic-counts { display: flex; flex-wrap: wrap; gap: 4px; }
    .semantic-count { padding: 0 6px; border: 1px solid var(--v-line); border-radius: 9px; font-size: var(--v-tiny); line-height: 16px; }
    .semantic-count.meaningful { border-color: color-mix(in srgb, var(--v-review) 60%, var(--v-line)); }
    .semantic-alert { display: flex; align-items: flex-start; gap: 5px; }
    .semantic-alert .verlato-icon { margin-top: 1px; color: var(--v-flag); }
    .semantic-symbols { display: flex; flex-wrap: wrap; align-items: baseline; gap: 4px; }
    .semantic-symbols > span { min-width: 64px; color: var(--v-muted); }
    .semantic-files, .semantic-engine, .changeset-reason { color: var(--v-muted); }
    .semantic-engine { display: block; }
    .changeset-commits.empty { color: var(--v-muted); }
    .changeset-commits ol { display: grid; gap: 4px; padding: 0; list-style: none; }
    .changeset-commits li { display: grid; grid-template-columns: max-content minmax(0, 1fr) max-content max-content; gap: 6px; align-items: start; }
    .commit-ref { min-height: 20px; padding: 0; border: 0; background: transparent; }
    .commit-ref:hover { background: transparent; }
    .commit-ref code { color: var(--v-link); }
    .commit-ref:hover code { text-decoration: underline; }
    .commit-message { display: grid; gap: 3px; min-width: 0; }
    .commit-message > span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .commit-message .derived-conventional { justify-self: start; color: var(--v-muted); }
    .changeset-commits li > small { line-height: 20px; white-space: nowrap; }
    .changeset-commits .menu > summary { width: 20px; min-width: 20px; height: 20px; min-height: 20px; }
    .conventional-draft { padding: 6px; border: 1px solid var(--v-line); border-radius: 3px; }
    .conventional-draft > summary { flex-wrap: wrap; }
    .conventional-draft > summary > span { color: var(--v-fg); font-family: var(--v-mono); white-space: normal; }
    .conventional-ai-request { margin-top: 4px; }
    .conventional-error { display: flex; gap: 5px; color: var(--v-danger); }

    /* ---- suggested wording --------------------------------------------- */
    .suggestion {
      display: grid;
      gap: 6px;
      padding: 8px;
      border: 1px solid color-mix(in srgb, var(--v-model) 55%, var(--v-line));
      border-radius: 4px;
      background: color-mix(in srgb, var(--v-model) 9%, transparent);
    }
    .suggestion-head { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; font-size: var(--v-small); }
    .suggestion-head strong { font-weight: 600; }
    .suggestion .name { color: var(--v-muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
    .variants { display: grid; gap: 4px; }
    .variant {
      display: grid;
      gap: 2px;
      justify-content: stretch;
      justify-items: start;
      width: 100%;
      padding: 6px 8px;
      border: 1px solid var(--v-line);
      background: var(--v-bg);
      color: var(--v-fg);
      font-size: var(--vscode-font-size, 13px);
      text-align: left;
    }
    .variant:hover { border-color: var(--v-focus); background: var(--v-bg); }
    .variant > span { min-width: 0; max-width: 100%; white-space: normal; overflow-wrap: anywhere; }
    .variant .use { color: var(--v-link); font-size: var(--v-tiny); }
    .suggestion-actions { display: flex; flex-wrap: wrap; align-items: center; gap: 4px; }
    .suggestion-actions .spacer { flex: 1; }
    .suggestion-details { font-size: var(--v-small); }
    .suggestion-details > :not(summary) { margin-top: 6px; }
    .suggestion-diagnostics { display: block; }
    .compare { display: grid; gap: 4px; }
    .compare div { display: grid; gap: 1px; }
    .compare strong { color: var(--v-muted); font-size: var(--v-tiny); font-weight: 400; }
    .evidence-row, .rejected-row { display: grid; gap: 1px; padding: 3px 0; }
    .evidence-row span, .rejected-row span { color: var(--v-muted); font-size: var(--v-tiny); }
    .suggestion-run { display: grid; gap: 4px; font-size: var(--v-small); }
    .suggestion-run-head { display: flex; align-items: center; gap: 6px; }
    .suggestion-run-head > span { flex: 1; min-width: 0; color: var(--v-muted); }
    .suggestion-run-head button { flex: none; min-height: 22px; padding: 0 8px; }
    .model-diagnostic { display: flex; align-items: flex-start; gap: 5px; color: var(--v-muted); font-size: var(--v-small); }
    .ai-run-details > small { display: block; margin-top: 4px; }

    /* ---- write bar ------------------------------------------------------ */
    .write-bar {
      position: sticky;
      bottom: 0;
      z-index: 4;
      display: grid;
      gap: 6px;
      padding: 8px 12px 10px;
      border-top: 1px solid var(--v-line);
      background: var(--v-bg);
    }
    .write-label { font-size: var(--v-small); color: var(--v-muted); }
    .write-label strong { color: var(--v-fg); font-weight: 600; }
    .write-buttons { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 6px; }
    .write-buttons button { min-height: 28px; }

    /* ---- wording and model --------------------------------------------- */
    .panel { border-top: 1px solid var(--v-line); padding-top: 8px; }
    .panel > summary { min-height: 22px; font-weight: 600; color: var(--v-heading); }
    body[data-theme="editor"] .panel > summary { color: var(--v-fg); }
    .panel > summary > span { flex: 1; text-align: right; font-size: var(--v-small); }
    .panel-body { display: grid; gap: 10px; padding: 8px 0 0 14px; }
    .setting-row { display: grid; grid-template-columns: minmax(0, 1fr) max-content; gap: 2px 8px; align-items: center; }
    .setting-row > div { display: grid; min-width: 0; }
    .setting-row > div > span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .setting-row small { overflow-wrap: anywhere; }
    .setting-row button { min-height: 22px; padding: 0 8px; }
    .segmented { display: flex; flex-wrap: wrap; gap: 4px; }
    .segmented button { min-height: 24px; padding: 0 8px; border-color: var(--v-line); background: transparent; color: var(--v-fg); }
    .segmented button:hover { background: var(--v-hover); }
    .segmented button.selected, .segmented button[aria-pressed="true"] {
      border-color: var(--v-focus);
      color: var(--v-selected-fg);
      background: var(--v-selected-bg);
    }
    .subpanel > summary { color: var(--v-muted); font-size: var(--v-small); }
    .subpanel > .panel-body { padding-left: 14px; }
    .doctor-result { display: grid; gap: 3px; padding: 8px; border: 1px solid var(--v-line); border-radius: 3px; font-size: var(--v-small); }
    .doctor-result > div:first-child { display: flex; gap: 8px; align-items: baseline; }
    .doctor-result > div:first-child span { color: var(--v-muted); }
    .doctor-result ul { padding-left: 16px; }
    .doctor-result.error, .doctor-result.failed { border-color: var(--v-danger); }

    /* ---- Releases view -------------------------------------------------- */
    .release-card { border-top: 1px solid var(--v-line); padding: 8px 0; }
    .release-card:first-of-type { border-top: 0; padding-top: 0; }
    .release-card > summary { flex-wrap: wrap; }
    .release-card > summary > strong { font-weight: 600; }
    .release-card > summary > small { flex-basis: 100%; margin-left: 14px; white-space: normal; }
    .release-card > :not(summary) { margin: 8px 0 0 14px; }
    .sub-panel { display: grid; gap: 4px; min-width: 0; }
    .sub-panel-title { display: flex; align-items: center; gap: 6px; color: var(--v-muted); font-size: var(--v-small); }
    .sub-panel-title small { font-variant-numeric: tabular-nums; }
    .release-note { max-height: 360px; }
    .release-note-list { display: grid; gap: 8px; }
    .release-note-list p { display: grid; gap: 1px; }
    .release-note-list strong { font-weight: 600; }
    .release-row { display: grid; gap: 2px; padding: 4px 0; }
    .release-row-main { display: grid; gap: 1px; }
    .source-row { display: grid; grid-template-columns: minmax(0, 1fr) max-content; gap: 6px; align-items: center; }
    .source-main {
      display: grid;
      justify-content: stretch;
      justify-items: start;
      gap: 0;
      min-width: 0;
      padding: 3px 6px;
      border: 0;
      background: transparent;
      color: var(--v-fg);
      text-align: left;
    }
    .source-main:hover { background: var(--v-hover); }
    .source-main span { font-family: var(--v-mono); font-size: var(--v-small); }
    .source-main small { max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .source-slot { min-height: 20px; padding: 0 6px; font-size: var(--v-tiny); }

    /* ---- Activity Log --------------------------------------------------- */
    .requests > summary { display: none; }
    .request { border-top: 1px solid var(--v-line); padding: 6px 0; }
    .request:first-of-type { border-top: 0; }
    .request > summary { min-height: 22px; }
    .request > :not(summary) { margin: 6px 0 0 14px; }
    .request-label { flex: 1; color: var(--v-fg) !important; font-family: var(--v-mono); font-size: var(--v-small); }
    .request-stop { min-height: 20px; padding: 0 6px; font-size: var(--v-tiny); }
    .command-panel code { display: block; padding: 4px 6px; color: var(--v-muted); white-space: pre-wrap; }
    .activity { display: grid; gap: 2px; padding: 0; list-style: none; font-size: var(--v-small); }
    .activity li { display: grid; grid-template-columns: max-content minmax(0, 1fr); gap: 8px; padding: 2px 0 2px 6px; border-left: 2px solid var(--v-line); }
    .activity li.model { border-left-color: var(--v-model); }
    .activity li.progress { border-left-color: var(--v-done); }
    .activity li.suggestion { gap: 8px; padding: 2px 0 2px 6px; border: 0; border-left: 2px solid var(--v-review); border-radius: 0; background: none; }
    .activity time { color: var(--v-muted); font-size: var(--v-tiny); font-variant-numeric: tabular-nums; line-height: 1.7; }
    .activity li > span { min-width: 0; overflow-wrap: anywhere; }
    .payload, .raw, .reasoning, .evidence, .rejected, .ai-item-details { font-size: var(--v-small); }
    .payload > summary, .raw > summary { color: var(--v-muted); }
    .stream-payload pre, .stream-scroll { max-height: 180px; }

    @media (prefers-reduced-motion: reduce) {
      *, *::before, *::after { animation: none !important; transition: none !important; }
    }
  `;
}
