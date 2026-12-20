# Maintenance

Luci runs [the maintainer](task.md) Tuesday and Friday at 19:23 UTC and on changes to its prompt, job definition or tool image.
It can write the whole repository.
A normal push to `trunk` starts checks and deployment, not another maintenance run.

Inspect `ssh ci agents quest-log --since 7d` and `ssh ci session FULL_RUN_ID` as a repository writer.
Verify a reported landing against `trunk` and the resulting deployment.
A successful conversation alone proves neither.
Before resuming an interrupted run, check whether its push already landed.
