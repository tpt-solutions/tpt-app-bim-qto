# Rule templates

Rule templates are starting points for a rule set. Each one is a JSON document with a name, a standard and a list of waste rules. You load one into the rule builder, adjust the ratios, and save it to a project.

Audience: estimators and project staff who set waste allowances, and developers who add templates.

## Files here

| File | What it is |
|---|---|
| [tpt-building-elements.json](tpt-building-elements.json) | A starter for common building elements. Covers all five targets, and every rule has a note. |
| [custom-starter.json](custom-starter.json) | A minimal starter, one rule per target. Use it when you want a blank layout to fill in. |
| [tpt-rules.schema.json](tpt-rules.schema.json) | JSON Schema for the format. Point your editor at it for autocomplete and inline checks. |

## Licence

The template files and the schema are released under MIT OR Apache-2.0, like the rest of the repository. You may copy and change them freely.

The templates contain **no** text, codes or titles from NRM2, CESMM4, MasterFormat or any other third-party standard. Those standards are copyrighted, and their licences restrict copying and use in software. A template that needs a standard's codes must get them from the user's own licensed copy (see *Mapping to your standard* below).

The waste ratios in the starters are example values. They are not industry figures. Set them for each project.

## The format

A document has three fields:

```json
{
  "name": "Walls and finishes",
  "standard": "Custom",
  "rules": [
    { "target": "paint", "category": "wall", "waste": 0.1, "note": "Two coats, including roller losses." }
  ]
}
```

| Field | Required | Rule |
|---|---|---|
| `name` | yes | 1 to 200 characters after trimming. |
| `standard` | yes | One of `NRM2`, `CESMM4`, `MasterFormat`, `Custom`. Use `Custom` for TPT templates. |
| `rules` | yes | Up to 500 rules. An empty list is allowed. |

Each rule has these fields:

| Field | Required | Rule |
|---|---|---|
| `target` | yes | One of `concrete`, `formwork`, `rebar`, `paint`, `flooring`. |
| `category` | yes | 1 to 100 characters. Matched as a case-insensitive substring of the element's category, so `wall` also matches `Interior wall`. |
| `waste` | yes | A ratio from 0 to 1. `0.07` means 7 per cent. Not a percentage. |
| `code` | no | Your own code from your licensed standard, up to 50 characters. Stored as text and never checked against a code list. |
| `note` | no | Why the waste applies, up to 500 characters. Stored with the rule and shown in the rule builder. |

Rules are checked in order. When two rules match the same element and target, the first one wins. Put the most specific category first.

Two rules with the same target and the same category (ignoring case) are refused. Leave out an optional field instead of sending it empty: an empty `code` or `note` is an error.

Unknown fields are refused, so a typo such as `wastes` fails on save rather than being ignored.

### Versions

The format has no version field yet. The optional `code` and `note` fields were added in ADR 0020. Older rule sets without them still load unchanged, and a rule set that uses them is not readable by an older build of the server. When the format changes again, the change will be recorded as a new ADR.

## Mapping to your standard

When an estimator uses NRM2, CESMM4 or MasterFormat codes, the codes belong to that estimator's licensed copy of the standard. Put them in `code`:

```json
{ "target": "concrete", "category": "slab", "waste": 0.05, "code": "C25/30", "note": "Pour loss on ground slabs." }
```

The app stores the code with the rule and does not look it up, so it works with any standard the estimator licenses, and it never holds the standard's text. The code is shown in the rule builder, and the quantity export carries it in the `rule_code` and `rule_note` columns (ADR 0021).

## Adding a template

1. Write the JSON file in this folder. Give it a clear name and a `note` on each rule.
2. Run `cargo test -p tpt-app-bim-qto-rules`. The test `every_template_parses_against_the_schema` parses every file here and fails on any error.
3. Check the file against [tpt-rules.schema.json](tpt-rules.schema.json) in your editor.
4. Say in the pull request who wrote the waste values, and whether they are examples or checked figures.

## Limits of the format

The engine (`tpt-c-quantities`) supports five waste targets. A template cannot target anything else yet, such as masonry, plaster or roofing. Adding a target needs a change in `tpt-c-quantities`, which is a separate repository.
