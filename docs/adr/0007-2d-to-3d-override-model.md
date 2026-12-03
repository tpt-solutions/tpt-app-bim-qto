# ADR 0007: 2D to 3D override model

Status: Accepted

## Context
A 2D measurement can disagree with the 3D model. Example: "this wall is 45 m², not 42 m² as the model says" (spec §16). Silent replacement would lose the reason for the change.

## Decision
An override is a row in `quantity_audit` with `event_type = 'overridden'`, holding the old and new values, and `changed_by` from the JWT identity. The 3D model value is kept. The override feeds the quantity that downstream export reads. The UI shows the model value and the override side by side.

## Consequences
- Every quantity stays traceable. The audit trail shows where each number came from.
- Export must say which quantities are overridden.
