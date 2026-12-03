# ADR 0010: HTTP stack is hyper directly, not axum

Status: Accepted. This deviates from spec §4, which names axum. The deviation needs the spec author's confirmation.

## Context
Spec §4 names `axum` (MIT). axum 0.8 depends unconditionally on `sync_wrapper`, which is Apache-2.0 only. That violates the hard constraint in spec §0, and no feature flag removes it. `tpt-app-bim` made the same decision in its ADR 0004.

## Decision
Build HTTP on `hyper` 1.x and `hyper-util`, both MIT. Routing is a plain match on method and path, in `tpt-app-bim-qto-api`. Confirm absence with `cargo tree -i sync_wrapper` (empty).

## Consequences
- Routing, extraction and middleware are written by hand until a need justifies more.
- If the spec author prefers axum, the only route is an explicit exception to the hard constraint, which I do not recommend.
