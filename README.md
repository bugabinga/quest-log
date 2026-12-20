# Quest Log

Small local web app for children: daily quests earn EXP; weekly goals unlock rewards.
Parents manage quests, rewards, and settings in the editor UI.

[Quest Log](https://quest.apps.bugabinga.net) runs on klops.

## Weekly planner

Set `TZ` to the household time zone (e.g. `Europe/Berlin`, default UTC).
The first request on or after Monday activates the scheduled week.
Use **Apply this week** for immediate changes.
Drag a quest to **Flexible** or change its day to Flexible, then choose 1–7 completions per week.
Each completion earns the listed EXP, at most once per day.
The EXP budget sets the split, not the reward goal.
The goal flag marks the target on the full weekly EXP bar.
Still earnable counts only remaining dates, even when browsing another day.
Past completions keep their earned EXP, even if a quest is removed.

## Develop

Use `cargo x`. Do not call project build/test commands directly.

```bash
cargo x build   # build binary
cargo x check   # fast typecheck
cargo x fmt     # format
cargo x lint    # quality gate
cargo x test    # unit tests
cargo x verify  # all tests
cargo x serve   # background dev server
cargo x kill    # stop dev server
```

Open <http://localhost:3000>.

Dev server state lives under `target/quest-log/` unless `QUEST_LOG_DATA_DIR` is set.

## Production

Push to `trunk` on `vcs:quest-log`.
[Luci](.ci/pipeline.kdl) checks the change, publishes the image by commit and deploys its digest through [Toad](toad.kdl).
[Maintenance](.ci/maintenance.kdl) can push fixes to the same branch.

Toad mounts volume `data` at `/data`.
Production refuses to create a missing `quests.db`.
Startup applies migrations, so rolling back the image does not roll back the database.

## Runtime config

See `.env.example` and `src/config.rs` for current env vars.

Release builds require `QUEST_LOG_EDITOR_PASSWORD_HASH`.
Generate it with `quest-log editor-password`.

## Current project facts

Do not trust copied module/route lists in docs. Inspect sources:

- commands: `x/src/main.rs`
- routes: `src/main.rs`
- config: `src/config.rs`
- architecture notes: `ARCHITECTURE.md`
- decisions: `documentation/adrs/`
- specs: `documentation/specs/`
