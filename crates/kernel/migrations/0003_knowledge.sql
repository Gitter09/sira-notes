CREATE TABLE change_items (
    seq INTEGER NOT NULL REFERENCES changes(seq),
    object_id TEXT NOT NULL REFERENCES objects(id),
    old_version INTEGER,
    new_version INTEGER NOT NULL,
    PRIMARY KEY (seq, object_id),
    FOREIGN KEY (object_id, old_version) REFERENCES revisions(object_id, version),
    FOREIGN KEY (object_id, new_version) REFERENCES revisions(object_id, version)
) STRICT;

CREATE INDEX change_items_object ON change_items(object_id, seq);

CREATE TABLE operation_results (
    client_id TEXT NOT NULL,
    request_id TEXT NOT NULL,
    result_json TEXT NOT NULL CHECK (json_valid(result_json)),
    PRIMARY KEY (client_id, request_id),
    FOREIGN KEY (client_id, request_id) REFERENCES requests(client_id, request_id)
) STRICT;

CREATE TABLE knowledge_clients (
    client_id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('human', 'integration', 'model')),
    actor TEXT NOT NULL REFERENCES actors(id),
    PRIMARY KEY (client_id, kind)
) STRICT;

CREATE TABLE blocks (
    id TEXT PRIMARY KEY REFERENCES objects(id),
    parent_id TEXT NOT NULL REFERENCES objects(id) CHECK (id <> parent_id),
    position INTEGER NOT NULL CHECK (position >= 0),
    style TEXT NOT NULL CHECK (style IN ('paragraph', 'heading', 'list')),
    UNIQUE (parent_id, position)
) STRICT;

CREATE TABLE spans (
    revision_id TEXT NOT NULL REFERENCES revisions(id),
    start_byte INTEGER NOT NULL CHECK (start_byte >= 0),
    end_byte INTEGER NOT NULL CHECK (end_byte > start_byte),
    target_id TEXT NOT NULL REFERENCES objects(id),
    pinned_revision TEXT REFERENCES revisions(id),
    PRIMARY KEY (revision_id, start_byte)
) STRICT;

CREATE INDEX spans_target ON spans(target_id);

CREATE TABLE sources (
    id TEXT PRIMARY KEY REFERENCES objects(id),
    media_kind TEXT NOT NULL,
    identity_key TEXT UNIQUE
) STRICT;

CREATE TABLE revision_assets (
    revision_id TEXT NOT NULL REFERENCES revisions(id),
    digest TEXT NOT NULL REFERENCES assets(digest),
    PRIMARY KEY (revision_id, digest)
) STRICT;

CREATE TABLE anchors (
    id TEXT PRIMARY KEY REFERENCES objects(id),
    target_revision TEXT NOT NULL REFERENCES revisions(id),
    selector_json TEXT NOT NULL CHECK (json_valid(selector_json)),
    verified INTEGER NOT NULL CHECK (verified IN (0, 1))
) STRICT;

CREATE INDEX anchors_target ON anchors(target_revision);

CREATE TABLE predicates (
    id TEXT PRIMARY KEY,
    key TEXT NOT NULL UNIQUE,
    label TEXT NOT NULL,
    inverse_label TEXT NOT NULL,
    symmetric INTEGER NOT NULL CHECK (symmetric IN (0, 1)),
    subject_kind TEXT,
    target_kind TEXT
) STRICT;

