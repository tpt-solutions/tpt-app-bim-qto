# ADR 0005: Frontend stack is SolidJS and Vite

Status: Accepted

## Context
Spec §9 allows SolidJS or vanilla TypeScript with custom reactive primitives, built with Vite (MIT). The frontend has a drag-and-drop rule builder, a results table with side panels, and a 3D viewer. It also calls the WASM bindings.

TypeScript is Apache-2.0 only, so `typescript` fails the npm licence gate. Spec §0 bans it. The sibling `tpt-app-bim-web` already took this route.

## Decision
Use SolidJS (MIT) on Vite (MIT), in plain JavaScript with JSDoc types and `solid-js/h` (no JSX compiler). Build the WASM crate with `wasm-bindgen`. Gate the npm tree with `scripts/check-npm-licenses.sh`, which checks dev dependencies too. Pin the same versions as the sibling: `solid-js` 1.9.19 and `vite` 7.3.8.

## Consequences
- The web app is `apps/tpt-app-bim-qto-web`. It is a skeleton: it shows the server's `/health` status. The CI web job runs once `package.json` exists.
- The 2D viewer uses the `tpt-pdf` path from ADR 0002. Client-side PDF.js is not used.
- Any TypeScript in the frontend needs a policy exception from the spec author. This is not decided here.
