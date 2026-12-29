(() => {
  const S = window.S;
  const root = document.getElementById('screen');
  const sidebar = document.getElementById('shell-sidebar');
  const sidebarButton = document.querySelector('.shell-compact button');
  const settings = document.querySelector('.shell-dialog');
  const offline = settings.querySelector('input');
  const settingStatus = settings.querySelector('.shell-setting-status');
  const toast = document.querySelector('.shell-toast');
  const desktop = [
    ['workspace', '', 'book', 'Notes'], ['review', '', 'inbox', 'Inbox'], ['search', '', 'search', 'Search'],
    ['search', 'sources', 'link', 'Sources'], ['search', 'conversations', 'library', 'Conversations'],
  ];
  const mobile = [['inbox', '', 'inbox', 'Inbox'], ['capture', '', 'pen', 'Capture'], ['library', '', 'library', 'Library']];
  const macKeyboard = /Mac|iPhone|iPad/.test(navigator.platform);
  const shortcut = macKeyboard ? '⌘ K' : 'Ctrl K';
  const routes = new Map([...desktop.map(([route]) => [route, 'mac']), ...mobile.map(([route]) => [route, 'android'])]);
  const home = platform => platform === 'android' ? 'capture' : 'workspace';
  const initialPlatform = matchMedia('(max-width: 600px)').matches ? 'android' : 'mac';
  const icons = {
    search: '<circle cx="10.5" cy="10.5" r="5.5"/><path d="m15 15 4 4"/>',
    plus: '<path d="M12 5v14M5 12h14"/>',
    back: '<path d="m13 6-6 6 6 6M7 12h13"/>',
    close: '<path d="m6 6 12 12M18 6 6 18"/>',
    photo: '<rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="9" cy="9" r="1.5"/><path d="m4 17 5-4 3 2 4-5 5 5"/>',
    mic: '<rect x="9" y="3" width="6" height="12" rx="3"/><path d="M5 11v1a7 7 0 0 0 14 0v-1m-7 8v3m-3 0h6"/>',
    link: '<path d="M10 14l4-4m-6.3 6.3-1 1a3 3 0 0 1-4.2-4.2l4-4a3 3 0 0 1 4.2 0m2.6-1.4 1-1a3 3 0 1 1 4.2 4.2l-4 4a3 3 0 0 1-4.2 0" transform="translate(1)"/>',
    book: '<path d="M5 17V5a2 2 0 0 1 2-2h12v18H8a3 3 0 1 1 0-6h11M9 7h6"/>',
    more: '<circle cx="5" cy="12" r="1"/><circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/>',
    check: '<path d="m5 12 4 4L19 6"/>',
    edit: '<path d="M12 5H5v14h14v-7m-9 2 1-4 7-7 3 3-7 7z"/>',
    sidebar: '<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M9 5v14"/>',
    info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v5m0-8h.01"/>',
    arrow: '<path d="M5 12h14m-6-6 6 6-6 6"/>',
    inbox: '<path d="M3 13 6 5h12l3 8v6H3zm0 0h5l2 3h4l2-3h5"/>',
    pen: '<path d="m4 20 1-5L17 3l4 4L9 19zm10-14 4 4"/>',
    library: '<path d="M4 5h3v14H4zm6 0h3v14h-3zm6 1 3-1 4 13-3 1z"/>',
    settings: '<path d="M4 7h5m4 0h7M4 12h10m4 0h2M4 17h3m4 0h9"/><circle cx="11" cy="7" r="2"/><circle cx="16" cy="12" r="2"/><circle cx="9" cy="17" r="2"/>',
    trash: '<path d="M4 6h16M9 6V3h6v3M6 6l1 15h10l1-15m-8 4v7m4-7v7"/>',
    chevron: '<path d="m9 6 6 6-6 6"/>',
    play: '<path d="m8 5 12 7-12 7z"/>',
  };
  S.icon = name => `<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${Object.hasOwn(icons, name) ? icons[name] : ''}</svg>`;

  let timer, cleanup, current;
  S.toast = text => {
    toast.textContent = text;
    clearTimeout(timer);
    timer = setTimeout(() => { toast.textContent = ''; }, 3200);
  };
  function setSidebar(open) {
    sidebar.toggleAttribute('data-open', open);
    sidebarButton.setAttribute('aria-expanded', String(open));
  }
  function readRoute() {
    const [route, encoded = ''] = location.hash.slice(1).split('/');
    let id = '';
    try { id = decodeURIComponent(encoded); } catch { /* Malformed link: open the route itself. */ }
    return routes.has(route) ? {route, id} : {route: home(initialPlatform), id: ''};
  }
  function render(route, id, focus) {
    if (typeof cleanup === 'function') cleanup();
    current = {route, id};
    const platform = routes.get(route);
    document.body.dataset.platform = platform;
    setSidebar(false);
    document.querySelectorAll('button[data-platform]').forEach(button => {
      button.setAttribute('aria-pressed', String(button.dataset.platform === platform));
    });
    const sectionId = route === 'search' && (id === 'sources' || id === 'conversations') ? id : '';
    document.querySelectorAll('[data-route]').forEach(button => {
      if (button.dataset.route === route && button.dataset.id === sectionId) button.setAttribute('aria-current', 'page');
      else button.removeAttribute('aria-current');
    });
    root.replaceChildren();
    if (focus) root.focus({preventScroll: true});
    cleanup = window[route](root, id);
  }
  function writeRoute(route, id, replace = false) {
    const depth = history.state?.siraDepth ?? 0;
    const hash = `#${route}${id ? `/${encodeURIComponent(id)}` : ''}`;
    history[replace ? 'replaceState' : 'pushState']({siraDepth: depth + (replace ? 0 : 1)}, '', hash);
  }
  S.go = (route, id = '') => {
    if (!routes.has(route)) return;
    id = String(id);
    if (route !== current.route || id !== current.id) writeRoute(route, id);
    render(route, id, true);
  };
  S.back = () => {
    if (history.state?.siraDepth > 0) {
      history.back();
      return;
    }
    const route = home(routes.get(current.route));
    writeRoute(route, '', true);
    render(route, '', true);
  };
  function restoreRoute() {
    const {route, id} = readRoute();
    if (route !== current.route || id !== current.id) render(route, id, true);
  }
  window.addEventListener('popstate', restoreRoute);
  window.addEventListener('hashchange', restoreRoute);

  for (const [selector, entries] of [['.shell-desktop-nav', desktop], ['.shell-mobile-nav', mobile]]) {
    document.querySelector(selector).innerHTML = entries.map(([route, id, icon, label]) =>
      `<button type="button" data-route="${route}" data-id="${id}"${label === 'Search' ? ' aria-keyshortcuts="Meta+K Control+K"' : ''}>${S.icon(icon)}<span>${label}</span>${label === 'Search' ? `<kbd aria-hidden="true">${shortcut}</kbd>` : ''}</button>`).join('');
  }
  document.querySelectorAll('[data-route]').forEach(button => {
    button.addEventListener('click', () => S.go(button.dataset.route, button.dataset.id));
  });
  document.querySelectorAll('button[data-platform]').forEach(button => {
    button.addEventListener('click', () => {
      const platform = button.dataset.platform;
      if (platform !== routes.get(current.route)) S.go(home(platform));
    });
  });
  const newNote = document.querySelector('[data-new-note]');
  newNote.insertAdjacentHTML('afterbegin', S.icon('plus'));
  newNote.addEventListener('click', () => {
    const note = {id: S.id(), kind: 'note', title: '', body: '', source: '', location: '', date: new Date().toISOString(), links: [], media: []};
    S.data.items.unshift(note);
    if (!S.save()) {
      S.data.items.shift();
      S.toast('Could not create the note. Browser storage is unavailable or full.');
      return;
    }
    S.go('workspace', note.id);
  });
  sidebarButton.insertAdjacentHTML('afterbegin', S.icon('sidebar'));
  sidebarButton.addEventListener('click', () => setSidebar(!sidebar.hasAttribute('data-open')));
  document.addEventListener('pointerdown', event => {
    if (!sidebar.contains(event.target) && !sidebarButton.contains(event.target)) setSidebar(false);
  });
  document.addEventListener('keydown', event => {
    if (event.key === 'Escape' && sidebar.hasAttribute('data-open')) {
      setSidebar(false);
      sidebarButton.focus();
    }
    if (!event.altKey && (event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k' && !document.querySelector('dialog[open]')) {
      event.preventDefault();
      if (current.route !== 'search' || current.id) S.go('search');
      root.querySelector('input')?.focus();
    }
  });
  const openSettings = document.querySelector('.shell-settings');
  openSettings.insertAdjacentHTML('afterbegin', S.icon('settings'));
  settings.querySelector('[aria-label="Close settings"]').innerHTML = S.icon('close');
  openSettings.addEventListener('click', () => {
    offline.checked = !S.data.online;
    settingStatus.textContent = '';
    settings.showModal();
  });
  offline.addEventListener('change', () => {
    const prior = S.data.online;
    const online = !offline.checked;
    const pending = online ? S.data.items.filter(item => item.kind === 'capture' && !item.delivered) : [];
    const delivery = pending.map(item => item.delivered);
    S.data.online = online;
    pending.forEach(item => { item.delivered = true; });
    if (!S.save()) {
      S.data.online = prior;
      pending.forEach((item, i) => {
        if (delivery[i] === undefined) delete item.delivered;
        else item.delivered = delivery[i];
      });
      offline.checked = !prior;
      settingStatus.textContent = 'Could not save settings. Browser storage is unavailable or full.';
      return;
    }
    render(current.route, current.id, false);
    settingStatus.textContent = online
      ? (pending.length ? `${pending.length} pending ${pending.length === 1 ? 'capture' : 'captures'} marked delivered.` : 'Online simulation enabled.')
      : 'Offline simulation enabled.';
  });

  const {route, id} = readRoute();
  writeRoute(route, id, true);
  render(route, id, false);
})();
