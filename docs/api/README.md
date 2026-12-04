# HTTP API reference

Matches spec §7 and the routes in `crates/tpt-app-bim-qto-api/src/lib.rs`. Where the implementation
differs from the spec sketch, the difference is noted and recorded in `todo.md`.

Base path: `/api/v1`. All bodies are JSON. Numbers are never currency.

## Authentication

Every route except `GET /health` requires `Authorization: Bearer <token>`. The token is an HS256 JWT
signed with `TPT_JWT_SECRET`. It must carry `sub`, `tenant_id`, `exp`, and `iss` (and `aud` when
`TPT_JWT_AUDIENCE` is set). Expired tokens, wrong `iss` or `aud`, tampered tokens, and `alg: none`
are rejected.

- Missing or invalid token: `401`.
- Auth not configured (`TPT_JWT_SECRET` unset): every protected route returns `401` (fails closed).

Tenant isolation: every project route first checks the project belongs to the token's `tenant_id`.
A project owned by another tenant returns the same `404` as a project that does not exist. Postgres
also enforces this with Row-Level Security (ADR 0006).

## Errors

Every error uses one envelope:

```json
{"error": {"code": "not_found", "message": "no route matches this path"}}
```

| Status | `code` | Meaning |
|---|---|---|
| 400 | `invalid_json` | Body is not valid JSON for the route, or has unknown fields |
| 400 | `invalid_name` | Project name is empty or longer than 200 characters |
| 400 | `invalid_model_key` | `neutral_model_key` is not `s3://bucket/key` |
| 400 | `invalid_rule_set` | Rule set shape is malformed |
| 400 | `missing_parameter` | Compare request has no `with=` query parameter |
| 401 | `unauthorized` | Missing, expired, or invalid bearer token |
| 403 | `forbidden` | The store refused the request for this tenant |
| 404 | `not_found` | No such route, or no such resource for this tenant |
| 405 | `method_not_allowed` | Method not supported on this path; the message says which method to use |
| 409 | `takeoff_not_completed` | Compare requires both takeoffs to be `completed` |
| 413 | `model_too_large` | Neutral model above 64 MiB |
| 422 | `model_not_found` | No object exists at `neutral_model_key` |
| 422 | `invalid_neutral_model` | Object exists but does not parse as a neutral model |
| 422 | `invalid_rule_set` | Rule set has semantic violations (see `violations`) |
| 500 | `internal` | Stored data could not be read back |
| 502 | `object_store_error` | S3 request failed |
| 503 | `object_store_unavailable` | No object store configured |
| 503 | `store_unavailable` | Database not configured or not reachable |

Rule-set validation failures (`422`) also return a `violations` array, one entry per problem, each
with `path` and `message`.

Request bodies are capped at 64 KiB (`MAX_JSON_BODY_BYTES`). Neutral models are never sent in a
request body; they are read from object storage.

## Health

### `GET /health`

No token. Returns `200 {"status":"ok"}`.

## Identity

### `GET /api/v1/me`

Returns the caller: `200 {"sub":"<subject>","tenant_id":"<tenant>"}`.

## Projects

### `POST /api/v1/projects`

Request: `{"name": "Site A"}`. `name` is trimmed, must not be empty, and is at most 200 characters.
Unknown fields are rejected.

Response `201`: `{"id": "...", "name": "Site A"}`.

## Models

Models are neutral models produced by `tpt-app-bim` and stored in S3.

### `POST /api/v1/projects/:pid/models`

Request: `{"neutral_model_key": "s3://bucket/key"}`.

The server checks project ownership first, then fetches the object, parses it into `tpt-c-model`, and
writes the row with the next version number for the project. Versions start at 1 and increase per
project.

Response `201`:

```json
{"id":"...","project_id":"...","name":"...","neutral_model_key":"s3://bucket/key","version":1}
```

### `GET /api/v1/projects/:pid/models`

Returns `200 {"items": [ <model>, ... ]}`, sorted by `version`.

### `GET /api/v1/projects/:pid/models/:mid`

Returns `200 <model>` (metadata only).

## Rule sets

A rule set is `{"name", "standard", "rules"}`. Each rule is
`{"target", "category", "waste"}`:

- `standard`: `NRM2`, `CESMM4`, `MasterFormat`, or `Custom`.
- `target`: `concrete`, `formwork`, `rebar`, `paint`, or `flooring`.
- `category`: non-empty, trimmed, case-insensitive duplicates rejected.
- `waste`: a ratio within the bounds enforced by `tpt-app-bim-qto-rules`.

```json
{"name":"Draft","standard":"NRM2","rules":[{"target":"concrete","category":"wall","waste":0.07}]}
```

### `POST /api/v1/projects/:pid/rules`

Response `201`: `{"id", "project_id", "updated_at", "document": <rule set>}`.
A shape error returns `400`. Semantic errors return `422` with `violations`.

### `GET /api/v1/projects/:pid/rules`

Returns `200 {"items": [ <rule set>, ... ]}`.

### `GET /api/v1/projects/:pid/rules/:rid`

Returns `200 <rule set>`.

