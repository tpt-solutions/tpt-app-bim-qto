# ADR 0004: S3 client is in-house SigV4 over hyper

Status: Accepted

Narrowed by ADR 0019: S3 is optional. Without `TPT_S3_ENDPOINT`, files are stored on local disk.

## Context
Neutral models, PDFs and exports live in S3-compatible storage, never on local disk (spec §8). The usual AWS SDK pulls in a large tree, and the tree has licences this project has to check. The request-signing part is small.

## Decision
Write a minimal SigV4 signer over `hyper`. It covers presign, GET and PUT only. Use `hmac` and `sha2` (both MIT OR Apache-2.0). Test against the AWS published SigV4 test vectors. Run an integration test against MinIO.

## Implementation status
- `tpt-app-bim-qto-persist::sigv4`: header signing (`sign`) and query presigning (`presign`). Both match AWS documented vectors.
- `tpt-app-bim-qto-persist::object_store`: GET, PUT and DELETE over hyper, plus `presigned_get_url`. Plain HTTP only, path-style addressing.
- Tests: the loopback fake store recomputes each signature from the request it received and returns 403 on a wrong secret. MinIO is not run yet.

## Consequences
- We own the signing code. It needs a security review before merge (todo.md, Security).
- Presigned URL expiry and scope need their own review (todo.md, Security).
