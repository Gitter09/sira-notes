import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import omp from './omp/index.ts';
import pi from './pi/index.ts';
import type { CommandHost } from './shared/host.ts';
import type { Entry } from './shared/selection.ts';

const branch: Array<Entry> = [
  { id: 'question', parentId: null, type: 'message', message: { role: 'user', content: 'Why cache DNS?' } },
  { id: 'answer', parentId: 'question', type: 'message', message: { role: 'assistant', content: [
    { type: 'text', text: 'To avoid lookups; redact-me.' },
    { type: 'thinking', thinking: 'FORBIDDEN_THINKING' },
  ] } },
  { id: 'tool', parentId: 'answer', type: 'message', message: { role: 'toolResult', content: 'FORBIDDEN_TOOL' } },
];

const defaultEditor = async (_title: string, text: string): Promise<string | undefined> => text;

function parseConversationContents(json: string): Array<string> {
  const parsed: unknown = JSON.parse(json);
  assert.ok(parsed !== null && typeof parsed === 'object' && 'messages' in parsed && Array.isArray(parsed.messages));
  return parsed.messages.map((message: { content: string }) => message.content);
}

function host(register: (host: CommandHost) => void) {
  const commands = new Map<string, Parameters<CommandHost['registerCommand']>[1]>();
  register({ registerCommand(name, command) { commands.set(name, command); } });
  const notices: Array<string> = [];
  let editor = defaultEditor;
  let confirm = true;
  const context: Parameters<Parameters<CommandHost['registerCommand']>[1]['handler']>[1] = {
    hasUI: true,
    sessionManager: {
      getBranch: () => branch,
      getLeafId: () => 'tool',
      getSessionId: () => 'disposable-branch',
      getEntries: () => [...branch, {
        id: 'sibling', parentId: 'question', type: 'message',
        message: { role: 'assistant', content: 'FORBIDDEN_SIBLING' },
      }],
    },
    ui: {
      editor: (title, text) => editor(title, text),
      confirm: async () => confirm,
      notify: (text) => { notices.push(text); },
    },
  };
  return {
    notices,
    setEditor(fn: typeof editor) { editor = fn; },
    setConfirm(value: boolean) { confirm = value; },
    run: (name: string, args: string) => commands.get(name)!.handler(args, context),
  };
}

void test('only approved OMP branch content reaches the library and can be read from Pi', async (t) => {
  const root = await mkdtemp(join(tmpdir(), 'knowledge adapter ; '));
  const library = join(root, 'library');
  const bin = fileURLToPath(new URL('../target/debug/knowledge', import.meta.url));
  const env = { KNOWLEDGE_BIN: bin, KNOWLEDGE_LIBRARY: library, KNOWLEDGE_PROFILE: 'fixture' };
  const old = Object.fromEntries(Object.keys(env).map(key => [key, process.env[key]]));
  Object.assign(process.env, env);
  t.after(async () => {
    for (const [key, value] of Object.entries(old)) {
      if (value === undefined) {
        delete process.env[key];
      } else {
        process.env[key] = value;
      }
    }
    await rm(root, { recursive: true, force: true });
  });
  execFileSync(bin, ['--library', library, 'init']);
  const source = host(omp);
  source.setEditor(async () => undefined);
  await source.run('knowledge-capture', 'branch');
  source.setEditor(async (_title, text) => text);
  source.setConfirm(false);
  await source.run('knowledge-capture', 'latest');
  assert.deepEqual(source.notices, ['Capture canceled.', 'Capture canceled.']);
  const search = execFileSync(bin, ['--library', library, 'search', '--json'], {
    input: JSON.stringify({ kind: 'conversation' }), encoding: 'utf8',
  });
  assert.deepEqual(JSON.parse(search).result.items, []);
  source.setConfirm(true);
  source.setEditor(async (_title, text) => {
    assert.doesNotMatch(text, /FORBIDDEN_/);
    return text.replace('redact-me', '[REDACTED]');
  });
  await source.run('knowledge-capture', 'branch');
  const saved = JSON.parse(source.notices.at(-1)!);
  assert.equal(saved.message_ids.length, 2);
  const destination = host(pi);
  let read = '';
  destination.setEditor(async (_title, text) => { read = text; return undefined; });
  await destination.run('knowledge-read', saved.conversation_id);
  assert.deepEqual(destination.notices, []);
  assert.doesNotMatch(read, /FORBIDDEN_|redact-me/);
  assert.deepEqual(parseConversationContents(read), [
    'Why cache DNS?', 'To avoid lookups; [REDACTED].',
  ]);

  // Manual import reads only pasted text and passes through the same review.
  destination.setEditor(async (_title, text) => text || 'Manually selected passage');
  await destination.run('knowledge-manual', 'assistant pasted-1');
  const manual = JSON.parse(destination.notices.at(-1)!);
  destination.setEditor(async (_title, text) => { read = text; return undefined; });
  await destination.run('knowledge-read', manual.conversation_id);
  assert.deepEqual(parseConversationContents(read), [
    'Manually selected passage',
  ]);
});
