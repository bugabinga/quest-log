ALTER TABLE quests ADD COLUMN sort_order INTEGER NOT NULL DEFAULT 0;
ALTER TABLE quests ADD COLUMN weight INTEGER NOT NULL DEFAULT 1 CHECK (weight BETWEEN 1 AND 3);
ALTER TABLE quests ADD COLUMN pinned BOOLEAN NOT NULL DEFAULT FALSE;

-- One recurring schedule, with at most one replacement due next Monday.
CREATE TABLE week_plan (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    revision INTEGER NOT NULL DEFAULT 0,
    budget INTEGER,
    starts DATE,
    pending TEXT,
    CHECK ((starts IS NULL) = (pending IS NULL))
);
INSERT INTO week_plan (id) VALUES (1);

-- The live detail editor also writes quests. A stale board must never replace
-- those edits, and a queued plan must keep its source rows until activation.
CREATE TRIGGER plan_insert AFTER INSERT ON quests BEGIN
    SELECT RAISE(ABORT, 'Scheduled plan exists') WHERE (SELECT pending FROM week_plan) IS NOT NULL;
    UPDATE week_plan SET revision = revision + 1;
END;
CREATE TRIGGER plan_update AFTER UPDATE ON quests BEGIN
    SELECT RAISE(ABORT, 'Scheduled plan exists') WHERE (SELECT pending FROM week_plan) IS NOT NULL;
    UPDATE week_plan SET revision = revision + 1;
END;
CREATE TRIGGER plan_delete AFTER DELETE ON quests BEGIN
    SELECT RAISE(ABORT, 'Scheduled plan exists') WHERE (SELECT pending FROM week_plan) IS NOT NULL;
    UPDATE week_plan SET revision = revision + 1;
END;
