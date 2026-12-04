# tpt-app-bim-qto-rules

Measurement rule sets for tpt-app-bim-qto. This crate defines the JSON format for a rule set, validates it, maps it onto the waste rules of `tpt-c-quantities`, and runs a takeoff over a neutral model.

The measuring itself is done by `tpt-c-quantities`. This crate only checks the rules and chooses which numbers to keep. Measurement and classification logic does not belong here ([ADR 0008](../../docs/adr/0008-measurement-rule-encoding.md)).

## Status

Work in progress. Rule sets, validation and the takeoff runner are implemented. Gross totals are computed in the engine but not stored yet.

## Rule set format

A rule set names a standard and lists waste overrides:

```json
{"standard":"NRM2","rules":[{"target":"concrete","category":"wall","waste":0.07}]}
```

- **`standard`**: `NRM2`, `CESMM4`, `MasterFormat` or `Custom`.
- **`target`**: `concrete`, `formwork`, `rebar`, `paint` or `flooring`. Each maps to one waste override in `tpt-c-quantities`.
- **`category`**: trimmed, non-empty, at most 100 characters.
- **`waste`**: a ratio from `0.0` to `1.0`.

A set holds at most 500 rules (`MAX_RULES`). A named document (`Document`) adds a `name` of at most 200 characters (`MAX_NAME_CHARS`).

## What it contains

| Item | Purpose |
|---|---|
| `parse`, `to_json` | Read and write a `RuleSet`. |
| `parse_document`, `document_json` | The same for a named `Document`. |
| `RuleSet`, `Rule`, `Standard`, `Target` | The validated types. |
| `to_quantity_rules` | Builds the `tpt_c_quantities::QuantityRules` the engine uses. |
| `waste_for` | Looks up the waste ratio for a target and category. |
| `RuleError` | `Malformed` for bad JSON or field types, or `Invalid` with one `Violation` per semantic problem. |
| `takeoff::run` | Runs a rule set over a `tpt_c_model::Project` and returns one `Measurement` per element quantity. |
| `takeoff::unit_of` | The SI base unit for each quantity kind. |
| `takeoff::UNCLASSIFIED` | The classification used when an element has none. |

## Usage

```rust
use tpt_app_bim_qto_rules::{parse, to_quantity_rules, waste_for, Target};

let text = r#"{"standard":"NRM2","rules":[{"target":"concrete","category":"wall","waste":0.07}]}"#;
let set = parse(text)?;

assert_eq!(waste_for(&set, Target::Concrete, "wall"), Some(0.07));
let engine_rules = to_quantity_rules(&set);
```

Running a takeoff:

```rust
use tpt_app_bim_qto_rules::takeoff;

let measurements = takeoff::run(&project, &set, "rs-1");
for m in &measurements {
    println!("{} {} {} {}", m.element_id, m.classification, m.quantity, m.unit);
}
```

`quantity` is the net value, before waste. Each measurement carries the `rule_id` of the set that produced it.

## Validation

`parse` returns a `RuleError` in two stages:

1. **`Malformed`.** The JSON is not valid, a field is missing or unknown, or a value has the wrong type.
2. **`Invalid`.** The shape is correct but the values break a rule. Each problem is a `Violation` with the JSON path it refers to, for example `rules[2].waste`. The list is never empty.

The WASM bindings (`tpt-app-bim-qto-wasm`) call the same functions, so the rule builder in the browser reports the same errors as the server's 400 and 422 responses.

## Design notes

- **Engine, not logic.** `tpt-c-quantities` does the measuring and waste arithmetic. This crate maps rules onto it.
- **No money.** Measurements carry units and values. Rates and currency are out of scope (spec §1).
- **Bounded input.** Rule counts, category lengths and document names all have limits, so stored JSON and validation stay bounded.
- **No serde.** The JSON is read and written with `nanojson` (ADR 0011, ADR 0012).

## Testing

```sh
cargo test -p tpt-app-bim-qto-rules
```

`tests/templates.rs` parses every JSON file in [`docs/rule-templates/`](../../docs/rule-templates/) against the schema, so a template that drifts from it fails the build.

## Licence

Dual-licensed under MIT OR Apache-2.0. See [LICENSE-MIT](../../LICENSE-MIT) and [LICENSE-APACHE](../../LICENSE-APACHE).

See [CHANGELOG.md](CHANGELOG.md) for release history.
