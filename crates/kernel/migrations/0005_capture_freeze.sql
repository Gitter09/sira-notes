-- Older restores and reassignments could erase every trace of an offer.
ALTER TABLE outbox ADD COLUMN frozen INTEGER NOT NULL DEFAULT 1 CHECK (frozen IN (0, 1));
