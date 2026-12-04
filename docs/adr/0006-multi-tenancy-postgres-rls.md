# ADR 0006: Multi-tenancy via Postgres Row-Level Security

Status: Accepted

Narrowed by ADR 0019: this applies to Postgres deployments (`TPT_DATABASE_URL` set). The default is local single-user mode, which has one fixed tenant.

## Context
Spec §16 has the open question of how to isolate tenants: separate databases or Row-Level Security. Spec §16 recommends RLS in one database.

## Decision
Use Postgres Row-Level Security on every tenant-scoped table, keyed on `tenant_id`. The application sets the tenant on each connection from the validated JWT claim. Cross-tenant read and write attempts must fail under tests (todo.md, Persistence).

## Schema detail (migrations 001 to 008)
Spec §8 puts `tenant_id` only on `projects`. RLS needs the key on every tenant-scoped table, so each child table carries its own `tenant_id NOT NULL`. This is denormalised on purpose: the policy stays a single equality check with no join. The app sets the tenant per transaction with `SET LOCAL app.tenant_id`. The policy fails closed: an unset tenant matches no rows.

`FORCE ROW LEVEL SECURITY` applies the policy even to the table owner. The app role must not own the tables, and migrations run under a separate role.

## Consequences
- The database role the app connects as must not own the tables or have BYPASSRLS. The migration role is separate.
- `scripts/check-migrations.sh` fails if a tenant table lacks RLS, ENABLE, FORCE or the policy. It runs in CI.
- RLS policy tests are required. Their absence blocks Phase 1 exit.
- The security review of RLS and tenant isolation is a Phase 1 item (todo.md, Security).
