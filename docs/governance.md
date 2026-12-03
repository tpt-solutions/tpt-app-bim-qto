# Governance notes

These are the repository settings that do not live in files. An admin on the GitHub org applies them.

## Branch protection on `master`

- Require a pull request before merging. Require at least one approval.
- Require status checks to pass before merging: the `check`, `npm-licenses` and `web` jobs from `.github/workflows/ci.yml`.
- Require branches to be up to date before merging.
- Block force pushes and deletions.
- Dismiss stale approvals when new commits are pushed.

## CODEOWNERS

`.github/CODEOWNERS` assigns every path to `@tpt-solutions/tpt-solutions`. That slug is a placeholder for the TPT Solutions team. Confirm the real team slug on GitHub before enabling "Require review from Code Owners" on `master`. Security-sensitive paths (auth, persist) and the licence and CI paths are listed on their own lines so they can get separate owners later.

## Licence gates

`cargo deny check` runs on every pull request through CI. The npm licence gate runs the same way. Quarterly re-audit is in todo.md, cross-cutting section.
