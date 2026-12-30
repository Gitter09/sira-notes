import { execFile } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { isAbsolute } from 'node:path';
import { approve, select } from './selection.ts';
import type { Entry, Message } from './selection.ts';

interface CommandContext {
  hasUI: boolean;
  sessionManager: {
    getBranch?(): ReadonlyArray<Entry>;
    getLeafId?(): string | null | undefined;
    getSessionId?(): string;
    getEntries?(): ReadonlyArray<Entry>;
  };
  ui: {
    editor(title: string, text: string): Promise<string | null | undefined>;
    confirm(title: string, text: string): Promise<boolean>;
    notify(text: string, level: 'info' | 'warning' | 'error'): void;
  };
}

// Structural subset of the documented extension APIs in OMP and Pi.
export interface CommandHost {
  registerCommand(name: string, command: {
    description: string;
    handler(args: string, ctx: CommandContext): Promise<void>;
  }): void;
}

const captureUsage = '/knowledge-capture latest | branch | range FROM TO [START_BYTE END_BYTE]';
const manualUsage = '/knowledge-manual user|assistant IMPORT_ID';
const readUsage = '/knowledge-read OBJECT_ID';

// Keep control and bidi characters from taking effect in a terminal preview.
function display(text: string): string {
  return text.replaceAll(/[\u007f-\u009f\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/g,
    char => `\\u${char.charCodeAt(0).toString(16).padStart(4, '0')}`);
}

function isPlainObject(value: unknown): value is object {
  return value !== null && typeof value === 'object' && !Array.isArray(value);
}

function isCliSuccess(value: unknown): value is { api_version: 1; ok: true; result: unknown } {
  return isPlainObject(value) &&
    'api_version' in value && value.api_version === 1 &&
    'ok' in value && value.ok === true &&
    'result' in value;
}

function readErrorCode(value: unknown): string | undefined {
  if (!isPlainObject(value) || !('error' in value) || !isPlainObject(value.error) || !('code' in value.error)) {
    return undefined;
  }
  return typeof value.error.code === 'string' ? value.error.code : undefined;
}

function cli(operation: 'capture' | 'read', input: object): Promise<string> {
  const library = process.env.KNOWLEDGE_LIBRARY;
  if (!library || !isAbsolute(library)) {
    throw new Error('Set KNOWLEDGE_LIBRARY to an absolute library path.');
  }
  const bin = process.env.KNOWLEDGE_BIN || 'knowledge';
  return new Promise((resolve, reject) => {
    const child = execFile(bin, ['--library', library, operation, '--json'], { maxBuffer: 8 * 1024 * 1024 }, (error, stdout) => {
      let parsed: unknown;
      try {
        parsed = JSON.parse(stdout);
      } catch {
        /* never print child output on failure */
      }
      if (!error && isCliSuccess(parsed)) {
        resolve(JSON.stringify(parsed.result, null, 2));
      } else {
        const code = readErrorCode(parsed);
        reject(new Error(code !== undefined && /^[a-z_]+$/.test(code)
          ? `Knowledge ${operation} failed (${code}).`
          : `Knowledge ${operation} failed. Check KNOWLEDGE_BIN and KNOWLEDGE_LIBRARY.`));
      }
    });
    const { stdin } = child;
    if (!stdin) {
      reject(new Error(`Knowledge ${operation} failed. Check KNOWLEDGE_BIN and KNOWLEDGE_LIBRARY.`));
      return;
    }
    // The exit callback reports failures, including a child that closes stdin early.
    stdin.on('error', () => {});
    stdin.end(JSON.stringify({ api_version: 1, ...input }));
  });
}

async function save(ctx: CommandContext, host: string, session: string, messages: Array<Message>) {
  if (!messages.length) {
    throw new Error(`No visible messages selected. Use ${manualUsage} if needed.`);
  }
  const profile = process.env.KNOWLEDGE_PROFILE;
  if (!profile?.trim()) {
    throw new Error('Set KNOWLEDGE_PROFILE to a stable name for this host profile.');
  }
  const approved = await approve(messages, async json => await ctx.ui.editor(
    'Preview capture JSON — edit only text to remove or [REDACTED] sensitive content; Esc cancels',
    display(json),
  ) ?? null).catch(() => {
    throw new Error('Invalid preview. Keep valid JSON and only remove text or replace it with [REDACTED].');
  });
  if (!approved?.length || !await ctx.ui.confirm('Save approved conversation?',
    `Write ${approved.length} selected message(s) to the local knowledge library?`)) {
    ctx.ui.notify('Capture canceled.', 'info');
    return;
  }
  const result = await cli('capture', {
    kind: 'conversation', host, profile, session_id: session, messages: approved,
    client_id: `adapter:${host}:${profile}`, request_id: randomUUID(), actor_kind: 'integration',
  });
  ctx.ui.notify(display(result), 'info');
}

export function registerKnowledge(host: CommandHost, name: 'omp' | 'pi') {
  function command(commandName: string, description: string, run: (args: Array<string>, ctx: CommandContext) => Promise<void>) {
    host.registerCommand(commandName, {
      description,
      async handler(args, ctx) {
        if (!ctx.hasUI) {
          return;
        }
        try {
          await run(args.trim().split(/\s+/).filter(Boolean), ctx);
        } catch (error) {
          ctx.ui.notify(display(JSON.stringify(error instanceof Error ? error.message : 'Knowledge command failed.').slice(1, -1)), 'error');
        }
      },
    });
  }

  command('knowledge-capture', captureUsage, async ([mode, from, to, start, end, ...extra], ctx) => {
    if (mode !== 'range' && mode !== 'latest' && mode !== 'branch') {
      throw new Error(captureUsage);
    }
    if (mode === 'range' ? !from || !to || extra.length
      || (start !== undefined && ![start, end].every(byte =>
        byte !== undefined && /^\d+$/.test(byte) && Number.isSafeInteger(Number(byte))))
      : from !== undefined) {
      throw new Error(captureUsage);
    }
    const entries = ctx.sessionManager.getBranch?.();
    const leaf = ctx.sessionManager.getLeafId?.() ?? entries?.at(-1)?.id;
    const session = ctx.sessionManager.getSessionId?.();
    if (!leaf || !entries || !session) {
      throw new Error(`No active branch with a stable identity. Use ${manualUsage}.`);
    }
    await save(ctx, name, session, select([...entries], {
      mode, leaf, from, to,
      start_byte: start === undefined ? undefined : Number(start),
      end_byte: end === undefined ? undefined : Number(end),
    }));
  });

  command('knowledge-manual', manualUsage, async ([role, importId, ...extra], ctx) => {
    if ((role !== 'user' && role !== 'assistant') || !importId || extra.length) {
      throw new Error(manualUsage);
    }
    const content = await ctx.ui.editor(`Paste only the selected ${role} text — Esc cancels`, '');
    if (!content?.trim()) {
      ctx.ui.notify('Capture canceled.', 'info');
      return;
    }
    await save(ctx, `manual:${name}`, importId, select([
      { id: 'selected-text', parentId: null, type: 'message', message: { role, content } },
    ], { mode: 'branch', leaf: 'selected-text' }));
  });

  command('knowledge-read', readUsage, async ([id, ...extra], ctx) => {
    if (!id || extra.length) {
      throw new Error(readUsage);
    }
    const result = await cli('read', { id });
    await ctx.ui.editor('Knowledge lookup — local view only; edits are not saved', display(result));
  });
}
