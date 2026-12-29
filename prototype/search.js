(() => {
  const kinds = {note: 'Notes', source: 'Sources', conversation: 'Conversations', capture: 'Captures'};
  const labels = {note: 'Note', source: 'Source', conversation: 'Conversation', capture: 'Capture'};
  const filters = {sources: 'source', conversations: 'conversation'};
  const sessions = new Map();
  const visible = item => item && (item.kind !== 'capture' || item.delivered);
  const title = item => item.title || `Untitled ${labels[item.kind].toLowerCase()}`;
  const date = item => item.date && new Date(item.date).toLocaleDateString(undefined, {dateStyle: 'medium'});
  const fields = item => [title(item), item.body, item.source, item.location, item.ocr, item.url].filter(Boolean).map(String);
  const matchPattern = query => query ? new RegExp(query.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), 'gi') : null;
  const highlight = (text, pattern, esc) => {
    if (!pattern) return esc(text);
    let end = 0;
    let html = '';
    for (const match of text.matchAll(pattern)) {
      html += esc(text.slice(end, match.index)) + `<mark>${esc(match[0])}</mark>`;
      end = match.index + match[0].length;
    }
    return html + esc(text.slice(end));
  };

  window.search = (root, id = '') => {
    const S = window.S;
    const {esc, icon} = S;
    const getVisible = id => {
      const item = S.get(id);
      return visible(item) ? item : undefined;
    };
    const open = id => {
      const item = getVisible(id);
      if (item) S.go(item.kind === 'note' ? 'workspace' : 'search', item.id);
    };
    const details = item => {
      const meta = [item.source, item.location, date(item)].filter(Boolean).map(esc).join(' · ');
      return `<p class="sr-meta">${esc(labels[item.kind])}${meta ? ` · ${meta}` : ''}</p>
        ${item.body ? `<p class="sr-body">${esc(item.body)}</p>` : ''}
        ${S.media(item)}
        ${item.ocr ? `<details><summary>Recognized text</summary><p class="sr-body">${esc(item.ocr)}</p></details>` : ''}`;
    };

    if (id && !Object.hasOwn(filters, id)) {
      const item = getVisible(id);
      const linked = item && [...new Set(item.links || [])].map(getVisible).filter(other => other && other.id !== item.id);
      const backlinks = item && S.data.items.filter(other => visible(other) && other.id !== item.id && other.links?.includes(item.id));
      const rows = items => items.map(other => `<button type="button" data-context="${esc(other.id)}"><span>${esc(title(other))}</span><span class="sr-meta">${esc(labels[other.kind])}</span>${icon('chevron')}</button>`).join('');
      const groups = item && Object.entries(kinds).map(([kind, label]) => {
        const items = linked.filter(other => other.kind === kind);
        return items.length ? `<section class="sr-context"><h3>${label}</h3>${rows(items)}</section>` : '';
      }).join('');
      root.innerHTML = `<section class="sira-search sr-explorer"><article class="sr-page">
        <button type="button" data-back>${icon('back')} Back</button>
        ${item ? `<h1 tabindex="-1">${esc(title(item))}</h1>${details(item)}
          ${item.kind === 'note' ? `<button type="button" class="primary" data-open>Open in Notes ${icon('arrow')}</button>` : ''}
          <h2>Linked material</h2>${groups || '<p class="sr-empty">Nothing linked yet.</p>'}
          <section class="sr-context"><h3>Backlinks</h3>${rows(backlinks) || '<p class="sr-empty">Nothing links here yet.</p>'}</section>`
        : '<h1 tabindex="-1">Item unavailable</h1><p class="sr-empty">This item is no longer in the library.</p>'}
      </article></section>`;
      root.querySelector('[data-back]').onclick = () => S.back();
      if (item?.kind === 'note') root.querySelector('[data-open]').onclick = () => open(item.id);
      root.querySelectorAll('[data-context]').forEach(button => {
        button.onclick = () => open(button.dataset.context);
      });
      root.querySelector('h1').focus();
      return;
    }

    if (!sessions.has(id)) sessions.set(id, {query: '', kind: filters[id] || '', index: 0, scroll: 0});
    const state = sessions.get(id);
    root.innerHTML = `<section class="sira-search">
      <header class="sr-head"><h1>${kinds[filters[id]] || 'Search'}</h1>
        <div class="sr-input">${icon('search')}<input type="search" aria-label="Search the library" placeholder="Search your library…" value="${esc(state.query)}"></div>
        <div class="sr-filters" role="group" aria-label="Filter by kind">
          <button type="button" data-kind="">All</button>${Object.entries(kinds).map(([kind, label]) => `<button type="button" data-kind="${kind}">${label}</button>`).join('')}
        </div>
      </header>
      <div class="sr-scroll"><div class="sr-results"><p class="sr-count" role="status"></p><ul aria-label="Search results"></ul></div></div>
      <footer class="sr-keys"><span><kbd>↑</kbd> <kbd>↓</kbd> Navigate</span><span><kbd>Enter</kbd> Open</span><span><kbd>Space</kbd> Preview</span></footer>
      <dialog class="sr-preview" aria-labelledby="sr-preview-title"></dialog>
    </section>`;
    const input = root.querySelector('input');
    const list = root.querySelector('ul');
    const scroll = root.querySelector('.sr-scroll');
    const count = root.querySelector('.sr-count');
    const buttons = [...root.querySelectorAll('[data-kind]')];
    const dialog = root.querySelector('dialog');
    let results = [];

    function select(index, focus = false) {
      list.children[state.index]?.firstElementChild.removeAttribute('data-current');
      state.index = index;
      const button = list.children[index]?.firstElementChild;
      if (!button) return;
      button.setAttribute('data-current', '');
      if (focus) button.focus();
    }

    function render(reset = false) {
      const pattern = matchPattern(state.query.trim());
      results = S.data.items.filter(item => visible(item) && (!state.kind || item.kind === state.kind) &&
        (!pattern || fields(item).some(text => text.search(pattern) !== -1)));
      count.textContent = `${results.length} ${results.length === 1 ? 'result' : 'results'}`;
      list.innerHTML = results.map((item, index) => {
        const values = fields(item).slice(1);
        const match = pattern && values.find(text => text.search(pattern) !== -1);
        const text = (match || item.body || item.ocr || item.source || item.location || item.url || '').replace(/\s+/g, ' ');
        const at = match ? Math.max(0, text.search(pattern) - 45) : 0;
        const end = at + Math.max(180, (pattern ? state.query.trim().length : 0) + 70);
        const excerpt = `${at ? '…' : ''}${highlight(text.slice(at, end), pattern, esc)}${text.length > end ? '…' : ''}`;
        return `<li><button type="button" data-result="${index}">
          <span class="sr-result-line"><strong>${highlight(title(item), pattern, esc)}</strong><span class="sr-meta">${esc(labels[item.kind])}</span></span>
          ${excerpt ? `<span class="sr-excerpt">${excerpt}</span>` : ''}
        </button></li>`;
      }).join('');
      if (!results.length) count.textContent = state.query.trim() ? 'No matches. Try another search or filter.' : 'No items in this view.';
      buttons.forEach(button => button.setAttribute('aria-pressed', String(button.dataset.kind === state.kind)));
      select(reset ? 0 : Math.max(0, Math.min(state.index, results.length - 1)));
      if (reset) scroll.scrollTop = 0;
    }

    function preview(id) {
      const item = getVisible(id);
      if (!item) return;
      dialog.innerHTML = `<div class="sr-preview-head"><h2 id="sr-preview-title">${esc(title(item))}</h2><form method="dialog"><button type="submit" aria-label="Close preview">${icon('close')}</button></form></div>
        ${details(item)}<button type="button" class="primary" data-open>Open ${icon('arrow')}</button>`;
      dialog.querySelector('[data-open]').onclick = () => {
        dialog.close();
        open(id);
      };
      dialog.showModal();
    }

    input.addEventListener('input', () => {
      state.query = input.value;
      render(true);
    });
    buttons.forEach(button => {
      button.onclick = () => {
        state.kind = button.dataset.kind;
        render(true);
      };
    });
    list.addEventListener('click', event => {
      const button = event.target.closest('[data-result]');
      if (!button) return;
      select(Number(button.dataset.result));
      open(results[state.index].id);
    });
    list.addEventListener('focusin', event => {
      if (event.target.matches('[data-result]')) select(Number(event.target.dataset.result));
    });
    function keys(event) {
      if (!results.length || event.isComposing || event.altKey || event.metaKey || event.ctrlKey) return;
      const inInput = event.currentTarget === input;
      if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
        event.preventDefault();
        const next = inInput ? state.index : state.index + (event.key === 'ArrowDown' ? 1 : -1);
        if (next < 0) input.focus();
        else select(Math.min(results.length - 1, next), true);
      } else if (event.key === ' ' && !inInput) {
        event.preventDefault();
        if (!event.repeat) preview(results[state.index].id);
      } else if (event.key === 'Enter' && inInput) {
        event.preventDefault();
        open(results[state.index].id);
      }
    }
    input.addEventListener('keydown', keys);
    list.addEventListener('keydown', keys);
    render();
    scroll.scrollTop = state.scroll;
    const focus = state.focusResult && list.children[state.index]?.firstElementChild;
    (focus || input).focus({preventScroll: true});
    return () => {
      state.scroll = scroll.scrollTop;
      state.focusResult = list.contains(document.activeElement);
    };
  };
})();
