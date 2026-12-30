import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { approve, select } from './shared/selection.ts';
import type { Entry } from './shared/selection.ts';

function isEntry(value: unknown): value is Entry {
  return value !== null && typeof value === 'object' &&
    'id' in value && typeof value.id === 'string' &&
    'parentId' in value && (value.parentId === null || typeof value.parentId === 'string') &&
    'type' in value && typeof value.type === 'string';
}

function readFixture(): { entries: Array<Entry>; forbidden: string } {
  const parsed: unknown = JSON.parse(readFileSync(new URL('../fixtures/session-branches.json', import.meta.url), 'utf8'));
  if (parsed === null || typeof parsed !== 'object' || !('entries' in parsed) || !Array.isArray(parsed.entries) ||
    !('forbidden' in parsed) || typeof parsed.forbidden !== 'string') {
    throw new Error('Unexpected session-branches fixture shape');
  }
  const entries: Array<Entry> = [];
  for (const item of parsed.entries) {
    if (!isEntry(item)) {
      throw new Error('Unexpected entry in session-branches fixture');
    }
    entries.push(item);
  }
  return { entries, forbidden: parsed.forbidden };
}

function parsePreviewTexts(preview: string): Array<string> {
  const parsed: unknown = JSON.parse(preview);
  assert.ok(Array.isArray(parsed));
  return parsed.map((message: { text: string }) => message.text);
}

const { entries, forbidden } = readFixture();

void test('captures only the selected branch in parent order, with gaps and original metadata', () => {
  const messages = select([...entries].reverse(), { mode: 'branch', leaf: 'tool' });
  assert.deepEqual(messages, [
    { entry_id: 'question', parent_key: 'root', role: 'user', text: 'Why is the old DNS address cached?', event_time: '2026-12-27T00:00:00.000Z', gap: true },
    { entry_id: 'answer-a', parent_key: 'question', role: 'assistant', text: 'The resolver waits for TTL expiry.\nCafé ☕', event_time: '2026-12-27T00:00:01.000Z', gap: false, model: 'synthetic' },
  ]);
  assert.doesNotMatch(JSON.stringify(messages), new RegExp(forbidden));
  assert.deepEqual(select(entries, { mode: 'branch', leaf: 'answer-b' }).map(m => m.entry_id), ['question', 'answer-b']);
});

void test('rejects ambiguous, missing, cyclic and cross-branch selections', () => {
  assert.throws(() => select(entries, { mode: 'branch' }), /ambiguous/i);
  assert.throws(() => select(entries, { mode: 'branch', leaf: 'absent' }), /missing/i);
  assert.throws(() => select(entries, { mode: 'branch', leaf: 'orphan' }), /missing/i);
  assert.throws(() => select(entries, { mode: 'branch', leaf: 'cycle-a' }), /cycle/i);
  assert.throws(() => select([...entries, entries.find(e => e.id === 'question')!], { mode: 'branch', leaf: 'answer-a' }), /duplicate/i);
  assert.throws(() => select(entries, { mode: 'range', leaf: 'answer-b', from: 'answer-a', to: 'answer-b' }), /range/i);
  assert.throws(() => select(entries, { mode: 'range', leaf: 'answer-a', from: 'answer-a', to: 'question' }), /range/i);
});

void test('latest exchange starts at the latest user and preserves skipped parent identities', () => {
  const branch: Array<Entry> = [
    ...entries,
    { id: 'follow-up', type: 'message', parentId: 'tool', message: { role: 'user', content: 'How long?' } },
    { id: 'injected', type: 'message', parentId: 'follow-up', message: { role: 'developer', content: forbidden } },
    { id: 'side-effect', type: 'message', parentId: 'injected', message: { role: 'toolResult', content: forbidden } },
    { id: 'follow-up-answer', type: 'message', parentId: 'side-effect', message: { role: 'assistant', content: 'Until the TTL expires.' } },
  ];
  assert.deepEqual(select(branch, { mode: 'latest', leaf: 'follow-up-answer' }).map(m => [m.entry_id, m.parent_key, m.gap]), [
    ['follow-up', 'tool', true], ['follow-up-answer', 'side-effect', true],
  ]);
});

