(() => {
  let lastNote;
  let listOpen;
  let contextOpen = false;
  let focusMode = false;

  window.workspace = (root, id) => {
    const S = window.S;
    const { esc, icon } = S;
    const notes = S.data.items.filter(item => item.kind === 'note' && !item.archived);
    function recent(a, b) { return (b.updated || b.date).localeCompare(a.updated || a.date); }
    const note = notes.find(item => item.id === id) || notes.find(item => item.id === lastNote) || notes.sort(recent)[0];
    lastNote = note?.id;
    const title = item => item.title.trim() || 'Untitled';
    const date = new Intl.DateTimeFormat('en', { month: 'short', day: 'numeric', year: 'numeric' });
    const label = kind => ({ note: 'Note', source: 'Source', capture: 'Capture', conversation: 'Conversation' })[kind];
    const visible = item => item && !item.archived && (item.kind !== 'capture' || item.delivered);
    let comparison;

    root.innerHTML = `<div class="ws">
      <header class="ws-bar" aria-label="Workspace controls">
        <button type="button" data-action="list" aria-controls="ws-notes">${icon('sidebar')} Notes</button>
        <span class="ws-save" role="status" aria-live="polite"></span>
        ${note ? `<button type="button" data-action="context" aria-controls="ws-context">${icon('info')} Context</button>
        <button type="button" data-action="focus" aria-pressed="false">Focus</button>` : ''}
      </header>
      <div class="ws-layout">
        <nav id="ws-notes" class="ws-notes" aria-label="Recent notes">
          <div class="ws-heading"><h2>Recent notes</h2><button type="button" data-action="new" aria-label="New note">${icon('plus')}</button></div>
          <div class="ws-list"></div>
        </nav>
        <section class="ws-editor" aria-label="Note editor">
          ${note ? `<div class="ws-page">
            <time datetime="${esc(note.date)}">${date.format(new Date(note.date))}</time>
            <textarea rows="1" class="ws-title" aria-label="Note title" placeholder="Untitled" spellcheck="true">\n${esc(note.title)}</textarea>
            <textarea class="ws-body" aria-label="Note body" placeholder="Start writing…">\n${esc(note.body)}</textarea>
          </div>` : `<div class="ws-page ws-empty"><h1>Notes</h1><p>Write a note to develop an idea or connect material from your library.</p><button type="button" class="primary" data-action="new">${icon('plus')} New note</button></div>`}
        </section>
        <aside id="ws-context" class="ws-context" aria-label="Note context" hidden></aside>
        <aside class="ws-compare" aria-label="Source comparison" hidden></aside>
      </div>
    </div>`;
    const panel = root.firstElementChild;
    const find = selector => panel.querySelector(selector);
    const list = find('.ws-list');
    const context = find('.ws-context');
    const compare = find('.ws-compare');
    const status = find('.ws-save');
    const action = name => find(`[data-action="${name}"]`);

    function layout() {
      const narrow = panel.clientWidth < 700;
      const showList = !focusMode && !comparison && (listOpen ?? !narrow);
      const showContext = Boolean(note && !focusMode && !comparison && contextOpen);
      find('.ws-notes').hidden = !showList;
      context.hidden = !showContext;
      compare.hidden = !comparison;
      action('list').setAttribute('aria-expanded', String(showList));
      action('context')?.setAttribute('aria-expanded', String(showContext));
      const focus = action('focus');
      if (focus) {
        focus.setAttribute('aria-pressed', String(focusMode));
        focus.textContent = focusMode ? 'Exit focus' : 'Focus';
      }
    }

    function renderList() {
      list.innerHTML = notes.sort(recent).map(item => `<button type="button" data-action="note" data-id="${esc(item.id)}"${item === note ? ' aria-current="page"' : ''}>
        <strong>${esc(title(item))}</strong><span>${esc(item.body.replace(/\s+/g, ' ').trim().slice(0, 110) || 'Empty note')}</span>
      </button>`).join('') || '<p>No notes yet.</p>';
    }

    function renderContext() {
      if (!note) return;
      const candidates = S.data.items.filter(item => item !== note && visible(item));
      const related = candidates.filter(item => note.links.includes(item.id) || item.links.includes(note.id));
      const available = candidates.filter(item => !related.includes(item)).sort((a, b) => title(a).localeCompare(title(b)));
      context.innerHTML = `<div class="ws-heading"><h2>Linked items</h2></div>
        ${related.length ? related.map(item => `<div class="ws-linked">
          <button type="button" class="ws-related" data-action="open" data-id="${esc(item.id)}"><span>${label(item.kind)}</span><strong>${esc(title(item))}</strong></button>
          <div class="ws-link-actions">
            ${item.kind === 'note' ? '' : `<button type="button" data-action="compare" data-id="${esc(item.id)}">Compare</button>`}
            <button type="button" data-action="unlink" data-id="${esc(item.id)}" aria-label="Remove link to ${esc(title(item))}">Remove</button>
          </div>
        </div>`).join('') : '<p>No linked items yet.</p>'}
        ${available.length ? `<form class="ws-link-form"><label for="ws-link-target">Link an item</label><select id="ws-link-target" required><option value="">Select an item…</option>${available.map(item => `<option value="${esc(item.id)}">${esc(title(item))} · ${label(item.kind)}</option>`).join('')}</select><button type="submit">${icon('plus')} Add link</button></form>` : ''}`;
    }

    function save() {
      const saved = S.save();
      status.textContent = saved ? 'Saved locally' : 'Could not save locally';
      status.classList.toggle('ws-error', !saved);
      return saved;
    }

    function edit(event) {
      const field = event.target;
      if (!note || !field.matches('.ws-title, .ws-body')) return;
      note[field.matches('.ws-title') ? 'title' : 'body'] = field.value;
      note.updated = new Date().toISOString();
      save();
      renderList();
    }

    function addLink(event) {
      if (!event.target.matches('.ws-link-form')) return;
      event.preventDefault();
      const item = S.get(find('#ws-link-target').value);
      if (!visible(item) || item === note || note.links.includes(item.id) || item.links.includes(note.id)) return;
      const prior = note.links;
      note.links = [...prior, item.id];
      if (!save()) { note.links = prior; return; }
      renderContext();
      [...context.querySelectorAll('.ws-related')].find(button => button.dataset.id === item.id)?.focus();
    }

    function open(item) {
      S.go(item.kind === 'note' ? 'workspace' : 'search', item.id);
    }

    function click(event) {
      const button = event.target.closest('button[data-action]');
      if (!button) return;
      const item = button.dataset.id ? S.get(button.dataset.id) : null;
      if (button.dataset.id && !visible(item)) return;
      switch (button.dataset.action) {
        case 'list':
          listOpen = find('.ws-notes').hidden;
          if (listOpen && panel.clientWidth < 700) contextOpen = false;
          focusMode = false;
          comparison = null;
          break;
        case 'context':
          contextOpen = context.hidden;
          if (contextOpen && panel.clientWidth < 700) listOpen = false;
          focusMode = false;
          comparison = null;
          break;
        case 'focus':
          focusMode = !focusMode;
          comparison = null;
          break;
        case 'note':
          if (panel.clientWidth < 700) listOpen = false;
          if (item) open(item);
          return;
        case 'open':
          if (item) open(item);
          return;
        case 'new': {
          const created = { id: S.id(), kind: 'note', title: '', body: '', source: '', location: '', date: new Date().toISOString(), links: [], media: [] };
          S.data.items.unshift(created);
          if (!save()) { S.data.items.shift(); return; }
          if (panel.clientWidth < 700) listOpen = false;
          S.go('workspace', created.id);
          root.querySelector('.ws-title')?.focus();
          return;
        }
        case 'unlink': {
          if (!item) return;
          const outgoing = note.links;
          const incoming = item.links;
          note.links = outgoing.filter(value => value !== item.id);
          item.links = incoming.filter(value => value !== note.id);
          if (!save()) { note.links = outgoing; item.links = incoming; return; }
          renderContext();
          (find('#ws-link-target') || action('context')).focus();
          return;
        }
        case 'compare':
          if (!item) return;
          comparison = item;
          compare.innerHTML = `<div class="ws-heading"><h2>Compare</h2><button type="button" data-action="close-compare" aria-label="Close comparison">${icon('close')}</button></div>
            <div class="ws-reference"><span>${label(item.kind)}${item.source ? ' · ' + esc(item.source) : ''}</span><h3>${esc(title(item))}</h3>
            ${S.media(item)}
            ${item.body ? `<p>${esc(item.body)}</p>` : ''}
            ${item.ocr && item.ocr !== item.body ? `<h4>Extracted text</h4><p>${esc(item.ocr)}</p>` : ''}
            <button type="button" data-action="open" data-id="${esc(item.id)}">${icon('arrow')} Open item</button></div>`;
          layout();
          action('close-compare').focus();
          return;
        case 'close-compare': {
          const previous = comparison;
          comparison = null;
          layout();
          const trigger = [...context.querySelectorAll('[data-action="compare"]')].find(el => el.dataset.id === previous.id);
          (context.hidden ? action('context') : trigger)?.focus();
          return;
        }
        default: return;
      }
      layout();
    }

    renderList();
    renderContext();
    layout();
    const observer = new ResizeObserver(layout);
    observer.observe(panel);
    panel.addEventListener('input', edit);
    panel.addEventListener('click', click);
    panel.addEventListener('submit', addLink);
    return () => observer.disconnect();
  };
})();
