export type Entry = {
  id: string;
  parentId: string | null;
  type: string;
  message?: { role: string; content: unknown; model?: string; timestamp?: number };
  timestamp?: string;
};

export type Message = {
  entry_id: string;
  parent_key?: string | null;
  role: 'user' | 'assistant';
  text: string;
  event_time?: string | null;
  gap: boolean;
  model?: string | null;
  selection_key?: string;
  span?: { start_byte: number; end_byte: number };
};

type Options = {
  leaf?: string;
  mode: 'latest' | 'range' | 'branch';
  from?: string;
  to?: string;
  start_byte?: number;
  end_byte?: number;
};

function record(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value);
}

// ponytail: common credential formats only; opaque user-pasted secrets need human redaction.
const credential = /-----BEGIN [A-Z ]*PRIVATE KEY-----|\bBearer\s+[A-Za-z0-9._~+/-]{8,}|\b(?:github_pat_|gh[pousr]_|sk-[A-Za-z0-9_-]*|xox[baprs]-)[A-Za-z0-9_-]{12,}|\b(?:api[_ -]?key|access[_ -]?token|authorization|password|client[_ -]?secret)\s*["']?\s*[:=]\s*\S|\b[a-z][a-z0-9+.-]*:\/\/[^\s/@:]+:[^\s/@]+@/i;

// Joining can erase a word boundary at the start of a text part.
const joinedCredential = new RegExp(credential.source.replaceAll('\\b', ''), credential.flags);

function containsCredential(parts: string[], displayed: string): boolean {
  return credential.test(displayed) || (parts.length > 1 && joinedCredential.test(parts.join('')));
}

function visibleText(content: unknown): string {
  if (typeof content === 'string') return credential.test(content) ? '' : content;
  if (!Array.isArray(content)) return '';
  const visible: string[] = [];
  const run: string[] = [];
  const flush = () => {
    if (!run.length) return;
    // Drop the run, not just the matching part: adjacent parts can contain the rest of the credential.
    if (!containsCredential(run, run.join('\n'))) {
      for (const text of run) visible.push(text);
    }
    run.length = 0;
  };
  for (const part of content) {
    if (record(part) && part.type === 'text' && typeof part.text === 'string' &&
      Object.keys(part).every(key => key === 'type' || key === 'text' || key === 'textSignature')) {
      run.push(part.text);
    } else {
      flush();
    }
  }
  flush();
  const displayed = visible.join('\n');
  return containsCredential(visible, displayed) ? '' : displayed;
}

function hidden(value: Entry | NonNullable<Entry['message']>): boolean {
  const flags = value as Record<string, unknown>;
  return flags.visible === false || flags.display === false ||
    !!(flags.hidden || flags.injected || flags.internal || flags.credential);
}

function eventTime(entry: Entry): string | undefined {
  const value = entry.message?.timestamp ?? entry.timestamp;
  if (typeof value !== 'number' && (typeof value !== 'string' ||
    !/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?(?:Z|[+-]\d\d:\d\d)$/.test(value))) return;
  const date = new Date(value);
  if (Number.isFinite(date.getTime()) && date.getUTCFullYear() >= 0 && date.getUTCFullYear() <= 9999) return date.toISOString();
}

export function select(entries: Entry[], options: Options): Message[] {
  const { mode, from, to, start_byte, end_byte } = options;
  if ((mode === 'range' && (from === undefined || to === undefined)) ||
    (mode !== 'range' && [from, to, start_byte, end_byte].some(value => value !== undefined))) {
    throw new Error('Range requires both entry IDs; range bounds only apply in range mode');
  }
  if (mode !== 'range' && mode !== 'latest' && mode !== 'branch') throw new Error('Invalid selection mode');

  const byId = new Map<string, Entry | null>();
  const parents = new Set<string>();
  for (const entry of entries) {
    if (!entry.id?.trim() || (entry.parentId !== null && !entry.parentId?.trim())) throw new Error('Missing stable entry identity');
    byId.set(entry.id, byId.has(entry.id) ? null : entry);
    if (entry.parentId !== null) parents.add(entry.parentId);
  }
  let leaf = options.leaf;
  if (leaf === undefined) {
    for (const id of byId.keys()) {
      if (parents.has(id)) continue;
      if (leaf !== undefined) throw new Error('Ambiguous session branch; select a leaf');
      leaf = id;
    }
    if (leaf === undefined) throw new Error(entries.length ? 'Cycle: session has no leaf' : 'Missing session leaf');
  }

  const path: Entry[] = [];
  const seen = new Set<string>();
  for (let id: string | null = leaf; id !== null;) {
    if (seen.has(id)) throw new Error('Cycle in selected session branch');
    seen.add(id);
    const entry: Entry | null | undefined = byId.get(id);
    if (entry === null) throw new Error('Duplicate entry ID in selected session branch');
    if (entry === undefined) throw new Error('Missing leaf or parent in selected session branch');
    path.push(entry);
    id = entry.parentId;
  }
  path.reverse();
  let first = 0;
  let last = path.length - 1;
  if (mode === 'range') {
    first = path.findIndex(entry => entry.id === from);
    last = path.findIndex(entry => entry.id === to);
    if (first < 0 || last < first) throw new Error('Range must be ordered within the selected branch');
  } else if (mode === 'latest') {
    first = path.findLastIndex(entry => entry.type === 'message' && entry.message?.role === 'user' &&
      !(entry as Record<string, unknown>).injected && !(entry.message as Record<string, unknown>).injected);
    if (first < 0) throw new Error('No visible selection; select text manually');
  }

  const messages: Message[] = [];
  for (let i = first; i <= last; i++) {
    const entry = path[i];
    const { message } = entry;
    const role = message?.role;
    let text = entry.type === 'message' && message && (role === 'user' || role === 'assistant') &&
      !hidden(entry) && !hidden(message) ? visibleText(message.content) : '';
    const start = i === first ? start_byte : undefined;
    const end = i === last ? end_byte : undefined;
    let span: Message['span'];
    if (start !== undefined || end !== undefined) {
      const bytes = Buffer.from(text);
      const lower = start ?? 0;
      const upper = end ?? bytes.length;
      const boundary = (offset: number) => Number.isInteger(offset) && offset >= 0 && offset <= bytes.length &&
        (offset === bytes.length || (bytes[offset] & 0xc0) !== 0x80);
      if (!boundary(lower) || !boundary(upper) || lower >= upper || !text.isWellFormed()) {
        throw new Error('Range offsets must select nonempty visible text on UTF-8 boundaries');
      }
      if (lower !== 0 || upper !== bytes.length) {
        span = { start_byte: lower, end_byte: upper };
        text = bytes.toString('utf8', lower, upper);
      }
    }
    if (!text.trim() || (role !== 'user' && role !== 'assistant')) continue;
    const event_time = eventTime(entry);
    const model = role === 'assistant' && typeof message?.model === 'string' && message.model.trim() && !credential.test(message.model) ? message.model : undefined;
    messages.push({
      entry_id: entry.id, parent_key: entry.parentId, role, text,
      ...(event_time === undefined ? {} : { event_time }),
      gap: entry.parentId !== (messages.at(-1)?.entry_id ?? null),
      ...(model === undefined ? {} : { model }),
      ...(span === undefined ? {} : { span, selection_key: `${span.start_byte}:${span.end_byte}` }),
    });
  }
  if (!messages.length || (mode === 'latest' && messages[0].role !== 'user')) throw new Error('No visible selection; select text manually');
  return messages;
}

function isRedaction(original: string, edited: string): boolean {
  if (original === edited) return true;
  let offset = 0;
  if (!edited.includes('[REDACTED]')) {
    for (const char of edited) {
      const found = original.indexOf(char, offset);
      if (found < 0) return false;
      offset = found + char.length;
    }
    return true;
  }
  const chunks = edited.split('[REDACTED]');
  for (let i = 0; i < chunks.length; i++) {
    const start = offset + (i === 0 ? 0 : 1); // Each marker replaces at least one source character.
    if (start > original.length) return false;
    const found = original.indexOf(chunks[i], start);
    if (found < 0) return false;
    offset = found + chunks[i].length;
  }
  return true;
}

export async function approve(messages: Message[], preview: (text: string) => Promise<string | null>): Promise<Message[] | null> {
  const exact = JSON.stringify(messages, null, 2);
  const reply = await preview(exact);
  if (reply === null) return null;
  const approved: Message[] = JSON.parse(exact);
  if (reply === exact) return approved;
  let edited: unknown;
  try {
    edited = JSON.parse(reply);
  } catch {
    throw new Error('Preview redaction must be valid JSON');
  }
  if (!Array.isArray(edited) || edited.length !== approved.length) throw new Error('Preview redaction cannot change the selection');
  return approved.map((message, i) => {
    const edit: unknown = edited[i];
    if (!record(edit) || typeof edit.text !== 'string' || !edit.text.trim() || !edit.text.isWellFormed() || credential.test(edit.text) ||
      Object.keys(edit).length !== Object.keys(message).length ||
      !Object.entries(message).every(([key, value]) => Object.hasOwn(edit, key) &&
        (key === 'text' || JSON.stringify(edit[key]) === JSON.stringify(value))) || !isRedaction(message.text, edit.text)) {
      throw new Error('Preview may only redact message text');
    }
    return { ...message, text: edit.text };
  });
}
