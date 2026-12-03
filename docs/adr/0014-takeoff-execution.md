# ADR 0014: How takeoff jobs are executed

Status: Accepted (option A, tenant-scoped). Supersedes the proposal of the same number.

## Context
`POST /api/v1/projects/:pid/takeoffs` runs the job inside the request. It moves the takeoff
`pending → running → completed | failed`, and responds with the final state. That is simple and
it works for small models. It has two gaps:

1. If the process dies, or a repo call fails mid-run, the takeoff stays `running`. Nothing moves
   it on, and the client sees no failure.
2. A large model holds the request open for as long as the engine takes.

A background worker would fix both, but it has to find pending jobs. Takeoffs are tenant-scoped
under row-level security (ADR 0006), so a worker that scans every tenant's jobs has to bypass RLS.
That is a new trust boundary, and it should not be added by accident.

## Options
A. **Inline plus a tenant-scoped recovery sweep.** Keep the run in the request. Before a tenant
   reads takeoffs (list, detail, compare), fail that tenant's `running` takeoffs older than the
   lease. Fixes gap 1. Does not fix gap 2. No cross-tenant access.

B. **Worker with a privileged claim.** `POST` inserts a `pending` row and returns 202. A worker
   claims pending jobs with `FOR UPDATE SKIP LOCKED` through a `SECURITY DEFINER` function that runs
   as a dedicated role. That role sees all tenants, so the function must return only the claimed
   job's id and tenant, and the worker sets `app.tenant_id` before each action. Fixes both gaps.
   Adds a privileged database role that has to be reviewed.

C. **Worker per tenant.** Loop over tenants and run each one under RLS. Needs a tenant list, and
   that list is itself cross-tenant data.

## Decision
Option A, with one change from the first draft. The draft ran the sweep at server start and on a
timer. Both would scan every tenant's rows, which is the cross-tenant access this ADR avoids. The
sweep now runs only for the tenant making the request, on the reads that expose takeoff status.

- The lease is `TAKEOFF_LEASE_SECS` = 15 minutes (`tpt-app-bim-qto-api`). A takeoff that runs
  longer than that inside one request is a bug, not a slow job.
- A swept takeoff is `failed` with reason `interrupted: the takeoff did not finish within its
  lease`. It is never silently retried; `retry()` is still explicit.
- A takeoff that nobody reads stays `running` until someone does. That is acceptable: nothing
  downstream reads it without going through these routes.

Option B remains the path if takeoffs routinely run longer than a request should. C is rejected.

## Consequences
- The stuck-job risk is covered for every tenant who reads their takeoffs.
- Long models still tie up a request. That is gap 2, and it stays open until B is built.
- Claim-function review under B is still required when B is built: it is the one place where RLS
  would be deliberately bypassed, and it needs a test that it returns no tenant data beyond the
  claimed job.
