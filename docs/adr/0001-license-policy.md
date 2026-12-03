# ADR 0001: License policy

Status: Accepted

## Context
tpt-app-bim-qto is distributed under MIT OR Apache-2.0. An Apache-2.0-only dependency in the tree would make that licence choice invalid for consumers. Spec §0 forbids such dependencies. Spec §0 and §4 cover the Rust tree. todo.md also covers the npm tree.

## Decision
- The output licence is `MIT OR Apache-2.0`. `LICENSE-MIT` and `LICENSE-APACHE` sit at the repository root.
- Allowed licences: MIT, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, Unicode-3.0, Unicode-DFS-2016, CC0-1.0. Dual-licensed `MIT OR Apache-2.0` is allowed because the MIT option is taken.
- Apache-2.0 as a sole licence is banned. MPL, GPL and LGPL are banned.
- Rust: `cargo deny check` enforces this (`deny.toml`).
- npm: `scripts/check-npm-licenses.sh` enforces the same list.

## Consequences
- Some ecosystem crates are excluded. `axum` is one; see [ADR 0010](0010-http-stack-hyper-not-axum.md).
- Every new dependency needs a licence check before it lands. See [CONTRIBUTING.md](../../CONTRIBUTING.md).
