window.capture = function capture(root, linkedId) {
  const { data, esc, icon } = S;
  const draft = data.draft;
  draft.media ??= [];
  let active = true, busy = false, stream, recorder, recordLimit;
  let panel = '';
  const tool = (name, text, label) => `<button type="button" data-tool="${name}" aria-label="${label}" title="${label}"><span class="capture-tool-icon" aria-hidden="true">${icon(name)}</span>${text}</button>`;
  root.innerHTML = `<section class="capture-page" aria-label="Capture a thought">
    <div class="capture-scroll"><div class="capture-sheet">
      <h1>Capture</h1>
      <textarea class="capture-thought" aria-label="Thought" placeholder="What's on your mind?"></textarea>
      <div class="capture-context"></div>
      <div class="capture-media"></div>
      <div class="capture-fields" hidden></div>
    </div></div>
    <div class="capture-footer">
      <p class="capture-error" role="status" hidden></p>
      <div class="capture-actions">
        <div class="capture-tools" role="group" aria-label="Capture tools">
          ${tool('photo', 'Photo', 'Add photo')}${tool('mic', 'Audio', 'Record audio')}${tool('link', 'Link', 'Add or edit link')}${tool('book', 'Book', 'Add or edit book context')}
        </div>
        <button type="button" class="primary capture-save">Save</button>
      </div>
    </div>
    <input type="file" accept="image/*" hidden>
  </section>`;
  const page = root.firstElementChild;
  const select = (selector) => page.querySelector(selector);
  const thought = select('.capture-thought');
  const fields = select('.capture-fields');
  const error = select('.capture-error');
  const mic = select('[data-tool="mic"]');
  const micIcon = mic.querySelector('.capture-tool-icon');
  const photo = select('[data-tool="photo"]');
  const save = select('.capture-save');
  const picker = select('[type="file"]');
  thought.value = draft.body || '';

  function status(text = '') {
    if (!active) return;
    error.hidden = !text;
    error.textContent = text;
  }
  function persist() {
    const saved = S.save();
    status(saved ? '' : 'Draft could not be stored. Remove an attachment before leaving or reloading.');
    return saved;
  }
  if (linkedId && S.get(linkedId)) {
    draft.linkedId = linkedId;
    persist();
  }
  function renderContext() {
    const link = S.get(draft.linkedId);
    const row = (content, action, label) => `<div class="capture-row"><span>${content}</span><button type="button" data-remove="${action}" aria-label="${label}" title="${label}">${icon('close')}</button></div>`;
    const location = bookLocation();
    select('.capture-context').innerHTML = [
      link && row(`Linked to ${esc(link.title)}`, 'thought', 'Remove linked thought'),
      draft.url && row(`<button type="button" data-tool="link">${esc(draft.url)}</button>`, 'link', 'Remove link'),
      (draft.source || location) && row(`<button type="button" data-tool="book">${esc([draft.source, location].filter(Boolean).join(' · '))}</button>`, 'book', 'Remove book context')
    ].filter(Boolean).join('');
  }
  function renderMedia() {
    select('.capture-media').innerHTML = draft.media.map(({ type, url }, index) => {
      const media = type === 'photo'
        ? `<img src="${esc(url)}" alt="Attached photo">`
        : `<audio controls preload="metadata" src="${esc(url)}" aria-label="Recorded audio"></audio>`;
      return `<div class="capture-row">${media}<button type="button" data-remove="${index}" aria-label="Remove ${type}" title="Remove ${type}">${icon('close')}</button></div>`;
    }).join('');
  }
  function bookLocation() {
    return [draft.chapter?.trim() && `Ch. ${draft.chapter.trim()}`, draft.page?.trim() && `p. ${draft.page.trim()}`].filter(Boolean).join(' · ');
  }
  function showPanel(next) {
    panel = next;
    fields.hidden = !panel;
    for (const name of ['link', 'book']) select(`.capture-tools [data-tool="${name}"]`).setAttribute('aria-expanded', String(panel === name));
    if (!panel) return;
    const input = (key, label, attrs = '') => `<label>${label}<input data-field="${key}" ${attrs} value="${esc(draft[key] || '')}"></label>`;
    const recent = new Set(data.items.filter(item => item.source && (item.location || (item.kind === 'source' && !item.url))).map(item => item.source));
    fields.innerHTML = panel === 'link'
      ? input('url', 'Link URL', 'type="url" inputmode="url" placeholder="https://"')
      : `${input('source', 'Book', 'list="capture-recent-books" placeholder="Title or recent book"')}<datalist id="capture-recent-books">${Array.from(recent).slice(0, 8).map(title => `<option value="${esc(title)}"></option>`).join('')}</datalist><div class="capture-location">${input('chapter', 'Chapter')}${input('page', 'Page')}</div>`;
    fields.querySelector('input').focus();
  }
  function updateTools() {
    const recording = recorder?.state === 'recording';
    save.disabled = busy || recording;
    mic.disabled = busy && !recording;
    photo.disabled = busy || recording;
    const label = recording ? 'Stop audio recording' : 'Record audio';
    mic.setAttribute('aria-label', label);
    mic.title = label;
    mic.setAttribute('aria-pressed', String(Boolean(recording)));
    micIcon.innerHTML = recording ? '<svg width="18" height="18" viewBox="0 0 18 18" aria-hidden="true"><rect x="4" y="4" width="10" height="10" rx="1" fill="currentColor"/></svg>' : icon('mic');
  }
  function attach(type, url) {
    if (data.draft !== draft) return;
    draft.media.push({ type, url });
    if (active) {
      persist();
      renderMedia();
    } else if (!S.save()) {
      S.toast('The attachment is in your open draft, but could not be stored.');
    }
  }
  picker.onchange = async () => {
    const file = picker.files[0];
    picker.value = '';
    if (!file) return;
    busy = true;
    updateTools();
    const url = URL.createObjectURL(file);
    try {
      const image = new Image();
      image.src = url;
      await image.decode();
      const ratio = Math.min(1, 1280 / Math.max(image.naturalWidth, image.naturalHeight));
      const canvas = document.createElement('canvas');
      canvas.width = Math.max(1, Math.round(image.naturalWidth * ratio));
      canvas.height = Math.max(1, Math.round(image.naturalHeight * ratio));
      const ctx = canvas.getContext('2d');
      ctx.fillStyle = '#fff';
      ctx.fillRect(0, 0, canvas.width, canvas.height);
      ctx.drawImage(image, 0, 0, canvas.width, canvas.height);
      attach('photo', canvas.toDataURL('image/jpeg', 0.8));
    } catch {
      status('Could not open that photo. Try a JPEG or PNG.');
    } finally {
      URL.revokeObjectURL(url);
      busy = false;
      updateTools();
    }
  };
  function releaseMic() {
    clearTimeout(recordLimit);
    stream?.getTracks().forEach(track => track.stop());
    stream = null;
  }
  function stopRecording() {
    if (recorder?.state === 'recording') recorder.stop();
    releaseMic();
    updateTools();
  }
  async function toggleMic() {
    if (recorder?.state === 'recording') return stopRecording();
    if (!navigator.mediaDevices?.getUserMedia || !window.MediaRecorder) {
      status('Audio recording is unavailable here. Try a supported browser on localhost.');
      return;
    }
    busy = true;
    updateTools();
    status('Waiting for microphone access…');
    try {
      stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      if (!active) return releaseMic();
      const chunks = [];
      recorder = new MediaRecorder(stream);
      recorder.ondataavailable = ({ data: chunk }) => { if (chunk.size) chunks.push(chunk); };
      recorder.onerror = () => {
        recorder.onstop = null;
        releaseMic();
        busy = false;
        updateTools();
        status('Recording failed. Try again.');
      };
      recorder.onstop = () => {
        releaseMic();
        if (!chunks.length) {
          busy = false;
          updateTools();
          status('No audio was recorded. Try again.');
          return;
        }
        const reader = new FileReader();
        reader.onload = () => attach('audio', reader.result);
        reader.onerror = () => status('Could not read the recording. Try again.');
        reader.onloadend = () => { busy = false; updateTools(); };
        reader.readAsDataURL(new Blob(chunks, { type: recorder.mimeType || chunks[0].type }));
      };
      recorder.start();
      // ponytail: cap recordings for localStorage; longer recordings need a blob store.
      recordLimit = setTimeout(stopRecording, 30_000);
      updateTools();
      status('Recording… Stops after 30 seconds.');
    } catch (failure) {
      releaseMic();
      busy = false;
      updateTools();
      status(failure.name === 'NotAllowedError'
        ? 'Microphone access was denied. Allow it in browser settings and try again.'
        : 'Could not start the microphone. Check that it is connected and available.');
    }
  }

  page.oninput = ({ target }) => {
    const key = target === thought ? 'body' : target.dataset.field;
    if (!key) return;
    draft[key] = target.value;
    persist();
    if (key !== 'body') renderContext();
  };
  page.onclick = ({ target }) => {
    const button = target.closest('button');
    if (!button) return;
    const { tool: name, remove } = button.dataset;
    if (name === 'photo') picker.click();
    else if (name === 'mic') toggleMic();
    else if (name) {
      showPanel(panel === name ? '' : name);
      if (!panel) select(`.capture-tools [data-tool="${name}"]`).focus();
    } else if (remove !== undefined) {
      if (remove === 'thought') delete draft.linkedId;
      else if (remove === 'link') {
        delete draft.url;
        if (panel === 'link') showPanel('');
      } else if (remove === 'book') {
        delete draft.source;
        delete draft.chapter;
        delete draft.page;
        if (panel === 'book') showPanel('');
      } else {
        draft.media.splice(Number(remove), 1);
        renderMedia();
      }
      renderContext();
      persist();
      (remove === 'thought' ? thought : select(`[data-tool="${remove === 'book' || remove === 'link' ? remove : 'photo'}"]`)).focus();
    }
  };
  save.onclick = () => {
    const body = thought.value.trim();
    const source = (draft.source || '').trim();
    const location = bookLocation();
    const url = (draft.url || '').trim();
    const linked = S.get(draft.linkedId);
    if (url) {
      try {
        if (!['http:', 'https:'].includes(new URL(url).protocol)) throw new Error();
      } catch {
        showPanel('link');
        status('Enter a full link starting with https:// or http://.');
        return;
      }
    }
    if (!body && !source && !location && !url && !linked && !draft.media.length) {
      thought.focus();
      status('Write a thought or add an attachment first.');
      return;
    }
    const item = {
      id: S.id(), kind: 'capture', date: new Date().toISOString(), body, source, location,
      title: body.split('\n', 1)[0].slice(0, 80) || source || (url ? 'Saved link' : draft.media.length ? 'Media capture' : 'Linked thought'),
      links: linked ? [linked.id] : [], media: draft.media, url, delivered: data.online
    };
    data.items.unshift(item);
    data.draft = {};
    if (!S.save()) {
      data.items.shift();
      data.draft = draft;
      status('Capture was not saved. Your draft is still here. Remove an attachment or free storage and try again.');
      return;
    }
    S.go('inbox');
    S.toast(item.delivered ? 'Saved to Inbox' : 'Saved on this device · waiting to sync');
  };
  renderContext();
  renderMedia();
  showPanel('');
  return () => {
    active = false;
    stopRecording();
  };
};
