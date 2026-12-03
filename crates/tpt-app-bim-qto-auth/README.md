# tpt-app-bim-qto-auth

JWT validation for tpt-app-bim-qto. It checks HS256 tokens against one shared secret and returns the claims the service needs: the subject and the tenant.

The validator is written by hand on `hmac` and `sha2`, and reads claims with `nanojson`. No JWT library or serde is involved ([ADR 0003](../../docs/adr/0003-jwt-backend.md), [ADR 0011](../../docs/adr/0011-nanojson-without-derive.md)).

## Status

Phase 1. Tokens are verified with a shared secret. Who issues them is still open (see [todo.md](../../todo.md)).

## What it checks

Checks run in this order, and the first failure is returned:

1. **Shape and size.** Tokens larger than `MAX_TOKEN_LEN` (8 KiB) are rejected before decoding. The token must have three base64url segments.
2. **Algorithm.** The header `alg` must be exactly `HS256`. `none` and every other value are rejected.
3. **Signature.** HMAC-SHA256 is compared in constant time.
4. **Expiry.** `exp` must be after the current time.
5. **Required claims.** `sub`, `tenant_id` and `exp` must be present.
6. **Issuer.** If one is configured, `iss` must match.
7. **Audience.** If one is configured, `aud` must include it.

Errors are `AuthError` values: `Malformed`, `UnsupportedAlg`, `BadSignature`, `Expired`, `MissingClaim`, `WrongIssuer` and `WrongAudience`. Each has a `Display` message.

## What it contains

| Item | Purpose |
|---|---|
| `Validator` | Holds the secret, the optional issuer and the optional audience. `verify(token, now)` returns `Claims`. |
| `Claims` | `sub`, `tenant_id`, `exp` and `iss`. `tenant_id` feeds `app.tenant_id` for row-level security. |
| `AuthError` | Why a token was rejected. |
| `bearer_token` | Pulls the token out of an `Authorization: Bearer` header. |
| `sign_hs256` | Signs a payload. For tests and local tooling only. |
| `b64url_encode`, `b64url_decode` | Base64url without padding. |

## Usage

```rust
use tpt_app_bim_qto_auth::{bearer_token, Validator};

let validator = Validator::new(b"a-secret-of-at-least-32-bytes-long!!")
    .with_issuer("https://issuer.example")
    .with_audience("tpt-app-bim-qto");

let token = bearer_token(authorization_header_value).ok_or("no bearer token")?;
let claims = validator.verify(token, now_unix_secs)?;
println!("tenant {} user {}", claims.tenant_id, claims.sub);
```

`now` is passed in, not read from the clock, so tests can fix the time.

## Design notes

- **Secret handling.** The secret is supplied by the caller. `Debug` output redacts it.
- **No `none` tokens.** Any `alg` other than `HS256` is refused before the signature is checked.
- **Constant-time comparison.** The signature check does not leak timing information about the expected value.
- **Dependencies.** `hmac`, `sha2` and `nanojson`, all MIT or Apache-2.0 (see [docs/deps.md](../../docs/deps.md)).

## Testing

```sh
cargo test -p tpt-app-bim-qto-auth
```

The tests cover each rejection path, including `alg: none`, a bad signature, expiry, and wrong issuer or audience.

## Licence

Dual-licensed under MIT OR Apache-2.0. See [LICENSE-MIT](../../LICENSE-MIT) and [LICENSE-APACHE](../../LICENSE-APACHE).

See [CHANGELOG.md](CHANGELOG.md) for release history.
