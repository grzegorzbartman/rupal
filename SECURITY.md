# Security

Rupal is an alpha test build. Do not run it in production or with data you need to protect.

- The security review of December 2026 and its open items are in `docs/security/`
  (`review-2026-12.md`, `review-2026-12-follow-up.md`). One finding is open: S-05 (HTTPS behind a
  reverse proxy, MEDIUM). No person has reviewed the code yet.
- Report a vulnerability privately through GitHub's "Report a vulnerability" (Security
  advisories) on this repository. Do not open a public issue for it.
- Dependencies are checked with `cargo deny check` (advisories, licenses, sources) in
  `scripts/check.sh`.
