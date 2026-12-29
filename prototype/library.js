(() => {
  const storageKey = 'sira.prototype.reader';
  const kinds = { note: 'Note', source: 'Source', conversation: 'Conversation', capture: 'Capture' };
  const filters = { all: 'All', note: 'Notes', source: 'Sources', conversation: 'Conversations' };
  const sizes = [16, 19, 22, 25];
  const date = new Intl.DateTimeFormat('en', { month: 'short', day: 'numeric', year: 'numeric' });
  let saved;
  try { saved = JSON.parse(localStorage.getItem(storageKey)); } catch { /* Reading works without storage. */ }
  const positions = new Map(saved?.positions || []);
  let recent = saved?.recent || [];
  let size = sizes.includes(saved?.size) ? saved.size : 19;
  let query = '', filter = 'all', listTop = 0, returnFocus = '';

  function persist() {
    try { localStorage.setItem(storageKey, JSON.stringify({ positions: [...positions], recent, size })); } catch { /* Keep reader state in memory. */ }
  }

  function title(item) { return item.title || `Untitled ${kinds[item.kind].toLowerCase()}`; }
  function button(S, item, supporting = '') {
    return `<li><button type="button" class="lib-row" data-read="${S.esc(item.id)}">
      <span><strong>${S.esc(title(item))}</strong><small>${S.esc(supporting || kinds[item.kind])}</small></span>${S.icon('chevron')}
    </button></li>`;
  }

  window.library = function (root, id) {
    const S = window.S;
    const item = id && S.get(id);
    root.innerHTML = `<section class="sira-lib" aria-label="Library"></section>`;
    const view = root.firstElementChild;
    let cleanup = () => {};
    view.addEventListener('click', event => {
      const target = event.target.closest('button');
      if (!target) return;
      if (target.hasAttribute('data-read')) {
        if (!id) returnFocus = target.dataset.read;
        S.go('library', target.dataset.read);
      } else if (target.hasAttribute('data-back')) S.back();
      else if (target.hasAttribute('data-thought')) S.go('capture', item.id);
    });

    if (!id) {
      view.innerHTML = `<header class="lib-head"><div class="lib-heading"><h1>Library</h1><span class="lib-offline" title="Search does not require a connection">On this device</span></div>
        <label class="lib-search">${S.icon('search')}<input type="search" aria-label="Search library" placeholder="Search your library" value="${S.esc(query)}"></label>
        <div class="lib-filters" role="group" aria-label="Filter by item type">${Object.entries(filters).map(([key, label]) => `<button type="button" data-filter="${key}" aria-pressed="${key === filter}">${label}</button>`).join('')}</div>
      </header><div class="lib-scroll" role="region" aria-label="Library results" tabindex="0"><p class="lib-count sr-lib" role="status"></p><div class="lib-results"></div></div>`;
      const scroll = view.querySelector('.lib-scroll');
      const results = view.querySelector('.lib-results');
      const status = view.querySelector('.lib-count');
      const input = view.querySelector('input');
      const all = S.data.items.filter(entry => entry.kind !== 'capture' && !entry.archived);
      function render() {
        const terms = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
        const matches = all.filter(entry => {
          if (filter !== 'all' && entry.kind !== filter) return false;
          const haystack = [entry.title, entry.body, entry.source, entry.location, entry.ocr, entry.url].join(' ').toLowerCase();
          return terms.every(term => haystack.includes(term));
        }).sort((a, b) => (b.date || '').localeCompare(a.date || ''));
        const reading = !terms.length && filter === 'all'
          ? recent.map(S.get).filter(entry => entry && entry.kind !== 'capture' && !entry.archived).slice(0, 4)
          : [];
        const count = `${matches.length} ${matches.length === 1 ? 'item' : 'items'}`;
        status.textContent = count;
        results.innerHTML = `${reading.length ? `<h2>Recently read</h2><ul>${reading.map(entry => button(S, entry)).join('')}</ul>` : ''}
          <h2>${terms.length ? 'Search results' : filter === 'all' ? 'All items' : filters[filter]} <span>${count}</span></h2>
          ${matches.length ? `<ul>${matches.map(entry => button(S, entry, [kinds[entry.kind], entry.source].filter(Boolean).join(' · '))).join('')}</ul>`
            : `<p class="lib-empty">${terms.length ? 'No items match this search.' : 'No items of this type on this device.'}</p>`}`;
      }
      function refresh() { render(); scroll.scrollTop = 0; }
      input.addEventListener('input', () => { query = input.value; refresh(); });
      view.querySelector('.lib-filters').addEventListener('click', event => {
        const target = event.target.closest('[data-filter]');
        if (!target) return;
        view.querySelector('[aria-pressed="true"]').setAttribute('aria-pressed', 'false');
        target.setAttribute('aria-pressed', 'true');
        filter = target.dataset.filter;
        refresh();
      });
      render();
      scroll.scrollTop = listTop;
      if (returnFocus) {
        [...results.querySelectorAll('[data-read]')].find(target => target.dataset.read === returnFocus)?.focus({ preventScroll: true });
        returnFocus = '';
      }
      cleanup = () => { listTop = scroll.scrollTop; };
    } else if (!item) {
      view.innerHTML = `<header class="lib-reader-bar"><button type="button" data-back>${S.icon('back')} Back</button></header><p class="lib-empty">This item is not available on this device.</p>`;
    } else {
      if (item.kind !== 'capture') {
        recent = [item.id, ...recent.filter(key => key !== item.id)].slice(0, 12);
        persist();
      }
      const when = new Date(item.date);
      const firstLinks = (item.links || []).map(S.get).filter(Boolean);
      const source = firstLinks.find(entry => entry.kind === 'source') || (item.source && S.data.items.find(entry =>
        entry.kind === 'source' && (entry.id === item.source || entry.title?.toLowerCase() === item.source.toLowerCase())));
      const connected = Array.from(new Set([...firstLinks, ...S.data.items.filter(entry => entry.links?.includes(item.id))]))
        .filter(entry => entry.id !== item.id && entry.id !== source?.id);
      view.innerHTML = `<header class="lib-reader-bar"><button type="button" data-back>${S.icon('back')} Back</button>
        <div class="lib-size" role="group" aria-label="Text size"><button type="button" data-size="-1" aria-label="Decrease text size">A−</button><button type="button" data-size="1" aria-label="Increase text size">A+</button></div>
      </header><div class="lib-scroll" role="region" aria-label="Reader" tabindex="0"><article class="lib-article">
        <h1 tabindex="-1">${S.esc(title(item))}</h1>
        <p class="lib-meta">${[kinds[item.kind], Number.isNaN(+when) ? '' : date.format(when), item.location].filter(Boolean).map(S.esc).join(' · ')}</p>
        ${item.body ? `<div class="lib-prose">${item.body.trim().split(/\r?\n[\t ]*\r?\n/).map(paragraph => `<p>${S.esc(paragraph)}</p>`).join('')}</div>` : ''}
        ${S.media(item)}
        ${item.ocr ? `<h2>Extracted text</h2><div class="lib-prose"><p>${S.esc(item.ocr)}</p></div>` : ''}
        ${source && source.id !== item.id ? `<h2>Source</h2><ul>${button(S, source)}</ul>` : item.source ? `<h2>Source</h2><p class="lib-source">${S.esc(item.source)}</p>` : ''}
        ${connected.length ? `<h2>Connected items</h2><ul>${connected.map(entry => button(S, entry)).join('')}</ul>` : ''}
        <button class="lib-thought" type="button" data-thought>${S.icon('plus')} Capture linked thought</button>
      </article></div>`;
      const scroll = view.querySelector('.lib-scroll');
      const article = view.querySelector('.lib-article');
      const controls = [...view.querySelectorAll('[data-size]')];
      function applySize() {
        article.style.setProperty('--lib-size', `${size}px`);
        controls[0].disabled = size === sizes[0];
        controls[1].disabled = size === sizes[sizes.length - 1];
      }
      applySize();
      scroll.scrollTop = positions.get(id) || 0;
      article.querySelector('h1').focus({ preventScroll: true });
      for (const control of controls) control.addEventListener('click', () => {
        const before = scroll.scrollHeight - scroll.clientHeight;
        const fraction = before > 0 ? scroll.scrollTop / before : 0;
        size = sizes[sizes.indexOf(size) + Number(control.dataset.size)];
        applySize();
        scroll.scrollTop = fraction * (scroll.scrollHeight - scroll.clientHeight);
        if (control.disabled) controls.find(button => !button.disabled).focus();
        remember();
      });
      function remember() {
        if (scroll.scrollTop) positions.set(id, scroll.scrollTop);
        else positions.delete(id);
        persist();
      }
      window.addEventListener('pagehide', remember);
      cleanup = () => {
        remember();
        window.removeEventListener('pagehide', remember);
      };
    }
    return cleanup;
  };
})();
