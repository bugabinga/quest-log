-- NULL = one fixed weekday. Otherwise, count distinct completion dates Mon–Sun.
ALTER TABLE quests ADD COLUMN weekly_target INTEGER CHECK (weekly_target BETWEEN 1 AND 7);

-- An observed maximum, never inferred retroactively from a later schedule.
CREATE TABLE weekly_capacities (
    week_start DATE PRIMARY KEY NOT NULL,
    capacity INTEGER NOT NULL CHECK (capacity >= 0)
);
