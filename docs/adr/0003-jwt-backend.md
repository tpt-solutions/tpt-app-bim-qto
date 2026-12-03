# ADR 0003: JWT backend is in-house HS256 on hmac and sha2

Status: Accepted. This replaces the earlier draft, which chose `jsonwebtoken`.

## Context
Spec §8 and todo.md Phase 1 need JWT validation: signature, expiry, issuer, audience, then extraction of `tenant_id` and the user identity.

The first draft picked `jsonwebtoken` with the `rust_crypto` feature. Checking that choice showed a conflict. `jsonwebtoken` depends on `serde` and `serde_json`. Spec §4 explicitly bans both ("user preference: compile-time cost too high"). Its default crypto backend, `ring`, is banned by spec §0. Turning off default features removes `ring` but not `serde`.

`tpt-app-bim` faced the same constraint and made the same call in its ADR 0006 (HS256 in Phase 1) and its `tpt-app-bim-auth` crate.

## Decision
- `tpt-app-bim-qto-auth` verifies HS256 tokens with `hmac` and `sha2` (both MIT OR Apache-2.0). Claims are read with `nanojson`. No serde.
- Any `alg` other than `HS256`, including `none`, is rejected. The signature is compared in constant time.
- Required claims: `sub`, `tenant_id`, `exp`. `iss` and `aud` are checked when configured.
- The implementation is ported from `tpt-app-bim-auth` (same owner) and extended with the audience check.
- Issuing tokens is not decided. The sibling's ADR 0009 proposes Supabase Auth as the issuer. Switching to asymmetric keys needs a new ADR.

## Consequences
- We own the verifier. It needs the security review listed in todo.md (Security: JWT validation).
- The shared secret comes from a Kubernetes Secret and must be rotated carefully, since every verifier holds it.
- `serde` stays out of the tree. `cargo tree -i serde` must print nothing.
