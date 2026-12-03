# ADR 0018: 3D viewer renders WebGL with three.js

Status: Accepted (2026-12-04).

## Context
Spec §9 asks for a WebGL or WebGPU renderer that consumes glTF from `tpt-c-gltf` through the
`tpt-app-bim` API, with element selection that links to quantity rows (todo.md, 3D viewer).
`tpt-app-bim` serves `GET /api/v1/projects/:pid/models/:mid/gltf` and the element index
`GET .../elements`, where a node's `index` is its element (tpt-app-bim ADR-0018).

## Decision
- **WebGL**, not WebGPU. WebGL runs in every current browser without a flag, so the viewer does
  not depend on WebGPU support.
- **three.js 0.187.0**, pinned exactly like the other frontend dependencies. It is MIT, has no
  dependencies of its own, and the npm licence gate passes it. `GLTFLoader` and `OrbitControls`
  come from its `examples/jsm` tree.
- Selection maps a picked object to its glTF node through the loader's `parser.associations`,
  then to the element through the `/elements` index. The mapping is pure code in
  `src/lib/viewer.js`, with unit tests.
- The viewer holds no geometry or quantity logic. Quantities come from the latest completed
  takeoff through the existing takeoff API.

## Consequences
- The viewer reads `parser.associations`, which is a three.js internal rather than a documented
  API. A three.js upgrade must re-check it. The selection test in the browser catches a break.
- Each request sends the app's bearer token to the `tpt-app-bim` base URL. That base URL is set in
  the viewer page and is empty (same origin) by default. Both services take the same JWT (ADR 0003),
  but the tpt-app-bim server must allow the app's origin (CORS) when the base URL differs.
- The model id is assumed to be the same in this app and in `tpt-app-bim`. That is not yet
  confirmed (todo.md, sibling dependency confirmation).
- Large-model performance is not measured yet. A fixture-based performance test is still open.
