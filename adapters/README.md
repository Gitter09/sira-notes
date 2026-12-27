# Sira extensions for OMP and Pi

Start with an initialized local `knowledge` library. Both hosts must point to the same library for cross-host lookup. From this repository, load the extension explicitly in an interactive session:

```sh
export KNOWLEDGE_BIN=/absolute/path/to/knowledge  # optional when knowledge is on PATH
export KNOWLEDGE_LIBRARY=/absolute/path/to/library
export KNOWLEDGE_PROFILE=personal  # stable name for this host profile

omp -e ./adapters/omp/index.ts
# In a separate terminal with the same library settings:
pi -e ./adapters/pi/index.ts
```

Keep `adapters/shared/` alongside the entry points. The extensions register slash commands only; loading them does not read or save a conversation.

- `/knowledge-capture latest` selects the latest exchange on the active branch.
- `/knowledge-capture branch` selects the whole active branch, not its siblings. To find entry IDs for a range, open the branch preview, note the IDs, then cancel without saving.
- `/knowledge-capture range FROM TO` selects both endpoint entry IDs and the entries between them. Optionally append `START_BYTE END_BYTE` to select a span from the first and last message. Offsets are UTF-8 byte boundaries; the end is exclusive.
- In the preview, leave the JSON as-is, delete sensitive text within `text` values, or replace sensitive text with `[REDACTED]`. Don't change other fields. Submit the preview and then confirm the save. Escape or decline to cancel without writing. Review carefully: text itself can contain private material even when tool output and hidden blocks are excluded.
- After an OMP save, copy the `conversation_id` from the result. In Pi, run `/knowledge-read CONVERSATION_ID` using that ID. The result is shown locally, not sent to the model. You can also read an individual saved message by ID.

## Manual selection

When an origin host cannot reliably expose the selected branch or distinguish authored text, copy only the approved excerpt and paste it into `/knowledge-manual user IMPORT_ID` (or use `assistant` for model text) in OMP or Pi. Use a stable, unique import ID for that excerpt and confirm the JSON preview before saving. Manual imports use a separate origin namespace; they do not claim original host entry IDs.

Without either extension, make the same submission using the local CLI. Review an exact payload such as the one below in a private editor, redact sensitive content, and submit it only after approval. Choose your own `profile`, `session_id` (import ID), and unique `request_id`. If you know an omitted parent's original key, supply it as `parent_key` and set `gap:true`. Unknown event times and models may be omitted.

```json
{"api_version":1,"client_id":"manual","request_id":"my-import-1","actor_kind":"integration","kind":"conversation","host":"manual","profile":"personal","session_id":"dns-answer","messages":[{"entry_id":"selected-text","role":"assistant","text":"Only the selected passage goes here.","gap":false}]}
```

Pass the approved JSON on standard input to `knowledge --library "$KNOWLEDGE_LIBRARY" capture --json`; do not paste it into a model prompt or add it to shell history. Skip submission if you decide not to save it. MCP lookup cannot see an active host conversation.
