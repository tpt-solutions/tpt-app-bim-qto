# ADR 0015: Takeoff progress is tracked by polling

Status: Accepted

## Context
The frontend shows takeoff progress (todo.md, Frontend: results and audit). The choice is between
polling the takeoff over HTTP and pushing updates over Server-Sent Events (SSE) or WebSocket.

Today a takeoff runs inside its POST request and returns its final state (ADR 0014, option A), so
the UI only sees `pending` or `running` when a takeoff is started elsewhere, or once a background
worker exists (ADR 0014, option B, still open). Progress updates are therefore rare and small: one
status change per takeoff.

SSE does not fit the auth model. The browser `EventSource` API cannot send an `Authorization`
header. The token would have to go in the URL, which leaks it into logs and history, or the app
would need a cookie session. ADR 0003 chose bearer JWTs, so neither option is free.

## Decision
The frontend polls `GET /api/v1/projects/:pid/takeoffs/:tid` every 2 seconds while the takeoff is
`pending` or `running`, and stops at `completed` or `failed`. Polling stops when the view is
left or the chosen takeoff changes. Polling uses the same bearer token as every other request.

## Consequences
- No new endpoint, no streaming transport, and no change to the gateway (ADR 0010).
- Each poll reads the takeoff through the same path as any read, so the 15-minute lease sweep
  (ADR 0014) runs during polling. A stuck `running` takeoff is failed while someone watches it.
- The detail response includes every quantity, which is large for a big model. If polling makes
  that costly, add a lightweight `GET .../takeoffs/:tid/status` that returns only the status fields.
  That is a new route and needs its own ADR section in `docs/api/README.md`.
- Revisit this decision when the background worker lands (ADR 0014, option B). If progress
  becomes a stream of intermediate steps rather than a single status change, SSE with a token
  scheme that works with headers (for example, fetch-based streaming) can be reconsidered.