### `PUT /api/v1/projects/:pid/rules/:rid`

Replaces the document. Returns `200 <rule set>`. `updated_at` is set by the server.

## Takeoffs

A takeoff runs a rule set against a model and stores measurements and quantities.

### `POST /api/v1/projects/:pid/takeoffs`

Request: `{"model_id": "...", "rule_set_id": "..."}`.

The run is inline (ADR 0014, option A). The response is `201` with the final state. A run that
fails is still `201`, with `"status": "failed"` and a `failure_reason`. Failures are recorded data,
not request errors.

Takeoff object:

```json
{"id":"...","project_id":"...","model_id":"...","rule_set_id":"...",
 "status":"completed","failure_reason":null,"created_at":1700000000,"completed_at":1700000042}
```

Status values: `pending`, `running`, `completed`, `failed`. Transitions are enforced in
`takeoff_status`. A failed takeoff moves back to `pending` only through an explicit retry.

A `running` takeoff past its 15-minute lease is marked `failed` with reason
`interrupted: the takeoff did not finish within its lease`. This sweep runs on list, detail, and
compare reads (ADR 0014).

### `GET /api/v1/projects/:pid/takeoffs`

Returns `200 {"items": [ <takeoff>, ... ]}`.

### `GET /api/v1/projects/:pid/takeoffs/:tid`

Returns the takeoff plus its results:

```json
{ ...takeoff fields...,
  "quantities": [ <quantity>, ... ],
  "measurements": [ <measurement>, ... ] }
```

Quantity (`QuantityResponse`, spec §11). No currency or rate field exists anywhere in the payload:

```json
{"id":"...","element_id":"...","classification":"...","quantity":42.0,"unit":"m2",
 "provenance":{"measurement_id":"...","rule_id":"...","computed_at":"..."}}
```

Measurement (ADR 0013):

```json
{"id":"...","takeoff_id":"...","element_id":"...","classification":"...",
 "value":42.0,"unit":"m2","rule_id":"...","measured_at":1700000000}
```

Every quantity's `provenance.measurement_id` names a stored measurement with the same rule set.

### `GET /api/v1/projects/:pid/takeoffs/:tid/audit`

Read-only audit trail for the takeoff. Returns `200 {"items": [ <audit event>, ... ]}`.

Audit event (`old_value` is `null` for `created`):

```json
{"id":"...","takeoff_id":"...","quantity_id":"...","kind":"created",
 "old_value":null,"new_value":42.0,"changed_by":"<token sub>","changed_at":1700000000}
```

Spec §7 sketches this as `POST`. It is `GET` here because it only reads. Recorded in `todo.md`.

Audit kinds `adjusted` and `overridden` are defined in the schema but have no write path yet
(they depend on the 2D override work).

### `GET /api/v1/projects/:pid/takeoffs/:tid/compare?with=:other`

Diffs two takeoffs. Quantities are matched by `(element_id, unit)`.

Response `200`:

```json
{"takeoff_id":"...","with":"...",
 "added":[{"element_id":"...","unit":"m2","to":42.0}],
 "removed":[{"element_id":"...","unit":"m2","from":40.0}],
 "changed":[{"element_id":"...","unit":"m2","from":40.0,"to":42.0}],
 "unchanged":3}
```

Both takeoffs must be `completed`, or the response is `409 takeoff_not_completed`.

### `POST /api/v1/projects/:pid/takeoffs/:tid/export`

Body: `{"format":"csv"}` or `{"format":"xlsx"}`. Only a completed takeoff can be exported (409 otherwise). Returns `201` with `{"format","key","url","expires_in"}`. The file is written to the export bucket.

Columns, in order:

| Column | Meaning |
|---|---|
| `takeoff_id`, `element_id`, `classification` | Which takeoff, element and classification |
| `quantity`, `unit` | Net value in the SI base unit named by `unit` (no waste) |
| `measurement_id`, `rule_id`, `computed_at` | Provenance: the stored measurement, the rule set, and Unix seconds |
| `rule_code` | The user's own code from the rule that produced the quantity (ADR 0020, 0021). Empty when the rule has none, or when no rule matched and the engine's default waste applied |
| `rule_note` | The note on that rule, under the same conditions as `rule_code` |

There is no money, rate or currency column (spec §1). Text cells that start with `=`, `+`, `-`, `@`, tab or carriage return are guarded with a leading apostrophe, so spreadsheets do not run them as formulas.

The `url` is a relative link, `/api/v1/local-files/<bucket>/<key>`, in local mode (ADR 0019). It is served to the local user only and does not expire. With S3 configured it is a signed URL valid for `expires_in` seconds (900).

## Not yet implemented

These spec §7 routes have no handler yet. They appear here so the contract is visible.

| Route | Blocked on |
|---|---|
| `POST /api/v1/projects/:pid/2d-takeoffs` | S3 upload and PDF/DXF parsing (Phase 4) |
| `GET /api/v1/projects/:pid/2d-takeoffs/:tid` | Phase 4 |
| `POST /api/v1/projects/:pid/2d-takeoffs/:tid/measurements` | Phase 4 |

Requests to these paths return `404` today.
