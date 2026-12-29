(() => {
  const shortDate = new Intl.DateTimeFormat(undefined, { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' });
  const longDate = new Intl.DateTimeFormat(undefined, { dateStyle: 'long', timeStyle: 'short' });

  window.inbox = function (root, id) {
    const { data, esc, icon } = window.S;
    const item = id ? S.get(id) : null;
    const page = document.createElement('div');
    page.className = 'phone-inbox';
    root.replaceChildren(page);

    function timestamp(entry, format) {
      const date = new Date(entry.date);
      return `<time datetime="${esc(entry.date)}">${esc(format.format(date))}</time>`;
    }

    if (!item || item.kind !== 'capture') {
      const captures = data.items.filter(entry => entry.kind === 'capture')
        .sort((a, b) => new Date(b.date) - new Date(a.date));
      page.innerHTML = `<header class="pi-head"><h1>Inbox</h1><p>Recent captures</p></header>
        ${captures.length ? `<ul class="pi-list">${captures.map(entry => {
          const photo = entry.media?.find(media => media.type === 'photo' && /^(?:data:image\/|blob:|https?:\/\/|(?!(?:[a-z][a-z\d+.-]*:|\/\/)))/i.test(media.url));
          const glyph = photo ? '' : entry.media?.some(media => media.type === 'audio') ? 'mic' : entry.url ? 'link' : 'pen';
          return `<li><button type="button" class="pi-row" data-entry="${esc(entry.id)}">
            <span class="pi-thumb" aria-hidden="true">${photo ? `<img src="${esc(photo.url)}" alt="" loading="lazy">` : icon(glyph)}</span>
            <span class="pi-row-copy"><strong>${esc(entry.title || 'Untitled capture')}</strong>
              <span class="pi-meta">${timestamp(entry, shortDate)}${!entry.delivered ? '<span class="pi-pending">Pending delivery</span>' : ''}</span>
            </span><span class="pi-chevron" aria-hidden="true">${icon('chevron')}</span>
          </button></li>`;
        }).join('')}</ul>` : `<section class="pi-section pi-empty"><h2>No captures yet</h2>
          <p>Save a thought, photo, voice note, or link to find it here later.</p>
          <button type="button" class="primary" data-capture>${icon('plus')} New capture</button></section>`}`;
      page.addEventListener('click', event => {
        const entry = event.target.closest('[data-entry]');
        if (entry) S.go('inbox', entry.dataset.entry);
        else if (event.target.closest('[data-capture]')) S.go('capture');
      });
      return;
    }

    const reviewed = item.reviewedOcr !== undefined;
    page.innerHTML = `<header class="pi-head pi-detail-head">
      <button type="button" class="pi-back">${icon('back')} Inbox</button>
      <h1 tabindex="-1">${esc(item.title || 'Untitled capture')}</h1>
      <div class="pi-meta">${timestamp(item, longDate)}<span class="${item.delivered ? '' : 'pi-pending'}">${item.delivered ? 'Delivered to Mac' : 'Pending delivery'}</span></div>
      ${!item.delivered ? '<p>Saved on this phone and waiting to reach your Mac.</p>' : ''}
      </header>
      ${item.media?.length || item.url ? `<section class="pi-section pi-media" aria-label="Captured media">${S.media(item)}</section>` : ''}
      ${item.source || item.location ? `<dl class="pi-section pi-context">
        ${item.source ? `<div><dt>Source</dt><dd>${esc(item.source)}</dd></div>` : ''}
        ${item.location ? `<div><dt>Location</dt><dd>${esc(item.location)}</dd></div>` : ''}
      </dl>` : ''}
      <section class="pi-section"><h2>My thought</h2>${item.body ? `<p class="pi-prose">${esc(item.body)}</p>` : '<p>No thought was added to this capture.</p>'}</section>
      ${item.ocr ? `<section class="pi-section"><h2>Recognized text</h2>
        <p class="pi-prose">${esc((item.reviewedOcr ?? item.ocr) || 'No text in the reviewed copy.')}</p>
        ${reviewed ? `<details><summary>Original recognized text</summary><p class="pi-prose">${esc(item.ocr)}</p></details>` : ''}
        <button type="button" class="pi-review">${icon('edit')} ${reviewed ? 'Edit reviewed text' : 'Review text'}</button>
        <form class="pi-ocr" hidden><label for="pi-reviewed">Reviewed text</label>
          <textarea id="pi-reviewed" rows="5">\n${esc(item.reviewedOcr ?? item.ocr)}</textarea>
          <p>Your edits won’t change the original recognized text.</p>
          <div class="pi-actions"><button class="primary" type="submit">Save text</button><button type="button" data-cancel>Cancel</button></div>
        </form></section>` : ''}
      <footer class="pi-section"><button type="button" class="primary pi-linked">${icon('plus')} Capture a linked thought</button></footer>`;
    page.querySelector('h1').focus();
    page.querySelector('.pi-back').onclick = () => S.back();
    page.querySelector('.pi-linked').onclick = () => S.go('capture', item.id);
    const form = page.querySelector('.pi-ocr');
    if (form) {
      const field = form.querySelector('textarea');
      const review = page.querySelector('.pi-review');
      review.onclick = () => {
        form.hidden = false;
        review.hidden = true;
        field.focus();
      };
      form.querySelector('[data-cancel]').onclick = () => {
        form.reset();
        form.hidden = true;
        review.hidden = false;
        review.focus();
      };
      form.onsubmit = event => {
        event.preventDefault();
        const previous = item.reviewedOcr;
        item.reviewedOcr = field.value.trim();
        if (!S.save()) {
          if (previous === undefined) delete item.reviewedOcr;
          else item.reviewedOcr = previous;
          S.toast('Could not save the reviewed text. Your edits are still here.');
          return;
        }
        S.toast('Reviewed text saved');
        const position = page.scrollTop;
        window.inbox(root, id);
        root.querySelector('.pi-review').focus({ preventScroll: true });
        root.firstElementChild.scrollTop = position;
      };
    }
  };
})();
