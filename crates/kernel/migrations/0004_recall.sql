CREATE TABLE aliases (
    object_id TEXT NOT NULL REFERENCES objects(id), spelling TEXT NOT NULL CHECK(trim(spelling)<>''),
    PRIMARY KEY(object_id,spelling)
) STRICT;
CREATE INDEX alias_lookup ON aliases(spelling COLLATE NOCASE);
CREATE TABLE properties (
    id TEXT PRIMARY KEY, name TEXT NOT NULL CHECK(trim(name)<>''),
    value_kind TEXT NOT NULL CHECK(value_kind IN ('text','number','boolean','date','url','select','multi_select')),
    options TEXT NOT NULL CHECK(json_valid(options) AND json_type(options)='array')
) STRICT;
CREATE TABLE type_properties (
    type_id TEXT NOT NULL REFERENCES objects(id), property_id TEXT NOT NULL REFERENCES properties(id),
    PRIMARY KEY(type_id,property_id)
) STRICT;
CREATE TABLE object_types (
    object_id TEXT NOT NULL REFERENCES objects(id), type_id TEXT NOT NULL REFERENCES objects(id),
    PRIMARY KEY(object_id,type_id)
) STRICT;
CREATE TABLE property_values (
    object_id TEXT NOT NULL REFERENCES objects(id), property_id TEXT NOT NULL REFERENCES properties(id),
    value_json TEXT NOT NULL CHECK(json_valid(value_json)), PRIMARY KEY(object_id,property_id)
) STRICT;
CREATE TABLE merges (
    seq INTEGER PRIMARY KEY REFERENCES changes(seq), loser TEXT NOT NULL REFERENCES objects(id),
    survivor TEXT NOT NULL REFERENCES objects(id) CHECK(survivor<>loser),
    undone INTEGER REFERENCES changes(seq) CHECK(undone>seq)
) STRICT;
CREATE UNIQUE INDEX active_merge ON merges(loser) WHERE undone IS NULL;
CREATE INDEX merge_survivor ON merges(survivor) WHERE undone IS NULL;
CREATE VIEW hidden_objects AS WITH RECURSIVE hidden(id) AS (
    SELECT id FROM objects WHERE trash_sequence IS NOT NULL
    UNION SELECT b.id FROM blocks b JOIN hidden h ON h.id=b.parent_id
    UNION SELECT m.id FROM messages m JOIN hidden h ON h.id=m.conversation_id
) SELECT id FROM hidden;
CREATE VIEW canonical AS SELECT o.id,coalesce(m.survivor,o.id) live_id FROM objects o
    LEFT JOIN merges m ON m.loser=o.id AND m.undone IS NULL;
CREATE VIEW live_aliases AS
    SELECT c.live_id object_id,a.spelling FROM aliases a JOIN canonical c ON c.id=a.object_id
    UNION SELECT c.live_id,r.title FROM canonical c JOIN objects o ON o.id=c.id
    JOIN revisions r ON r.id=o.current_revision WHERE c.id<>c.live_id AND r.title IS NOT NULL;
CREATE VIEW live_values AS
    SELECT c.live_id object_id,p.property_id,p.value_json
    FROM property_values p JOIN canonical c ON c.id=p.object_id
    WHERE c.live_id=c.id OR NOT EXISTS (
        SELECT 1 FROM property_values own WHERE own.object_id=c.live_id AND own.property_id=p.property_id
    ) GROUP BY c.live_id,p.property_id;
CREATE VIEW live_types AS
    SELECT DISTINCT a.live_id object_id,b.live_id type_id
    FROM object_types t JOIN canonical a ON a.id=t.object_id JOIN canonical b ON b.id=t.type_id
    JOIN objects o ON o.id=b.live_id WHERE o.trash_sequence IS NULL;
DROP TABLE search_fts;
CREATE VIRTUAL TABLE search_fts USING fts5(object_id UNINDEXED,title,body,aliases,tokenize='unicode61');
