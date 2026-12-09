# Contributing

Rupal was written by AI agents (Claude Code) directed by one owner; see `README.md` "How Rupal
was made". Contributions from people and agents follow the same rules.

1. Read `README.md` (build, test, repository layout) and the guide of your area in
   `docs/guides/`.
2. Write the test or the golden fixture first. Golden fixtures come from PHP Drupal 12.0.0-rc1
   (`reference/`, `docs/guides/`).
3. Run `scripts/check.sh` before each commit; it must end with "all checks passed". The check
   without Drupal files is `scripts/check.sh --standalone`.

By contributing you agree that your contribution is licensed under AGPL-3.0-or-later
(`LICENSE`). Be respectful: the [Contributor Covenant 2.1](https://www.contributor-covenant.org/version/2/1/code_of_conduct/)
is the code of conduct of this project.
