# ADR 0006: Multi-tenancy via Postgres Row-Level Security

Status: Accepted

## Context
Spec §16 has the open question of how to isolate tenants: separate databases or Row-Level Security. Spec §16 recommends RLS in one database.

## Decision
Use Postgres Row-Level Security on every tenant-scoped table, keyed on `tenant_id`. The application sets the tenant on each connection from the validated JWT claim. Cross-tenant read and write attempts must fail under tests (todo.md, Persistence).

## Consequences
- The database role the app connects as must not own the tables or bypass RLS. The migration role is separate.
- RLS policy tests are required. Their absence blocks Phase 1 exit.
- The security review of RLS and tenant isolation is a Phase 1 item (todo.md, Security).
