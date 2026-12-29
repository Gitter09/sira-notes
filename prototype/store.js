(() => {
  const key = 'sira.prototype.v1';
  const ocr = 'A recursive resolver may reuse a cached answer while its time to live (TTL) remains positive. The TTL returned to the client is the time remaining, not a new lease. When an authoritative record changes, a resolver that cached the old address may continue to return it until that cached answer expires.';
  const spoken = 'Note to self: an address change does not empty every DNS cache. Ask a resolver for its remaining time to live before assuming it has the new address.';
  const entry = (kind, id, title, body, source, location, day, links, extra = {}) => ({
    id, kind, title, body, source, location, date: `2026-12-${day}T12:00:00Z`, links, media: [], ...extra,
  });
  const capture = (...args) => ({ ...entry('capture', ...args), delivered: true });
  const items = [
    entry('note', 'dns', 'DNS and caching', 'A DNS answer is a time-limited copy, not a fresh reading of the authoritative zone. When a recursive resolver already has the requested record, it can answer without repeating the lookup. The TTL it sends back reflects how much of the original lifetime is left.\n\nIf I change an A record now, some resolvers will still return the old address. Lowering the TTL immediately before the change does not shorten answers they already cached. Lower it a full previous TTL ahead of the change if I want more caches to pick up the shorter value.\n\nTo check my understanding: compare the authoritative answer with two recursive answers. Write down each address and the remaining TTL. A disagreement can be expected; the countdown tells me when to check again.', 'Networks field notes', 'Name resolution', '27', ['capture-page', 'capture-video', 'capture-voice', 'resolver', 'migration', 'dns-source', 'dns-chat']),
    entry('note', 'resolver', 'Trace a cold DNS lookup', 'On a cache miss, a recursive resolver can start from a root server. The root refers it to servers for the top-level domain, and a top-level server refers it to the domain’s authoritative servers. The final authoritative server can supply the answer. The client does not have to follow those referrals itself.\n\nThis is an idealized path. A resolver may already know a delegation, so a cold answer does not necessarily require a walk from the root. Draw each hop and label it answer or referral; that distinction matters more than memorizing the arrows.', 'Networks field notes', 'Name resolution', '26', ['dns', 'capture-video', 'dns-source']),
    entry('note', 'migration', 'Plan an address change', 'Suppose the current answer lives for one hour. Publish a lower TTL and wait at least that previous hour before switching addresses. Keep the old address serving the same content during the transition where possible; existing connections and application caches need not behave like DNS caches.\n\nDuring the change, sample the authoritative answer and multiple recursive resolvers. Record the observation time and TTL alongside each result. After the new endpoint is stable, restore a TTL that balances update speed against query load.', 'Networks field notes', 'Operations', '25', ['dns', 'capture-article', 'capture-question', 'dns-operations']),
    entry('note', 'negative', 'Cache the absence, too', 'NXDOMAIN means the queried name does not exist. A name can also exist without the record type I asked for; that is a different negative result. Both can be cached, so adding a missing record may not immediately change what a client sees.\n\nBefore changing anything else, check the exact name and type against the authoritative server. If it now has the expected record, compare a recursive answer and inspect its negative cache lifetime rather than treating the delay as proof the update failed.', 'Networks field notes', 'Name resolution', '24', ['dns', 'dns-operations', 'dns-chat']),
    entry('note', 'retrieval', 'Practice predicting before checking', 'Draw the resolver timeline from memory. At 09:00 it caches an address with a 300-second TTL. At 09:02 the authoritative server changes the address. Before looking back at the diagram, predict what that same resolver may return at 09:04 and what happens on an ordinary lookup after 09:05.\n\nI got the second answer right but missed the decision point: the update at 09:02 does not restart the resolver’s countdown. Revisit the problem tomorrow with another resolver that first queried at 09:03.', 'Learning notebook', 'Retrieval practice', '23', ['dns', 'capture-page', 'capture-question']),
    capture('capture-page', 'A resolver’s cached answer', 'Photographed this passage to keep the distinction between the record’s published TTL and the time left on a cached copy. The timeline is the part I want to revisit.', 'Networks: A Field Guide', 'Chapter 4 · p. 86', '27', ['dns', 'retrieval', 'dns-source'], { ocr, media: [{ type: 'photo', url: 'page.svg' }] }),
    capture('capture-video', 'Follow a lookup from the root', 'At 18:42, the root hands back a referral rather than the address. Compare the first lookup with the repeat lookup: the second trace can reuse the cached answer.', 'Networking study session', 'Video · 18:42', '26', ['resolver', 'dns']),
    capture('capture-voice', 'Why am I still seeing the old address?', spoken, 'Voice memo', 'Recorder', '25', ['dns', 'migration'], { media: [{ type: 'audio', url: 'sira:resolver-memo' }] }),
    capture('capture-article', 'Look up the rules for negative caching', 'The article distinguishes a name that does not exist from a record type that does not exist at a valid name. Useful context when a newly created record still fails to resolve.', 'RFC Editor', 'Article · §5', '24', ['negative', 'migration', 'dns-operations'], { url: 'https://www.rfc-editor.org/rfc/rfc2308#section-5' }),
    capture('capture-question', 'Can I make every resolver forget?', 'What would happen if I cut the TTL and changed the address in the same minute? Work through a resolver that picked up the old address five minutes before I did either.', 'Study notebook', 'Open question', '23', ['migration', 'retrieval', 'dns-chat']),
    entry('source', 'dns-source', 'Domain Names: Concepts and Facilities', 'Reference for recursive resolution, referrals and the role of cached copies. The resolver walkthrough uses §5 to distinguish what the client asks from the work the recursive server does.', 'RFC 1034', 'RFC Editor · §5', '22', ['dns', 'resolver', 'capture-page'], { url: 'https://www.rfc-editor.org/rfc/rfc1034#section-5' }),
    entry('source', 'dns-operations', 'Negative Caching of DNS Queries', 'Reference for why a lookup can report an earlier absence after a record has been added. Keep this separate from the lifetime of a cached positive answer.', 'RFC 2308', 'RFC Editor · §5', '22', ['negative', 'migration', 'capture-article'], { url: 'https://www.rfc-editor.org/rfc/rfc2308#section-5' }),
    entry('conversation', 'dns-chat', 'Reason through a stale DNS answer', 'Me: I changed the record ten minutes ago. Why does one device still reach the old address?\n\nAssistant: First compare the authoritative result with what the device’s recursive resolver returns. If the authoritative answer has changed and that resolver returns the old address with a positive remaining TTL, its answer can be an older cached copy. Another device may use a different resolver.\n\nMe: What should I write down?\n\nAssistant: Record the resolver, record type, returned address, remaining TTL, and observation time. Repeat after that TTL should have elapsed. If the resolver already returns the new address but the app still reaches the old endpoint, the next step is to check application caching or an existing connection.', 'Saved study conversation', 'Four messages', '21', ['dns', 'migration', 'negative', 'capture-question']),
  ];

  const esc = value => String(value ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
  const external = value => {
    try {
      const url = new URL(value);
      return ['http:', 'https:'].includes(url.protocol) && !url.username && !url.password ? url.href : '';
    } catch { return ''; }
  };
  const mediaURL = (type, value) => {
    if (type === 'photo' && value === 'page.svg') return value;
    if (typeof value !== 'string') return '';
    const data = type === 'photo'
      ? /^data:image\/(?:jpeg|png|gif|webp|avif|bmp|heic|heif);base64,[a-z0-9+/=]+$/i
      : /^data:audio\/[a-z0-9.+-]+(?:;codecs=[a-z0-9.+-]+)?;base64,[a-z0-9+/=]+$/i;
    return data.test(value) ? value : '';
  };
  let data = { items, draft: {}, online: true };
  let notice;
  const showError = message => {
    if (!notice) {
      notice = document.createElement('div');
      notice.setAttribute('role', 'alert');
      notice.style.cssText = 'position:fixed;z-index:9999;inset:auto 1rem 1rem;padding:.8rem 1rem;border:1px solid #8b4537;border-radius:8px;background:#fff6ee;color:#672f25;max-width:36rem;margin:auto';
    }
    notice.textContent = message;
    document.body.append(notice);
  };
  try {
    const saved = JSON.parse(localStorage.getItem(key));
    if (Array.isArray(saved?.items)) data = saved;
  } catch {
    document.addEventListener('DOMContentLoaded', () => showError('Saved data could not be read. The sample library is open.'), { once: true });
  }

  let sequence = 0;
  window.S = {
    data, esc,
    id: () => globalThis.crypto?.randomUUID?.() ?? `local-${Date.now().toString(36)}-${++sequence}-${Math.random().toString(36).slice(2)}`,
    get: id => window.S.data.items.find(item => item.id === id),
    save() {
      try {
        localStorage.setItem(key, JSON.stringify(window.S.data));
        notice?.remove();
        return true;
      } catch (error) {
        showError(error.name === 'QuotaExceededError'
          ? 'Storage is full. Changes were not saved. Remove a large attachment and try again before closing this page.'
          : 'Changes were not saved. Allow this page to use browser storage before closing it.');
        return false;
      }
    },
    media(item) {
      const title = esc(item?.title || 'Attachment');
      const clips = (item?.media ?? []).map(({ type, url }) => {
        if (type === 'audio' && url === 'sira:resolver-memo') return '<button type="button" data-sira-speak>Play voice memo</button>';
        const src = esc(mediaURL(type, url));
        if (!src) return '';
        if (type === 'photo') return `<button type="button" data-sira-zoom aria-label="Enlarge photo: ${title}" style="padding:0;display:block;max-width:100%"><img src="${src}" alt="${title}" style="display:block;max-width:100%;max-height:260px;object-fit:contain"></button>`;
        if (type === 'audio') return `<audio src="${src}" controls preload="none" aria-label="${title}" style="max-width:100%"></audio>`;
        return '';
      });
      const link = external(item?.url);
      if (link) clips.push(`<a href="${esc(link)}" target="_blank" rel="noopener noreferrer">Open original ↗</a>`);
      return clips.join('');
    },
  };

  document.addEventListener('click', event => {
    const button = event.target.closest?.('[data-sira-zoom], [data-sira-speak]');
    if (!button) return;
    if (button.hasAttribute('data-sira-speak')) {
      const synth = window.speechSynthesis;
      if (synth?.speaking) { synth.cancel(); return; }
      const voice = synth?.getVoices().find(v => v.localService && /^en\b/i.test(v.lang));
      if (!voice) {
        window.S.toast?.('No offline English voice is available. The transcript is in the capture.');
        return;
      }
      const utterance = new SpeechSynthesisUtterance(spoken);
      utterance.voice = voice;
      utterance.onstart = () => { button.textContent = 'Stop voice memo'; };
      utterance.onend = utterance.onerror = () => { button.textContent = 'Play voice memo'; };
      synth.speak(utterance);
      return;
    }
    const photo = button.querySelector('img');
    if (!photo) return;
    const dialog = document.createElement('dialog');
    dialog.setAttribute('aria-label', photo.alt || 'Enlarged photo');
    dialog.style.cssText = 'padding:12px;border:1px solid var(--line);border-radius:8px;background:var(--paper);color:var(--ink);max-width:calc(100vw - 24px);max-height:calc(100dvh - 24px)';
    const form = document.createElement('form');
    form.method = 'dialog';
    const close = document.createElement('button');
    close.textContent = 'Close photo';
    close.autofocus = true;
    form.append(close);
    const large = photo.cloneNode();
    large.style.cssText = 'display:block;margin:.5rem auto 0;max-width:min(76vw,750px);max-height:calc(100dvh - 100px);object-fit:contain';
    dialog.append(form, large);
    dialog.addEventListener('click', e => { if (e.target === dialog) dialog.close(); });
    dialog.addEventListener('close', () => dialog.remove(), { once: true });
    document.body.append(dialog);
    dialog.showModal();
  });
  window.speechSynthesis?.getVoices();
})();
