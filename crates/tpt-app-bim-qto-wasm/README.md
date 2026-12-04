# tpt-app-bim-qto-wasm

WebAssembly bindings for the tpt-app-bim-qto frontend (spec §9). The crate exposes the rule-set validator from `tpt-app-bim-qto-rules` to JavaScript, so the rule builder can give feedback while the user types.

The frontend holds no validation logic of its own. The bindings run the same Rust code as the API, so the messages in the browser match the server's 400 and 422 responses.

## Status

The four functions below are implemented. The rule builder in [`apps/tpt-app-bim-qto-web`](../../apps/tpt-app-bim-qto-web/) loads them through `src/validator.js`. The loader expects the wasm-pack output at `src/wasm/`, which the repo's build does not produce yet, so the app runs without live validation until that step is added (see [todo.md](../../todo.md)).

## Exported functions

Every function returns a JSON string, so no JavaScript-side types cross the boundary. Parse the result with `JSON.parse`.

| Function | Returns |
|---|---|
| `validate_rule_document(text)` | One of three shapes, described below. |
| `standards()` | A JSON array of standard names in display order, for example `["NRM2","CESMM4",...]`. |
| `targets()` | A JSON array of `{"target","engine_method"}`. `engine_method` is the `tpt-c-quantities` builder for that target (`QuantityRules::with_*_waste`). |
| `limits()` | `{"max_rules","max_category_chars","max_name_chars"}`, so the UI can show limits before the user reaches one. |

`validate_rule_document` takes a named rule-set document, `{"name","standard","rules"}`, and returns one of:

- `{"ok":true,"name":...,"standard":...,"rules":N}` when the document is valid.
- `{"ok":false,"error":"malformed","message":...}` when the JSON shape is wrong. This matches the API's 400.
- `{"ok":false,"error":"invalid","violations":[{"path":...,"message":...}]}` when the values break a rule. This matches the API's 422. Each `path` is a JSON path such as `rules[2].waste`.

## Usage

In the browser, after the module is initialised:

```js
import init, { validate_rule_document, limits } from "./tpt_app_bim_qto_wasm.js";

await init();

const result = JSON.parse(validate_rule_document(editorText));
if (!result.ok && result.error === "invalid") {
  for (const v of result.violations) {
    showError(v.path, v.message);
  }
}
```

## Building

The crate targets `wasm32-unknown-unknown` and builds as both `cdylib` and `rlib`.

```sh
rustup target add wasm32-unknown-unknown
cargo build -p tpt-app-bim-qto-wasm --target wasm32-unknown-unknown --release
```

Generating the JavaScript glue needs the `wasm-bindgen` CLI. Its version must match the `wasm-bindgen` crate pinned in `Cargo.lock`, or the generated glue and the binary can disagree.

## Design notes

- **One source of truth.** Validation lives in `tpt-app-bim-qto-rules`. This crate only formats results as JSON.
- **No serde.** The JSON is written by hand, with string escaping done in the crate (ADR 0011).
- **No boundary crossing for money.** The bindings expose rule sets and limits only. Rates and currency are out of scope (spec §1).

## Testing

```sh
cargo test -p tpt-app-bim-qto-wasm
```

The tests run on the host target. They check the JSON shapes that the frontend depends on.

## Licence

Dual-licensed under MIT OR Apache-2.0. See [LICENSE-MIT](../../LICENSE-MIT) and [LICENSE-APACHE](../../LICENSE-APACHE).

See [CHANGELOG.md](CHANGELOG.md) for release history.
