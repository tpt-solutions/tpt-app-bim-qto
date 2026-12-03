# ADR 0008: Measurement rule encoding

Status: Accepted

## Context
Measurement rules for NRM2, CESMM4, MasterFormat and custom standards have to be stored, validated and run. Spec §16 asks whether to use a JSON schema or a custom DSL, and recommends JSON schema.

## Decision
Encode rules as JSON, validated against a JSON schema. The standard definitions (NRM2, CESMM4, MasterFormat) are data files validated against the same schema, and CI validates them. The `Custom` standard uses the same schema. The rule engine lives in `tpt-c-quantities`. This app validates and stores rules and never evaluates a measurement itself.

## Consequences
- Rules are stored in `rule_sets.rules` (JSONB), per spec §8.
- Schema tests must cover invalid and edge-case rules (todo.md, Phase 2).
- A schema change is a versioned change to stored data.
