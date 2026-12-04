# tpt-app-bim-qto-web

The frontend for tpt-app-bim-qto: sign-in, projects, rule sets and the rule builder, takeoff submission and results, version comparison, and a 3D viewer for neutral models. It is a SolidJS app built with Vite.

The frontend holds no measurement or quantity logic. Those live in `tpt-construction` and reach the browser through the server's API and the WASM bindings in [`tpt-app-bim-qto-wasm`](../../crates/tpt-app-bim-qto-wasm/). The app never shows money, rates or currency ([spec §1](../../spec.txt)).

## Stack

- **Plain JavaScript with JSDoc.** TypeScript is Apache-2.0 only and banned by the dependency policy ([ADR 0001](../../docs/adr/0001-license-policy.md)).
- **SolidJS 1.9** ([ADR 0005](../../docs/adr/0005-frontend-stack.md)). Components use `solid-js/h`, so no JSX compiler is needed.
- **Vite 7** for the dev server and the production build.
- **three.js** for the 3D viewer ([ADR 0018](../../docs/adr/0018-3d-viewer-webgl-three.md)).
- **Node 22 or later.**

## Running

From this directory:

```sh
npm install
npm run dev       # http://localhost:5173
```

The dev server proxies `/api` and `/health` to `http://127.0.0.1:8080`, so start the backend first:

```sh
cd ../..
TPT_STORE=memory TPT_BIND_ADDR=127.0.0.1:8080 cargo run -p tpt-app-bim-qto-server
```

Sign-in needs a valid HS256 token, which the server checks against `TPT_JWT_SECRET` (see the [server README](../tpt-app-bim-qto-server/README.md)).

## Scripts

| Script | What it does |
|---|---|
| `npm run dev` | Vite dev server with the API proxy. |
| `npm run build` | Production build to `dist/`. |
| `npm run preview` | Serves the built `dist/` locally. |
| `npm test` | Runs `node --test` over the unit tests. No browser or test framework is needed. |

## Layout

```
src/
  main.js          Entry point: creates the auth and API clients, renders the app.
  app.js           Top-level component and route switch.
  router.js        Hash router and route guards.
  auth.js          Sign-in state. Owns the access token.
  session.js       Session handling and sign-out on 401.
  api.js           Fetch wrapper for the JSON API.
  bim-api.js       Neutral-model endpoints (glTF and element list).
  takeoff-api.js   Takeoff submission, status polling and results.
  validator.js     Loads the WASM rule validator in the background.
  rule-model.js    Rule-builder model.
  settings.js      Selected project and optional tpt-app-bim base URL, kept in sessionStorage.
  screens/         Login, projects, project, rule sets, rule builder, takeoffs.
  views/           Submit, Results, Compare and Viewer.
  lib/             Pure logic (API helpers, formatting, routes, rules, compare, provenance,
                   local projects, session) with a test beside each module.
  styles.css
test/              Tests for the router, validator, auth, API, formatting and viewer.
```

## Behaviour

- **Project selection.** The selected project id is kept in `sessionStorage`, so it lasts for the tab only.
- **Validation.** The rule builder calls the WASM validator on each edit. Its messages match the server's 400 and 422 responses. The app is usable while the validator loads.
- **3D viewer.** Loads glTF from `/api/v1/projects/:pid/models/:mid/gltf`, one node per element. The base URL is the same origin unless a tpt-app-bim base is set in settings.

## Known gaps

- **WASM validator build.** `src/validator.js` loads `./wasm/tpt_app_bim_qto_wasm.js`. The repo's build does not run `wasm-pack` yet, so that file is missing unless it is copied in by hand. Until then the rule builder works without live validation, and the server still validates on save.
- **No browser tests.** There is no E2E harness. The tests cover the pure logic and the router.

## Testing

```sh
npm test
```

Tests live beside the code in `src/lib/*.test.js` and in `test/`.

## Licence

Dual-licensed under MIT OR Apache-2.0. See [LICENSE-MIT](../../LICENSE-MIT) and [LICENSE-APACHE](../../LICENSE-APACHE). The npm dependencies are checked by [`scripts/check-npm-licenses.sh`](../../scripts/check-npm-licenses.sh).