INSERT INTO predicates (id, key, label, inverse_label, symmetric) VALUES
    ('01944160-0000-7000-8000-000000000001', 'about', 'about', 'subject of', 0),
    ('01944160-0000-7000-8000-000000000002', 'mentions', 'mentions', 'mentioned by', 0),
    ('01944160-0000-7000-8000-000000000003', 'explains', 'explains', 'explained by', 0),
    ('01944160-0000-7000-8000-000000000004', 'derived_from', 'derived from', 'source of', 0),
    ('01944160-0000-7000-8000-000000000005', 'supports', 'supports', 'supported by', 0),
    ('01944160-0000-7000-8000-000000000006', 'contradicts', 'contradicts', 'contradicts', 1),
    ('01944160-0000-7000-8000-000000000007', 'requires', 'requires', 'required by', 0),
    ('01944160-0000-7000-8000-000000000008', 'part_of', 'part of', 'has part', 0),
    ('01944160-0000-7000-8000-000000000009', 'example_of', 'example of', 'has example', 0),
    ('01944160-0000-7000-8000-00000000000a', 'supersedes', 'supersedes', 'superseded by', 0),
    ('01944160-0000-7000-8000-00000000000b', 'related_to', 'related to', 'related to', 1),
    ('01944160-0000-7000-8000-00000000000c', 'answers', 'answers', 'answered by', 0);

CREATE TABLE relations (
    id TEXT PRIMARY KEY REFERENCES objects(id),
    subject TEXT NOT NULL REFERENCES objects(id),
    predicate TEXT NOT NULL REFERENCES predicates(key),
    target TEXT NOT NULL REFERENCES objects(id),
    qualifiers TEXT NOT NULL CHECK (qualifiers = '' OR json_valid(qualifiers)),
    valid_from TEXT,
    valid_to TEXT,
    origin_actor TEXT NOT NULL REFERENCES actors(id),
    review_state TEXT NOT NULL CHECK (review_state IN ('accepted', 'proposed')),
    reviewer TEXT REFERENCES actors(id),
    recorded_sequence INTEGER NOT NULL REFERENCES changes(seq),
    retired_sequence INTEGER REFERENCES changes(seq),
    CHECK (subject <> target),
    CHECK (valid_from IS NULL OR valid_to IS NULL OR valid_from < valid_to),
    CHECK (retired_sequence IS NULL OR retired_sequence >= recorded_sequence)
) STRICT;

CREATE UNIQUE INDEX relations_active ON relations (
    subject, predicate, target, qualifiers, coalesce(valid_from, ''), coalesce(valid_to, '')
) WHERE retired_sequence IS NULL;
CREATE INDEX relations_subject ON relations(subject, predicate);
CREATE INDEX relations_target ON relations(target, predicate);

CREATE TABLE evidence (
    relation_id TEXT NOT NULL REFERENCES relations(id),
    revision_id TEXT NOT NULL REFERENCES revisions(id),
    stance TEXT NOT NULL CHECK (stance IN ('supports', 'challenges', 'contextualizes')),
    excerpt_id TEXT REFERENCES anchors(id),
    PRIMARY KEY (relation_id, revision_id, stance)
) STRICT;

CREATE TABLE conversations (
    id TEXT PRIMARY KEY REFERENCES objects(id),
    host TEXT NOT NULL,
    profile TEXT NOT NULL,
    session_id TEXT NOT NULL,
    UNIQUE (host, profile, session_id)
) STRICT;

CREATE TABLE messages (
    id TEXT PRIMARY KEY REFERENCES objects(id),
    conversation_id TEXT NOT NULL REFERENCES conversations(id),
    entry_id TEXT NOT NULL,
    selection_key TEXT NOT NULL DEFAULT '',
    parent_key TEXT,
    ancestor_id TEXT CHECK (id <> ancestor_id),
    role TEXT NOT NULL CHECK (role IN ('user', 'assistant')),
    event_time TEXT,
    gap INTEGER NOT NULL CHECK (gap IN (0, 1)),
    model TEXT,
    span_json TEXT CHECK (span_json IS NULL OR json_valid(span_json)),
    UNIQUE (conversation_id, entry_id, selection_key),
    UNIQUE (conversation_id, id),
    FOREIGN KEY (conversation_id, ancestor_id) REFERENCES messages(conversation_id, id)
) STRICT;

CREATE INDEX messages_ancestor ON messages(ancestor_id);

CREATE TABLE external_refs (
    adapter TEXT NOT NULL,
    origin_namespace TEXT NOT NULL,
    external_id TEXT NOT NULL,
    object_id TEXT NOT NULL REFERENCES objects(id),
    PRIMARY KEY (adapter, origin_namespace, external_id)
) STRICT;
