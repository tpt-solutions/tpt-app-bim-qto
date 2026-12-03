# ADR 0016: Export writers for takeoff quantities

Status: Accepted (2026-12-04)

## Context

Spec §7 and §11 require CSV and XLSX export of takeoff quantities. Spec §8 and the todo rule
"exports go to S3 only, never local disk" require the file to be stored in object storage.
The spec names `tpt-c-csv` and `tpt-c-xlsx` as the writers.

Checked against the pinned sibling revision `ec0a478`:

- `tpt-c-csv` reads and writes cost databases (`CostRateRow`, `CostDatabase`). Those carry rates
  and money. Spec §1 forbids money in any export.
- `tpt-c-xlsx` exposes `write_table` and `write_estimate`, which take a file path. Its
  `write_estimate` writes `Money` totals. No function returns bytes.

## Decision

- CSV and XLSX are written in this crate, in `tpt-app-bim-qto-api::export` and
  `tpt-app-bim-qto-api::xlsx`. Both return bytes. Nothing touches local disk.
- The columns are fixed: `takeoff_id, element_id, classification, quantity, unit,
  measurement_id, rule_id, computed_at`. There are no money, rate, or currency columns.
- The XLSX container stores entries uncompressed (ZIP method 0). That avoids a DEFLATE
  dependency, which needs a licence check in `docs/deps.md`. The CRC-32 is implemented in the
  crate (about 10 lines). No new dependencies are added.
- CSV guards formula injection. Text cells starting with `=`, `+`, `-`, `@`, tab or carriage
  return get a leading `'`. Element ids come from the model and are not trusted.
- The route is `POST /api/v1/projects/:pid/takeoffs/:tid/export` with `{"format":"csv"|"xlsx"}`.
  It returns 201 with `key`, a presigned GET `url`, and `expires_in` (900 s). Only completed
  takeoffs export (409 otherwise). Exports go to the bucket named by `TPT_S3_EXPORT_BUCKET`.
  Without it the route returns 503.
- Object keys are `exports/<tenant>/<project>/<takeoff>/<unix-secs>-<nonce>.<ext>`. The nonce
  comes from `std::collections::hash_map::RandomState`, so two exports in the same second, on
  different replicas, do not overwrite each other.

## Consequences

- `tpt-c-csv` and `tpt-c-xlsx` are not used. A later change upstream (a bytes-returning writer
  for quantities) could replace these modules. The byte layout is covered by tests.
- Verification: the XLSX output was opened with `openpyxl` (zip intact, all parts present, quantity
  and computed_at read as numbers, formula-looking text kept as text). The CSV output has unit
  tests for quoting and formula guarding.
- Files are larger than DEFLATE output. The export size is bounded by the quantity count, so this
  is acceptable for now.
- Not verified in Excel or LibreOffice itself. Only `openpyxl` has read the file.
