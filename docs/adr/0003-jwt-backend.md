# ADR 0003: JWT backend

Status: Proposed. The crate is not in the tree yet. It is verified when `tpt-app-bim-qto-auth` adds it.

## Context
Spec §8 and todo.md Phase 1 need JWT validation: signature, expiry, issuer and audience, then extraction of `tenant_id` and user identity. Spec §4 lists `jsonwebtoken` (MIT). `ring` is banned, and `jsonwebtoken`'s default crypto backend uses `ring`.

## Decision
Use `jsonwebtoken` with the `rust_crypto` feature. Confirm with `cargo tree -i ring` that `ring` is absent before the crate merges. Keep the default features off.

## Consequences
- `rust_crypto` pulls RustCrypto crates. Their licences are MIT OR Apache-2.0 and need a `cargo deny` pass.
- The issuer and key setup (HS256 or asymmetric, and the issuer service) are open. The sibling `tpt-app-bim` has ADR 0006 (HS256 for phase 1) and ADR 0009 (Supabase Auth issuer). Decide here before the auth crate lands.