void test('latest fails closed when the actual user turn is excluded', () => {
  const previous: Entry = { id: 'previous', type: 'message', parentId: null, message: { role: 'user', content: 'An older question.' } };
  const latest = { id: 'latest', type: 'message', parentId: previous.id };
  const reply: Entry = { id: 'reply', type: 'message', parentId: latest.id, message: { role: 'assistant', content: 'Reply to the excluded question.' } };
  const user = { role: 'user', content: 'A hidden question.' };
  for (const turn of [
    { ...latest, hidden: true, message: user },
    { ...latest, message: { ...user, visible: false } },
    { ...latest, message: { ...user, content: 'password=synthetic' } },
    { ...latest, message: { ...user, content: [{ type: 'text', text: forbidden, hidden: true }] } },
  ]) {
    const branch = [previous, turn, reply];
    assert.throws(() => select(branch, { mode: 'latest', leaf: latest.id }), /select text manually/i);
    assert.throws(() => select(branch, { mode: 'latest', leaf: reply.id }), /select text manually/i);
    assert.deepEqual(select(branch, { mode: 'branch', leaf: reply.id }).map(m => m.entry_id), [previous.id, reply.id]);
    assert.deepEqual(select(branch, { mode: 'range', leaf: reply.id, from: reply.id, to: reply.id }).map(m => m.entry_id), [reply.id]);
  }

  const injected = { ...latest, message: { ...user, injected: true } };
  assert.deepEqual(select([previous, injected], { mode: 'latest' }).map(m => m.entry_id), [previous.id]);
});

void test('excludes credentials split across visible text parts before preview', async () => {
  const question: Entry = { id: 'question', type: 'message', parentId: null, message: { role: 'user', content: 'Safe question.' } };
  for (const parts of [
    ['API_', `KEY=${forbidden}`],
    ['Bearer', 'synthetic12345'],
    ['Prefix', 'ghp_', 'synthetic12345'],
    ['password=synthetic', forbidden],
    ['API', '_', { type: 'text', text: forbidden, hidden: true }, `KEY=${forbidden}`],
  ]) {
    const answer: Entry = {
      id: 'answer', type: 'message', parentId: question.id,
      message: { role: 'assistant', content: parts.map(part => typeof part === 'string' ? { type: 'text', text: part } : part) },
    };
    await approve(select([question, answer], { mode: 'branch' }), async preview => {
      assert.deepEqual(parsePreviewTexts(preview), ['Safe question.']);
      return null;
    });
  }
});

void test('preview redaction cannot assemble a credential by deleting text', async () => {
  const messages = select([{
    id: 'question', type: 'message', parentId: null,
    message: { role: 'user', content: 'ghp_ [example separator] synthetic12345' },
  }], { mode: 'latest' });
  await assert.rejects(approve(messages, async preview => preview.replace(' [example separator] ', '')), /redact/i);
});

void test('partial ranges use UTF-8 boundaries and a distinct, stable source identity', () => {
  const start = Buffer.byteLength('The resolver waits for TTL expiry.\n');
  const end = start + Buffer.byteLength('Café');
  const options = { mode: 'range', leaf: 'tool', from: 'answer-a', to: 'answer-a', start_byte: start, end_byte: end } as const;
  const [message] = select(entries, options);
  assert.equal(message.text, 'Café');
  assert.equal(message.parent_key, 'question');
  assert.equal(message.gap, true);
  assert.deepEqual(message.span, { start_byte: start, end_byte: end });
  assert.equal(message.selection_key, `${start}:${end}`);
  assert.throws(() => select(entries, { ...options, end_byte: end - 1 }), /UTF-8/);
});

void test('preview is exact, cancellable, and permits only text redaction', async () => {
  const messages = select(entries, { mode: 'branch', leaf: 'answer-a' });
  let processed = 0;
  const canceled = await approve(messages, async preview => {
    assert.equal(preview, JSON.stringify(messages, null, 2));
    assert.ok(!preview.includes(forbidden));
    return null;
  });
  if (canceled) {
    processed += canceled.length;
  }
  assert.equal(processed, 0);
  const redact = await approve(messages, async preview => preview.replace('old DNS', '[REDACTED]'));
  assert.deepEqual(redact, [{ ...messages[0], text: 'Why is the [REDACTED] address cached?' }, messages[1]]);
  await assert.rejects(approve(messages, async preview => preview.replace('old DNS', 'new DNS')), /redact/i);
  await assert.rejects(approve(messages, async preview => preview.replace('cached?', 'cached?[REDACTED]')), /redact/i);
  await assert.rejects(approve(messages, async preview => preview.replace('question', 'other-entry')), /redact/i);
  await assert.rejects(approve(messages, async preview => JSON.stringify([...JSON.parse(preview), messages[0]])), /redact/i);
});
