window.review = function (root, id) {
  const { data, esc, icon } = S;
  let archived = Boolean(S.get(id)?.archived);
  let selected = id;
  const drafts = data.draft.review ||= {};
  const date = item => new Date(item.date).toLocaleDateString(undefined, { month: 'short', day: 'numeric' });
  const button = (action, label, glyph, className = '', disabled = false) => `<button type="button" data-action="${action}" class="${className}" ${disabled ? 'disabled' : ''}>${glyph ? icon(glyph) : ''}${label}</button>`;
  let current, captures, index;

  function render(focus) {
    captures = data.items.filter(item => item.kind === 'capture' && item.delivered && Boolean(item.archived) === archived);
    index = captures.findIndex(item => item.id === selected);
    if (index < 0) index = 0;
    current = captures[index];
    selected = current?.id;
    const draft = current && (drafts[selected] || { title: current.title || '', body: current.body || current.reviewedOcr || current.ocr || '' });
    const notes = data.items.filter(item => item.kind === 'note');
    root.innerHTML = `<section class="s-review" aria-label="Capture review">
      <header class="sr-header"><div><p class="sr-kicker">Mac library</p><h1>Inbox</h1></div>
        <div class="sr-tabs" aria-label="Inbox views"><button type="button" data-action="pending" aria-pressed="${!archived}">To review</button><button type="button" data-action="archived" aria-pressed="${archived}">Archive</button></div></header>
      <div class="sr-main"><nav class="sr-list" aria-label="Captures"><p class="sr-kicker">${captures.length} ${archived ? 'archived' : 'to review'}</p>${captures.map(item => `<button type="button" data-action="select" data-id="${esc(item.id)}" ${item === current ? 'aria-current="true"' : ''}><span>${esc(item.title || item.body?.slice(0, 60) || 'Untitled capture')}</span><small>${esc(date(item))}</small></button>`).join('')}</nav>
      ${!current ? `<p class="sr-empty">${archived ? 'No archived captures.' : 'You’re all caught up.'}</p>` : `<div class="sr-detail"><div class="sr-toolbar"><span>${index + 1} of ${captures.length}</span><div>${button('previous', 'Previous', '', '', index === 0)}${button('next', 'Next', 'arrow', '', index === captures.length - 1)}${archived ? button('restore', 'Restore', 'inbox') : button('skip', 'Skip', '', '', captures.length === 1) + button('archive', 'Archive', 'inbox')}</div></div>
      <div class="sr-panes"><article class="sr-original"><p class="sr-kicker">Original capture</p><h2>${esc(current.title || 'Untitled capture')}</h2><p class="sr-meta">${[current.source, current.location, date(current)].filter(Boolean).map(esc).join(' · ')}</p>${current.body ? `<p class="sr-text">${esc(current.body)}</p>` : ''}${S.media(current)}${current.ocr ? `<h3>Extracted text</h3><p class="sr-text">${esc(current.ocr)}</p>` : ''}</article>
      ${archived ? '' : `<form class="sr-editor"><p class="sr-kicker">New note</p><label>Title<input name="title" value="${esc(draft.title)}" placeholder="Untitled note"></label><label>Body<textarea name="body" rows="7" placeholder="Write a note…">${esc(draft.body)}</textarea></label><button class="primary" type="submit">${icon('plus')}Create linked note</button>
      <div class="sr-existing"><label>Existing note<select name="note" ${notes.length ? '' : 'disabled'}><option value="">${notes.length ? 'Choose a note' : 'No notes yet'}</option>${notes.map(note => `<option value="${esc(note.id)}" ${draft.note === note.id ? 'selected' : ''}>${esc(note.title || 'Untitled note')}</option>`).join('')}</select></label><div>${button('append', 'Append original', '', '', !draft.note)}${button('link', 'Link original', 'link', '', !draft.note)}</div></div></form>`}</div></div>`}</div></section>`;
    if (focus === 'select') root.querySelector('[aria-current="true"]')?.focus();
    else if (focus) root.querySelector(`[data-action="${focus}"]`)?.focus();
  }

  function move(offset, wrap = false) {
    const target = captures[wrap ? (index + offset + captures.length) % captures.length : index + offset];
    if (target) { selected = target.id; render('select'); }
  }

  function finish(message, note, append = false, creating = false) {
    const oldStatus = current.archived;
    const oldDraft = drafts[current.id];
    const oldLinks = note?.links;
    const oldBody = note?.body;
    if (note) {
      if (!note.links?.includes(current.id)) note.links = [...(note.links || []), current.id];
      if (append) note.body = [note.body, current.body || current.reviewedOcr || current.ocr || current.title].filter(Boolean).join('\n\n');
      if (creating) data.items.push(note);
      delete drafts[current.id];
    }
    current.archived = !archived;
    if (!S.save()) {
      current.archived = oldStatus;
      if (note) { note.links = oldLinks; note.body = oldBody; }
      if (creating) data.items.pop();
      if (oldDraft) drafts[current.id] = oldDraft;
      S.toast('Could not save. Your changes are still here.');
      return;
    }
    S.toast(message);
    if (creating) { S.go('workspace', note.id); return; }
    selected = (captures[index + 1] || captures[index - 1])?.id;
    render(captures.length > 1 ? 'select' : archived ? 'archived' : 'pending');
  }

  const events = new AbortController();
  const options = { signal: events.signal };
  root.addEventListener('click', event => {
    const control = event.target.closest('button[data-action]');
    if (!control || !control.closest('.s-review')) return;
    const action = control.dataset.action;
    if (action === 'pending' || action === 'archived') {
      archived = action === 'archived'; selected = undefined; render(action);
    } else if (action === 'select') { selected = control.dataset.id; render('select'); }
    else if (action === 'previous') move(-1);
    else if (action === 'next' || action === 'skip') move(1, action === 'skip');
    else if (action === 'archive' || action === 'restore') finish(action === 'archive' ? 'Capture archived' : 'Capture restored');
    else if (action === 'append' || action === 'link') {
      const note = S.get(root.querySelector('[name="note"]').value);
      if (note?.kind === 'note') finish(action === 'append' ? 'Original appended to note' : 'Original linked to note', note, action === 'append');
    }
  }, options);
  root.addEventListener('input', event => {
    const form = event.target.closest('.sr-editor');
    if (!form) return;
    const { title, body, note } = form.elements;
    drafts[selected] = { title: title.value, body: body.value, note: note.value };
    if (event.target === note) for (const button of form.querySelectorAll('.sr-existing button')) button.disabled = !note.value;
    if (!S.save()) S.toast('Draft could not be saved locally.');
  }, options);
  root.addEventListener('submit', event => {
    if (!event.target.matches('.sr-editor')) return;
    event.preventDefault();
    const { title, body } = event.target.elements;
    const heading = title.value.trim();
    if (!heading && !body.value.trim()) { title.focus(); S.toast('Enter a title or body first.'); return; }
    finish('Linked note created', { id: S.id(), kind: 'note', title: heading || 'Untitled note', body: body.value, source: '', location: '', date: new Date().toISOString(), links: [], media: [] }, false, true);
  }, options);
  document.addEventListener('keydown', event => {
    if (!current || event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey || event.target.closest('input, textarea, select, [contenteditable], audio, dialog')) return;
    if (!['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].includes(event.key)) return;
    if (!root.contains(event.target) && event.target !== document.body) return;
    event.preventDefault();
    move(event.key === 'ArrowLeft' || event.key === 'ArrowUp' ? -1 : 1);
  }, options);
  render();
  return () => events.abort();
};
