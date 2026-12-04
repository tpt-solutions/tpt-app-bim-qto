# ADR 0020: Rule format adds optional `code` and `note`; TPT templates are our own

Status: Accepted (2026-12-04). Extends ADR 0008. Keeps the five waste targets and the matching rules.

## Context

Estimators need to tie a waste rule to their own licensed standard (NRM2, CESMM4, MasterFormat), and to say why a waste ratio applies. The format had neither. The standards are copyrighted and the repository is MIT OR Apache-2.0, so the app cannot ship their codes or text (see the templates README). Users must bring their own codes.

## Decision

1. **Two optional fields on each rule.**
   - `code`: the user's own code, 1 to 50 characters after trimming. Opaque text. The app never checks it against a standard's code list.
   - `note`: a plain-language reason for the waste, 1 to 500 characters after trimming.
2. **Optional means absent, not empty.** The serializer omits a field that is unset. An empty or blank value is refused with a 422 at that path, so a rule has one canonical form.
3. **Older rule sets still load.** Stored rows without the fields parse as before. A rule set that uses the fields cannot be read by a build from before this ADR, because unknown fields are refused. That is an accepted cost, and the templates README says so.
4. **Rule builder carries both fields.** The web `rule-model` sends them only when they carry text, and keeps them on load, so a save never drops them. Without this, the first save after a load would silently lose data.
5. **The engine mapping is unchanged.** `to_quantity_rules` reads only target, category and waste, so the annotations cannot change a quantity. A test pins this.
6. **Our own starter templates.** `docs/rule-templates/tpt-building-elements.json` covers all five targets, with a note on every rule. Its waste values are examples. A JSON Schema (`tpt-rules.schema.json`) documents the format for editors.
7. **WASM limits report the new maxima** (`max_code_chars`, `max_note_chars`), so the builder can show them before the server refuses a save.

## Consequences

- The export writes `code` and `note` as `rule_code` and `rule_note` (ADR 0021).
- The format still has five waste targets. Masonry, plaster and roofing need `tpt-c-quantities` support first, in its own repository.
- The format has no version field. Adding one is worth doing before a second format change.

## Alternatives considered

- **A full code list per standard, bundled with the app.** Rejected: the standards' text is copyrighted and their licences restrict software use (see the templates README).
- **A required `code` field.** Rejected: most rules are written by TPT or by a user with no standard in use.
- **Free-form extra fields (`extra` object).** Rejected: no validation, and no way to tell a typo from data.
