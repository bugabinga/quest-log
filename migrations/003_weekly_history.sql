-- The quest ID is historical, not a foreign key. Quest IDs are never reused
-- by the app. Deleting a quest must not delete its earned EXP.
CREATE TABLE quest_completions_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    quest_id INTEGER NOT NULL,
    completed_date DATE NOT NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    quest_title TEXT,
    earned_exp INTEGER,
    is_estimate BOOLEAN NOT NULL DEFAULT FALSE,
    UNIQUE (quest_id, completed_date)
);

INSERT INTO quest_completions_history
    (id, quest_id, completed_date, created_at, quest_title, earned_exp, is_estimate)
SELECT c.id, c.quest_id, c.completed_date, c.created_at, q.title, q.exp_value, q.id IS NOT NULL
FROM quest_completions c LEFT JOIN quests q ON q.id = c.quest_id;

DROP TABLE quest_completions;
ALTER TABLE quest_completions_history RENAME TO quest_completions;
CREATE INDEX idx_quest_completions_date ON quest_completions(completed_date);

-- A goal stays in effect until changed. Nothing is known before the first entry.
CREATE TABLE weekly_goals (
    week_start DATE PRIMARY KEY NOT NULL,
    exp_goal INTEGER NOT NULL CHECK (exp_goal >= 0)
);
