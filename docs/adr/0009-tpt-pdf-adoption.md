# ADR 0009: tpt-pdf adoption

Status: Accepted. Option (a): fork under `tpt-solutions` and consume it as a git dependency pinned to a commit.

## Context
`tpt-pdf` (MIT OR Apache-2.0, `github.com/tpt-solutions/tpt-pdf`) is the candidate PDF engine (ADR 0002). Its upstream tree failed the spec §5 policy in the review recorded in todo.md. The working copy at `C:\Programming\2 WIP\tpt-pdf` has the fixes, but they are uncommitted and not pushed.

Failures found and their state:

| Problem | Fix | State |
|---|---|---|
| `zopfli` (Apache-2.0 only) via `zip` default `deflate` | `zip` with `deflate-flate2` in `tpt-pdf-intelligence` | Done in working copy. Stored entries are used for XLSX export. |
| `ring` via `rcgen` default features | Self-signed cert built in DER, `rcgen` removed | Done. `openssl x509` and `openssl verify` accept the output. |
| `flagset` via `der` default features (digital signatures) | Dropping `x509-cert` and `rcgen` removes it | Done for the library scope. Confirm on the next `cargo deny` run after push. |
| `cbindgen` (MPL-2.0, build-time) in capi | Build dependency removed | Done. |
| `lopdf` 0.33 advisory RUSTSEC-2026-0187 | Upgrade to 0.42 or later, or a depth-capped fork | **Open.** Blocks any PDF parse in Phase 4. |
| `winit` and `wgpu` stack in viewer | Declared and unused; removed | Done. Viewer is out of scope. |

## Decision
**(a) Fork under `tpt-solutions` with our patches, consumed as a git dependency pinned to a commit.** Upstream fixes stay easy to pull. Option (b), vendoring selected crates, is the fallback and is not used.

Source: `https://github.com/tpt-solutions/tpt-pdf.git`, branch `master`. It is allowed in `deny.toml` `[sources] allow-git`.

The pin is not set yet. The license fixes sit uncommitted in the local working copy `C:\Programming\2 WIP\tpt-pdf`, so the pin can only name a commit once those fixes are pushed. No `tpt-pdf` crate is added to `Cargo.toml` until then, because `cargo deny` would fail on the unpatched upstream commit `e2ad4be`.

## Consequences
- Pushing the `tpt-pdf` working copy is a prerequisite for the pin. Then add `tpt-pdf-core` (and the other crates Phase 4 needs) to `[workspace.dependencies]` with `git`, `rev` and the pinned commit.
- The `lopdf` upgrade is a separate change and needs its own test pass.
- Behaviour changes to review before push: `DigitalSigner::new(cert, KeyPair)` removed; XLSX entries are stored (larger files).
