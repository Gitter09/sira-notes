CREATE TABLE library (
    id TEXT PRIMARY KEY,
    seq INTEGER NOT NULL CHECK (seq >= 0)
) STRICT;

CREATE UNIQUE INDEX library_singleton ON library ((1));
