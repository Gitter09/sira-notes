CREATE TABLE actors (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN ('human', 'model', 'integration', 'unknown')),
    display_label TEXT NOT NULL,
    provider TEXT,
    model TEXT
) STRICT;

CREATE TABLE objects (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN ('capture', 'note', 'block', 'concept', 'source', 'excerpt', 'conversation', 'message', 'diagram', 'collection', 'board')),
    current_revision TEXT NOT NULL,
    version INTEGER NOT NULL CHECK (version > 0),
    created_sequence INTEGER NOT NULL REFERENCES changes(seq) DEFERRABLE INITIALLY DEFERRED,
    trash_sequence INTEGER REFERENCES changes(seq),
    inbox INTEGER NOT NULL CHECK (inbox IN (0, 1)),
    FOREIGN KEY (id, version, current_revision) REFERENCES revisions(object_id, version, id) DEFERRABLE INITIALLY DEFERRED
) STRICT;

CREATE TABLE revisions (
    id TEXT PRIMARY KEY,
    object_id TEXT NOT NULL REFERENCES objects(id),
    version INTEGER NOT NULL CHECK (version > 0),
    seq INTEGER NOT NULL REFERENCES changes(seq) DEFERRABLE INITIALLY DEFERRED,
    author TEXT NOT NULL REFERENCES actors(id),
    title TEXT,
    format TEXT NOT NULL,
    content TEXT,
    metadata TEXT NOT NULL CHECK (json_valid(metadata)),
    UNIQUE (object_id, version),
    UNIQUE (object_id, version, id)
) STRICT;

CREATE TABLE captures (
    id TEXT PRIMARY KEY REFERENCES objects(id),
    origin_device TEXT NOT NULL REFERENCES actors(id),
    captured_at TEXT NOT NULL,
    payload_version INTEGER NOT NULL CHECK (payload_version > 0),
    manifest_digest TEXT NOT NULL,
    metadata TEXT NOT NULL CHECK (json_valid(metadata)),
    UNIQUE (origin_device, id, manifest_digest)
) STRICT;

CREATE TABLE assets (
    digest TEXT PRIMARY KEY,
    size_bytes INTEGER NOT NULL CHECK (size_bytes >= 0),
    media_type TEXT NOT NULL
) STRICT;

CREATE TABLE capture_assets (
    capture_id TEXT NOT NULL REFERENCES captures(id),
    position INTEGER NOT NULL CHECK (position >= 0),
    role TEXT NOT NULL,
    digest TEXT NOT NULL REFERENCES assets(digest),
    media_type TEXT NOT NULL,
    PRIMARY KEY (capture_id, position)
) STRICT;

CREATE TABLE changes (
    seq INTEGER PRIMARY KEY CHECK (seq > 0),
    actor TEXT NOT NULL REFERENCES actors(id),
    recorded_at TEXT NOT NULL,
    operation TEXT NOT NULL,
    object_id TEXT NOT NULL REFERENCES objects(id),
    old_version INTEGER,
    new_version INTEGER NOT NULL,
    FOREIGN KEY (object_id, old_version) REFERENCES revisions(object_id, version),
    FOREIGN KEY (object_id, new_version) REFERENCES revisions(object_id, version)
) STRICT;

CREATE TABLE requests (
    client_id TEXT NOT NULL REFERENCES actors(id),
    request_id TEXT NOT NULL,
    payload_digest TEXT NOT NULL,
    result_id TEXT NOT NULL,
    result_version INTEGER NOT NULL,
    PRIMARY KEY (client_id, request_id),
    FOREIGN KEY (result_id, result_version) REFERENCES revisions(object_id, version)
) STRICT;

CREATE TABLE outbox (
    capture_id TEXT PRIMARY KEY REFERENCES captures(id),
    destination_library TEXT,
    state TEXT NOT NULL CHECK (state IN ('pending', 'delivered')),
    attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    next_attempt TEXT,
    error_code TEXT
) STRICT;

CREATE TABLE receipts (
    origin_device TEXT NOT NULL,
    capture_id TEXT NOT NULL,
    destination_library TEXT NOT NULL REFERENCES library(id),
    manifest_digest TEXT NOT NULL,
    committed_sequence INTEGER NOT NULL REFERENCES changes(seq),
    PRIMARY KEY (origin_device, capture_id),
    FOREIGN KEY (origin_device, capture_id, manifest_digest) REFERENCES captures(origin_device, id, manifest_digest)
) STRICT;

CREATE TABLE delivery_receipts (
    origin_device TEXT NOT NULL,
    capture_id TEXT NOT NULL REFERENCES outbox(capture_id),
    destination_library TEXT NOT NULL,
    manifest_digest TEXT NOT NULL,
    committed_sequence INTEGER NOT NULL CHECK (committed_sequence > 0),
    PRIMARY KEY (origin_device, capture_id),
    FOREIGN KEY (origin_device, capture_id, manifest_digest) REFERENCES captures(origin_device, id, manifest_digest)
) STRICT;

CREATE INDEX inbox_captures ON objects(created_sequence) WHERE inbox = 1 AND trash_sequence IS NULL;
CREATE VIRTUAL TABLE search_fts USING fts5(object_id UNINDEXED, title, body, tokenize = 'unicode61');
