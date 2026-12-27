/**
 * The script that runs inside the Release Notes webview. It expects `vscode` (the webview API)
 * and `getStoredState()` (from the scroll-state script) to be defined before it.
 *
 * Everything the view does goes through one click handler: a button's `data-action` names a
 * message for the extension, or a purely local behaviour (filters, menus, inline editing).
 */
export function controlScript(): string {
  return `
    const base = document.getElementById('base');
    const head = document.getElementById('head');
    const version = document.getElementById('version');
    const MODEL_ACTIONS = ['suggestAll', 'suggest', 'generateConventionalCommit', 'inferConventionalCommit', 'inferAllConventionalCommits', 'regenerateSuggestion', 'regenerateAll'];
    // data-action -> message type, for actions that carry no payload.
    const PLAIN = {
      scan: 'scan', suggestAll: 'suggestAll', preview: 'preview', refresh: 'refresh',
      clearWorkingState: 'clearWorkingState', clearSuggestionCache: 'clearSuggestionCache',
      openSources: 'openSources', openReleases: 'openReleases', cancel: 'cancel', changeModel: 'changeModel',
      diagnoseOllama: 'diagnoseOllama', warmupOllama: 'warmupOllama', startMcpServer: 'startMcpServer',
      togglePromptPayloads: 'togglePromptPayloads', toggleReasoningPayloads: 'toggleReasoningPayloads',
      togglePayloadRedaction: 'togglePayloadRedaction', inferAllConventionalCommits: 'inferAllConventionalCommits',
      regenerateAll: 'regenerateAll', dismissNotice: 'dismissNotice', addFragment: 'addFragment',
    };
    // data-action -> message type, for actions on one draft item.
    const ITEM = {
      prompt: 'prompt', suggest: 'suggest', skipSuggestion: 'skipSuggestion', regenerateSuggestion: 'regenerateSuggestion',
      feedbackPositive: 'feedbackPositive', feedbackNegative: 'feedbackNegative', resetSummary: 'resetSummary',
      addFragmentFor: 'addFragment',
    };
    const STATUS = { ready: 'ready', accept: 'accepted', hide: 'hidden', unhide: 'needs-review', needsReview: 'needs-review' };

    function syncRange() {
      if (!base || !head || !version) return;
      vscode.postMessage({ type: 'setRange', base: base.value, head: head.value, version: version.value });
    }
    [base, head, version].forEach((input) => {
      if (!input) return;
      input.addEventListener('input', syncRange);
      input.addEventListener('change', syncRange);
    });
    if (version) {
      version.addEventListener('keydown', (event) => {
        if (event.key === 'Enter') { event.preventDefault(); syncRange(); vscode.postMessage({ type: 'scan' }); }
      });
    }

    function itemElement(itemId) {
      return Array.from(document.querySelectorAll('.item')).find((item) => item.dataset.itemId === itemId);
    }

    function applyFilter(filter) {
      const known = Array.from(document.querySelectorAll('.filters button')).some((button) => button.dataset.filter === filter);
      const active = known ? filter : 'all';
      document.body.dataset.filter = active;
      document.querySelectorAll('.filters button').forEach((button) => {
        button.setAttribute('aria-pressed', String(button.dataset.filter === active));
      });
      let shown = 0;
      document.querySelectorAll('.item').forEach((item) => {
        const visible = active === 'all' || item.dataset.group === active;
        item.hidden = !visible;
        if (visible) shown += 1;
      });
      document.querySelectorAll('.group').forEach((group) => {
        group.hidden = !group.querySelector('.item:not([hidden])');
      });
      const empty = document.getElementById('filter-empty');
      if (empty) {
        empty.hidden = shown > 0 || !document.querySelector('.item');
        const finished = active === 'review';
        empty.querySelector('strong').textContent = finished ? 'Nothing left to review' : 'Nothing here';
        empty.querySelector('span').textContent = finished
          ? 'Write the notes to a file when you are ready.'
          : 'No change in this draft matches that filter.';
      }
      vscode.setState({ ...getStoredState(), releaseFilter: active });
    }

    function closeMenus(except) {
      document.querySelectorAll('details.menu[open]').forEach((menu) => { if (menu !== except) menu.open = false; });
    }

    function rememberEdit(editing) {
      const state = { ...getStoredState() };
      if (editing) state.editing = editing; else delete state.editing;
      vscode.setState(state);
    }

    function stopEdit(article) {
      const editor = article.querySelector('.editor');
      if (editor) editor.remove();
      const summary = article.querySelector('.summary');
      if (summary) summary.hidden = false;
      rememberEdit(undefined);
    }

    function startEdit(itemId, text) {
      const article = itemElement(itemId);
      const summary = article && article.querySelector('.summary');
      if (!article || !summary || article.querySelector('.editor')) return;
      const editor = document.createElement('div');
      editor.className = 'editor';
      const area = document.createElement('textarea');
      area.value = text === undefined ? (summary.dataset.text || summary.textContent) : text;
      area.rows = Math.min(8, Math.max(2, Math.ceil(area.value.length / 44)));
      area.setAttribute('aria-label', 'Release note wording');
      const actions = document.createElement('div');
      actions.className = 'editor-actions';
      const save = document.createElement('button');
      save.className = 'primary';
      save.dataset.action = 'saveEdit';
      save.dataset.item = itemId;
      save.textContent = 'Save';
      const cancel = document.createElement('button');
      cancel.className = 'ghost';
      cancel.dataset.action = 'cancelEdit';
      cancel.dataset.item = itemId;
      cancel.textContent = 'Cancel';
      const hint = document.createElement('small');
      hint.textContent = 'Ctrl+Enter saves, Esc cancels';
      actions.append(save, cancel, hint);
      editor.append(area, actions);
      summary.hidden = true;
      summary.after(editor);
      area.addEventListener('input', () => rememberEdit({ itemId, text: area.value }));
      area.addEventListener('keydown', (event) => {
        if (event.key === 'Escape') { event.preventDefault(); stopEdit(article); }
        if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) { event.preventDefault(); save.click(); }
      });
      rememberEdit({ itemId, text: area.value });
      area.focus();
      area.setSelectionRange(area.value.length, area.value.length);
    }

    document.addEventListener('click', (event) => {
      const menu = event.target.closest('details.menu');
      closeMenus(menu);
      const button = event.target.closest('button');
      if (!button) return;
      if (menu && button.closest('.menu-list')) menu.open = false;
      const action = button.dataset.action;
      const command = button.dataset.command;
      if (command) {
        vscode.postMessage({ type: 'runCommand', command, query: button.dataset.query });
        return;
      }
      if (!action) return;
      if (document.body.dataset.modelBusy === 'true' && MODEL_ACTIONS.includes(action)) return;
      const itemId = button.dataset.item;

      if (action === 'filterItems') { applyFilter(button.dataset.filter || 'all'); return; }
      if (action === 'jumpToItem') {
        const target = itemElement(itemId);
        if (target && target.hidden) applyFilter('all');
        if (target) {
          target.scrollIntoView({ block: 'start', behavior: 'smooth' });
          target.classList.remove('flash');
          void target.offsetWidth;
          target.classList.add('flash');
        }
        return;
      }
      if (action === 'edit') { startEdit(itemId); return; }
      if (action === 'cancelEdit') { const article = itemElement(itemId); if (article) stopEdit(article); return; }
      if (action === 'saveEdit') {
        const article = itemElement(itemId);
        const area = article && article.querySelector('.editor textarea');
        const text = area ? area.value.trim() : '';
        if (!text) { if (area) area.focus(); return; }
        rememberEdit(undefined);
        vscode.postMessage({ type: 'editSummary', itemId, text });
        return;
      }
      if (action === 'useVersion') {
        if (version) version.value = button.dataset.version || version.value;
        syncRange();
        vscode.postMessage({ type: 'render' });
        return;
      }
      if (action === 'copyText') {
        const block = button.closest('details')?.querySelector('pre');
        vscode.postMessage({ type: 'copyText', text: block?.textContent || '', label: button.dataset.copyLabel || 'payload' });
        return;
      }

      syncRange();
      if (PLAIN[action]) vscode.postMessage({ type: PLAIN[action] });
      else if (STATUS[action]) vscode.postMessage({ type: 'mark', itemId, status: STATUS[action] });
      else if (ITEM[action]) vscode.postMessage({ type: ITEM[action], itemId });
      else if (action === 'cancelRequest') vscode.postMessage({ type: 'cancelRequest', requestId: Number(button.dataset.request) });
      else if (action === 'setTone') vscode.postMessage({ type: 'setTone', tone: button.dataset.tone });
      else if (action === 'applyChangelog') vscode.postMessage({ type: 'apply', target: 'changelog' });
      else if (action === 'applyRelease') vscode.postMessage({ type: 'apply', target: 'github-release' });
      else if (action === 'useBase') vscode.postMessage({ type: 'useRef', ref: button.dataset.ref, slot: 'base' });
      else if (action === 'useHead') vscode.postMessage({ type: 'useRef', ref: button.dataset.ref, slot: 'head' });
      else if (action === 'openCommit') vscode.postMessage({ type: 'openCommit', sha: button.dataset.sha });
      else if (action === 'openFile') vscode.postMessage({ type: 'openFile', path: button.dataset.path });
      else if (action === 'removeFragment') vscode.postMessage({ type: 'removeFragment', path: button.dataset.path });
      else if (action === 'generateConventionalCommit' || action === 'inferConventionalCommit') vscode.postMessage({ type: 'inferConventionalCommit', sha: button.dataset.sha });
      else if (action === 'applySuggestion') vscode.postMessage({ type: 'applySuggestion', itemId, suggestionIndex: Number(button.dataset.index) });
    });

    document.addEventListener('keydown', (event) => {
      if (event.key === 'Escape') closeMenus();
    });

    const stored = getStoredState();
    applyFilter(stored.releaseFilter || 'all');
    if (stored.editing && stored.editing.itemId) {
      if (itemElement(stored.editing.itemId)) startEdit(stored.editing.itemId, stored.editing.text);
      else rememberEdit(undefined);
    }
  `;
}
