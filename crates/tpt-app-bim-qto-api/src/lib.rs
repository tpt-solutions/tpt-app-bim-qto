// SPDX-License-Identifier: MIT OR Apache-2.0
//! HTTP gateway for tpt-app-bim-qto.
//!
//! Routing is a plain match on method and path (ADR 0004: hyper directly, no axum).
//! This crate holds no domain logic. Measurement and quantity logic lives in tpt-construction.
//!
//! Every project route checks the JWT first, then asks the repo for rows owned by the
//! token's tenant. A project that belongs to another tenant gets the same 404 as one that
//! does not exist.

use std::collections::BTreeMap;
use std::sync::Arc;

pub mod blobs;
pub mod compare;
pub mod export;
pub mod ingest;
pub mod payload;
pub mod repo;
pub mod resources;
pub mod takeoff_status;
pub mod xlsx;

use bytes::Bytes;
use http::request::Parts;
use http::{header, Method, Request, Response, StatusCode};
use http_body_util::Full;
use tpt_app_bim_qto_auth::{bearer_token, Validator};

use blobs::{BlobError, BlobSource};
use ingest::{parse_neutral_model, parse_s3_key, IngestError};
use repo::{
    AuditRecord, MeasurementRecord, ModelRecord, QuantityRecord, Repo, RepoError, RuleSetRecord,
    TakeoffRecord,
};
use resources::{
    ExportCreate, ModelCreate, ModelList, ModelResponse, ProjectCreate, ProjectList,
    ProjectResponse, TakeoffCreate,
};
use takeoff_status::{TakeoffStatus, TransitionError};
use tpt_app_bim_qto_rules as rules;

/// Liveness probe. Returns 200 with `{"status":"ok"}`.
pub const HEALTH_PATH: &str = "/health";
/// Authenticated identity route: returns the caller's subject and tenant.
pub const ME_PATH: &str = "/api/v1/me";
/// Largest JSON request body the gateway accepts. Neutral models are never sent in a
/// request body; they are read from object storage. The server enforces this limit
/// while reading the body.
pub const MAX_JSON_BODY_BYTES: usize = 64 * 1024;

const MAX_NAME_CHARS: usize = 200;

/// Routes requests. Holds the JWT validator, the repo, and the blob source.
/// `validator: None` means auth is not configured, so every protected route fails closed.
pub struct Gateway<R, B> {
    validator: Option<Validator>,
    repo: Arc<R>,
    blobs: Arc<B>,
    export_bucket: Option<String>,
    /// Identity used when no JWT validator is configured (local single-user mode, ADR 0019).
    local_identity: Option<Identity>,
}

/// How long an export download URL stays valid (15 minutes).
pub const EXPORT_URL_TTL_SECS: u64 = 15 * 60;

/// Renders quantities to the bytes of one export format.
type RenderFn = fn(&[export::ExportRow]) -> Vec<u8>;

/// The caller, from a verified token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub sub: String,
    pub tenant_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Route<'a> {
    Health,
    Me,
    Projects,
    Models { project: &'a str },
    Model { project: &'a str, model: &'a str },
    Rules { project: &'a str },
    Rule { project: &'a str, rule: &'a str },
    Takeoffs { project: &'a str },
    Takeoff { project: &'a str, takeoff: &'a str },
    TakeoffAudit { project: &'a str, takeoff: &'a str },
    TakeoffCompare { project: &'a str, takeoff: &'a str },
    TakeoffExport { project: &'a str, takeoff: &'a str },
    LocalFile { bucket: &'a str, key: &'a str },
}

fn match_route(path: &str) -> Option<Route<'_>> {
    // Local files carry a key with slashes, so they are matched before the segment match.
    if let Some(rest) = path.strip_prefix("/api/v1/local-files/") {
        let (bucket, key) = rest.split_once('/')?;
        return Some(Route::LocalFile { bucket, key });
    }
    let segs: Vec<&str> = path.split('/').collect();
    Some(match segs.as_slice() {
        ["", "health"] => Route::Health,
        ["", "api", "v1", "me"] => Route::Me,
        ["", "api", "v1", "projects"] => Route::Projects,
        ["", "api", "v1", "projects", project, "models"] => Route::Models { project },
        ["", "api", "v1", "projects", project, "models", model] => Route::Model { project, model },
        ["", "api", "v1", "projects", project, "rules"] => Route::Rules { project },
        ["", "api", "v1", "projects", project, "rules", rule] => Route::Rule { project, rule },
        ["", "api", "v1", "projects", project, "takeoffs"] => Route::Takeoffs { project },
        ["", "api", "v1", "projects", project, "takeoffs", takeoff] => {
            Route::Takeoff { project, takeoff }
        }
        ["", "api", "v1", "projects", project, "takeoffs", takeoff, "audit"] => {
            Route::TakeoffAudit { project, takeoff }
        }
        ["", "api", "v1", "projects", project, "takeoffs", takeoff, "compare"] => {
            Route::TakeoffCompare { project, takeoff }
        }
        ["", "api", "v1", "projects", project, "takeoffs", takeoff, "export"] => {
            Route::TakeoffExport { project, takeoff }
        }
        _ => return None,
    })
}

impl<R: Repo, B: BlobSource> Gateway<R, B> {
    /// Run in local single-user mode (ADR 0019): with no JWT validator, requests act as
    /// `identity` instead of failing closed. Ignored when a validator is configured.
    #[must_use]
    pub fn with_local_identity(mut self, identity: Identity) -> Self {
        self.local_identity = Some(identity);
        self
    }

    /// True when requests act as the local identity: no JWT validator, and one is set.
    fn local_mode(&self) -> bool {
        self.validator.is_none() && self.local_identity.is_some()
    }

    pub fn new(validator: Option<Validator>, repo: R, blobs: B) -> Self {
        Self {
            validator,
            repo: Arc::new(repo),
            blobs: Arc::new(blobs),
            export_bucket: None,
            local_identity: None,
        }
    }

    /// Set the bucket that export files are written to. Without it, exports return 503.
    #[must_use]
    pub fn with_export_bucket(mut self, bucket: impl Into<String>) -> Self {
        self.export_bucket = Some(bucket.into());
        self
    }

    /// Route a request. `now` is seconds since the Unix epoch, passed in so tests are
    /// deterministic. The body must already be read and capped by the caller.
    pub async fn handle(&self, req: Request<Bytes>, now: u64) -> Response<Full<Bytes>> {
        let (parts, body) = req.into_parts();
        let Some(route) = match_route(parts.uri.path()) else {
            return error(
                StatusCode::NOT_FOUND,
                "not_found",
                "no route matches this path",
            );
        };
        let m = &parts.method;
        match route {
            Route::Health if *m == Method::GET => {
                json(StatusCode::OK, health_body(self.local_mode()))
            }
            Route::LocalFile { bucket, key } if *m == Method::GET => {
                self.serve_local_file(&parts, bucket, key, now).await
            }
            Route::LocalFile { .. } => method_not_allowed("GET"),
            Route::Health => method_not_allowed("GET"),

            Route::Me if *m == Method::GET => match self.authenticate(&parts, now) {
                Ok(id) => json(StatusCode::OK, identity_body(&id)),
                Err(res) => res,
            },
            Route::Me => method_not_allowed("GET"),

            Route::Projects if *m == Method::GET => match self.authenticate(&parts, now) {
                Ok(id) => self.list_projects(&id).await,
                Err(res) => res,
            },
            Route::Projects if *m == Method::POST => match self.authenticate(&parts, now) {
                Ok(id) => self.create_project(&id, &body).await,
                Err(res) => res,
            },
            Route::Projects => method_not_allowed("GET, POST"),

            Route::Models { project } if *m == Method::GET => {
                match self.authenticate(&parts, now) {
                    Ok(id) => self.list_models(&id, project).await,
                    Err(res) => res,
                }
            }
            Route::Models { project } if *m == Method::POST => {
                match self.authenticate(&parts, now) {
                    Ok(id) => self.create_model(&id, project, &body).await,
                    Err(res) => res,
                }
            }
            Route::Models { .. } => method_not_allowed("GET, POST"),

            Route::Model { project, model } if *m == Method::GET => {
                match self.authenticate(&parts, now) {
                    Ok(id) => self.get_model(&id, project, model).await,
                    Err(res) => res,
                }
            }
            Route::Model { .. } => method_not_allowed("GET"),

            Route::Rules { project } if *m == Method::GET => match self.authenticate(&parts, now) {
                Ok(id) => self.list_rules(&id, project).await,
                Err(res) => res,
            },
            Route::Rules { project } if *m == Method::POST => {
                match self.authenticate(&parts, now) {
                    Ok(id) => self.create_rule(&id, project, &body).await,
                    Err(res) => res,
                }
            }
            Route::Rules { .. } => method_not_allowed("GET, POST"),

            Route::Rule { project, rule } if *m == Method::GET => {
                match self.authenticate(&parts, now) {
                    Ok(id) => self.get_rule(&id, project, rule).await,
                    Err(res) => res,
                }
            }
            Route::Rule { project, rule } if *m == Method::PUT => {
                match self.authenticate(&parts, now) {
                    Ok(id) => self.update_rule(&id, project, rule, &body).await,
                    Err(res) => res,
                }
            }
            Route::Rule { .. } => method_not_allowed("GET, PUT"),

            Route::Takeoffs { project } if *m == Method::GET => {
                match self.authenticate(&parts, now) {
                    Ok(id) => self.list_takeoffs(&id, project, now).await,
                    Err(res) => res,
                }
            }
            Route::Takeoffs { project } if *m == Method::POST => {
                match self.authenticate(&parts, now) {
                    Ok(id) => self.create_takeoff(&id, project, &body).await,
                    Err(res) => res,
                }
            }
            Route::Takeoffs { .. } => method_not_allowed("GET, POST"),

            Route::Takeoff { project, takeoff } if *m == Method::GET => {
                match self.authenticate(&parts, now) {
                    Ok(id) => self.get_takeoff(&id, project, takeoff, now).await,
                    Err(res) => res,
                }
            }
            Route::Takeoff { .. } => method_not_allowed("GET"),

            Route::TakeoffAudit { project, takeoff } if *m == Method::GET => {
                match self.authenticate(&parts, now) {
                    Ok(id) => self.list_takeoff_audit(&id, project, takeoff).await,
                    Err(res) => res,
                }
            }
            Route::TakeoffAudit { .. } => method_not_allowed("GET"),

            Route::TakeoffCompare { project, takeoff } if *m == Method::GET => {
                match self.authenticate(&parts, now) {
                    Ok(id) => {
                        self.compare_takeoffs(&id, project, takeoff, parts.uri.query(), now)
                            .await
                    }
                    Err(res) => res,
                }
            }
            Route::TakeoffCompare { .. } => method_not_allowed("GET"),

            Route::TakeoffExport { project, takeoff } if *m == Method::POST => {
                match self.authenticate(&parts, now) {
                    Ok(id) => self.export_takeoff(&id, project, takeoff, &body, now).await,
                    Err(res) => res,
                }
            }
            Route::TakeoffExport { .. } => method_not_allowed("POST"),
        }
    }

    /// Verify the bearer token. The error case is the 401 response to send.
    fn authenticate(&self, parts: &Parts, now: u64) -> Result<Identity, Response<Full<Bytes>>> {
        let unauthorized = || {
            error(
                StatusCode::UNAUTHORIZED,
                "unauthorized",
                "a valid bearer token is required",
            )
        };
        // No validator means no JWT is configured. Local mode then acts as the local identity;
        // without one, protected routes fail closed.
        let Some(validator) = self.validator.as_ref() else {
            return self.local_identity.clone().ok_or_else(&unauthorized);
        };
        let token = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(bearer_token)
            .ok_or_else(&unauthorized)?;
        let claims = validator.verify(token, now).map_err(|_| unauthorized())?;
        Ok(Identity {
            sub: claims.sub,
            tenant_id: claims.tenant_id,
        })
    }

    /// Serve an export file from the local blob store (ADR 0019). Only the caller's own
    /// export keys in the export bucket are served.
    async fn serve_local_file(
        &self,
        parts: &Parts,
        bucket: &str,
        key: &str,
        now: u64,
    ) -> Response<Full<Bytes>> {
        let id = match self.authenticate(parts, now) {
            Ok(id) => id,
            Err(res) => return res,
        };
        let owned = key.starts_with(&format!("exports/{}/", id.tenant_id));
        if self.export_bucket.as_deref() != Some(bucket) || !owned {
            return error(StatusCode::NOT_FOUND, "not_found", "no such file");
        }
        match self.blobs.fetch(bucket, key).await {
            Ok(bytes) => Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, content_type_for(key))
                .body(Full::new(bytes))
                .unwrap_or_else(|_| {
                    error(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "internal",
                        "response failed",
                    )
                }),
            Err(BlobError::NotFound) => error(StatusCode::NOT_FOUND, "not_found", "no such file"),
            Err(e) => blob_store_error(&e),
        }
    }

    /// `404` unless the project exists and belongs to the caller's tenant.
    async fn require_project(
        &self,
        tenant: &str,
        project: &str,
    ) -> Result<(), Response<Full<Bytes>>> {
        match self.repo.project_exists(tenant, project).await {
            Ok(true) => Ok(()),
            Ok(false) => Err(error(
                StatusCode::NOT_FOUND,
                "not_found",
                "project not found",
            )),
            Err(e) => Err(repo_error(&e)),
        }
    }

    async fn list_projects(&self, id: &Identity) -> Response<Full<Bytes>> {
        match self.repo.list_projects(&id.tenant_id).await {
            Ok(rows) => json(
                StatusCode::OK,
                to_json(&ProjectList {
                    items: rows
                        .into_iter()
                        .map(|rec| ProjectResponse {
                            id: rec.id,
                            name: rec.name,
                        })
                        .collect(),
                }),
            ),
            Err(e) => repo_error(&e),
        }
    }

    async fn create_project(&self, id: &Identity, body: &Bytes) -> Response<Full<Bytes>> {
        let text = match body_text(body) {
            Ok(t) => t,
            Err(res) => return res,
        };
        let input = match nanojson::parse::<ProjectCreate>(text) {
            Ok(v) => v,
            Err(_) => return invalid_json(),
        };
        let name = input.name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
            return error(
                StatusCode::BAD_REQUEST,
                "invalid_name",
                "name must be 1 to 200 characters",
            );
        }
        match self.repo.create_project(&id.tenant_id, name).await {
            Ok(rec) => json(
                StatusCode::CREATED,
                to_json(&ProjectResponse {
                    id: rec.id,
                    name: rec.name,
                }),
            ),
            Err(e) => repo_error(&e),
        }
    }

    async fn create_model(
        &self,
        id: &Identity,
        project: &str,
        body: &Bytes,
    ) -> Response<Full<Bytes>> {
        let text = match body_text(body) {
            Ok(t) => t,
            Err(res) => return res,
        };
        let input = match nanojson::parse::<ModelCreate>(text) {
            Ok(v) => v,
            Err(_) => return invalid_json(),
        };
        let (bucket, key) = match parse_s3_key(&input.neutral_model_key) {
            Ok(parts) => parts,
            Err(_) => {
                return error(
                    StatusCode::BAD_REQUEST,
                    "invalid_model_key",
                    "neutral_model_key must be s3://bucket/key",
                )
            }
        };
        // Check ownership before reading the object, so another tenant's key is never fetched.
        if let Err(res) = self.require_project(&id.tenant_id, project).await {
            return res;
        }
        let bytes = match self.blobs.fetch(&bucket, &key).await {
            Ok(b) => b,
            Err(BlobError::NotFound) => {
                return error(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "model_not_found",
                    "no object exists at neutral_model_key",
                )
            }
            Err(BlobError::TooLarge) => {
                return error(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "model_too_large",
                    "neutral model exceeds the size limit",
                )
            }
            Err(BlobError::NotConfigured) => {
                return error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "object_store_unavailable",
                    "no object store is configured",
                )
            }
            Err(BlobError::Failed(_)) => {
                return error(
                    StatusCode::BAD_GATEWAY,
                    "object_store_error",
                    "object store request failed",
                )
            }
        };
        if let Err(e) = parse_neutral_model(&bytes) {
            return match e {
                IngestError::TooLarge { .. } => error(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "model_too_large",
                    "neutral model exceeds the size limit",
                ),
                IngestError::BadKey(_) | IngestError::Malformed(_) => error(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "invalid_neutral_model",
                    "object is not a valid neutral model",
                ),
            };
        }
        let name = key.rsplit('/').next().unwrap_or(key.as_str());
        match self
            .repo
            .create_model(&id.tenant_id, project, name, &input.neutral_model_key)
            .await
        {
            Ok(rec) => json(StatusCode::CREATED, to_json(&model_response(rec))),
            Err(e) => repo_error(&e),
        }
    }

    async fn list_models(&self, id: &Identity, project: &str) -> Response<Full<Bytes>> {
        if let Err(res) = self.require_project(&id.tenant_id, project).await {
            return res;
        }
        match self.repo.list_models(&id.tenant_id, project).await {
            Ok(rows) => json(
                StatusCode::OK,
                to_json(&ModelList {
                    items: rows.into_iter().map(model_response).collect(),
                }),
            ),
            Err(e) => repo_error(&e),
        }
    }

    async fn get_model(&self, id: &Identity, project: &str, model: &str) -> Response<Full<Bytes>> {
        // A model in another tenant's project is not returned, so this is the same 404 as a missing row.
        match self.repo.get_model(&id.tenant_id, project, model).await {
            Ok(Some(rec)) => json(StatusCode::OK, to_json(&model_response(rec))),
            Ok(None) => error(StatusCode::NOT_FOUND, "not_found", "model not found"),
            Err(e) => repo_error(&e),
        }
    }

    /// Fails this tenant's takeoffs that outlived their lease (ADR 0014). Scoped to one tenant,
    /// so it never bypasses row-level security.
    async fn recover_stale_takeoffs(
        &self,
        tenant: &str,
        project: &str,
        now: u64,
    ) -> Result<(), RepoError> {
        let before = now.saturating_sub(TAKEOFF_LEASE_SECS) as i64;
        self.repo
            .fail_stale_takeoffs(tenant, project, before, STALE_TAKEOFF_REASON)
            .await
            .map(|_| ())
    }

    async fn list_takeoffs(&self, id: &Identity, project: &str, now: u64) -> Response<Full<Bytes>> {
        if let Err(res) = self.require_project(&id.tenant_id, project).await {
            return res;
        }
        if let Err(e) = self
            .recover_stale_takeoffs(&id.tenant_id, project, now)
            .await
        {
            return repo_error(&e);
        }
        match self.repo.list_takeoffs(&id.tenant_id, project).await {
            Ok(rows) => {
                let items: Vec<String> = rows
                    .iter()
                    .map(|t| format!("{{{}}}", takeoff_fields(t)))
                    .collect();
                json(
                    StatusCode::OK,
                    format!(r#"{{"items":[{}]}}"#, items.join(",")),
                )
            }
            Err(e) => repo_error(&e),
        }
    }

    /// Creates a takeoff and runs it to completion or failure before responding. The response
    /// status is the final one. A background worker is not built yet (todo.md, Phase 3).
    async fn create_takeoff(
        &self,
        id: &Identity,
        project: &str,
        body: &Bytes,
    ) -> Response<Full<Bytes>> {
        let input = match body_text(body)
            .and_then(|t| nanojson::parse::<TakeoffCreate>(t).map_err(|_| invalid_json()))
        {
            Ok(input) => input,
            Err(res) => return res,
        };
        let tenant = id.tenant_id.as_str();
        if let Err(res) = self.require_project(tenant, project).await {
            return res;
        }
        let model = match self.repo.get_model(tenant, project, &input.model_id).await {
            Ok(Some(m)) => m,
            Ok(None) => return error(StatusCode::NOT_FOUND, "not_found", "model not found"),
            Err(e) => return repo_error(&e),
        };
        let rule_set = match self
            .repo
            .get_rule_set(tenant, project, &input.rule_set_id)
            .await
        {
            Ok(Some(r)) => r,
            Ok(None) => return error(StatusCode::NOT_FOUND, "not_found", "rule set not found"),
            Err(e) => return repo_error(&e),
        };
        let pending = match self
            .repo
            .create_takeoff(tenant, project, &model.id, &rule_set.id)
            .await
        {
            Ok(t) => t,
            Err(e) => return repo_error(&e),
        };
        match self
            .execute_takeoff(tenant, &id.sub, project, &pending, &model, &rule_set)
            .await
        {
            Ok(done) => json(
                StatusCode::CREATED,
                format!("{{{}}}", takeoff_fields(&done)),
            ),
            Err(e) => repo_error(&e),
        }
    }

    /// Moves a pending takeoff through running to completed or failed, storing each state.
    async fn execute_takeoff(
        &self,
        tenant: &str,
        actor: &str,
        project: &str,
        takeoff: &TakeoffRecord,
        model: &ModelRecord,
        rule_set: &RuleSetRecord,
    ) -> Result<TakeoffRecord, RepoError> {
        let running = TakeoffStatus::Pending.start().map_err(transition_error)?;
        expect_takeoff(
            self.repo
                .set_takeoff_status(tenant, project, &takeoff.id, running.as_db_str(), None)
                .await?,
        )?;
        match self.compute_measurements(model, rule_set).await {
            Ok(rows) => {
                self.repo
                    .insert_quantities(tenant, &takeoff.id, &rows, actor)
                    .await?;
                let done = running.complete().map_err(transition_error)?;
                expect_takeoff(
                    self.repo
                        .set_takeoff_status(tenant, project, &takeoff.id, done.as_db_str(), None)
                        .await?,
                )
            }
            Err(reason) => {
                let failed = running.fail(reason.clone()).map_err(transition_error)?;
                expect_takeoff(
                    self.repo
                        .set_takeoff_status(
                            tenant,
                            project,
                            &takeoff.id,
                            failed.as_db_str(),
                            Some(reason.as_str()),
                        )
                        .await?,
                )
            }
        }
    }

    /// Reads the neutral model and measures it. The error is a short reason for the failed job.
    async fn compute_measurements(
        &self,
        model: &ModelRecord,
        rule_set: &RuleSetRecord,
    ) -> Result<Vec<rules::takeoff::Measurement>, String> {
        let (bucket, key) = parse_s3_key(&model.neutral_model_key)
            .map_err(|_| "neutral model key is not valid".to_owned())?;
        let bytes = match self.blobs.fetch(&bucket, &key).await {
            Ok(b) => b,
            Err(e) => {
                let reason = match e {
                    BlobError::NotFound => "neutral model object is missing",
                    BlobError::TooLarge => "neutral model exceeds the size limit",
                    BlobError::NotConfigured => "object store is not configured",
                    BlobError::Failed(_) => "object store request failed",
                };
                return Err(reason.to_owned());
            }
        };
        let project = parse_neutral_model(&bytes)
            .map_err(|_| "neutral model could not be read".to_owned())?;
        let set = rules::parse(&rule_set.rules_json)
            .map_err(|_| "stored rule set could not be read".to_owned())?;
        Ok(rules::takeoff::run(&project, &set, &rule_set.id))
    }

    async fn get_takeoff(
        &self,
        id: &Identity,
        project: &str,
        takeoff: &str,
        now: u64,
    ) -> Response<Full<Bytes>> {
        let tenant = id.tenant_id.as_str();
        if let Err(e) = self.recover_stale_takeoffs(tenant, project, now).await {
            return repo_error(&e);
        }
        let rec = match self.repo.get_takeoff(tenant, project, takeoff).await {
            Ok(Some(t)) => t,
            Ok(None) => return error(StatusCode::NOT_FOUND, "not_found", "takeoff not found"),
            Err(e) => return repo_error(&e),
        };
        let quantities = match self.repo.list_quantities(tenant, takeoff).await {
            Ok(q) => q,
            Err(e) => return repo_error(&e),
        };
        let measurements = match self.repo.list_measurements(tenant, takeoff).await {
            Ok(m) => m,
            Err(e) => return repo_error(&e),
        };
        let items: Vec<String> = quantities.iter().map(quantity_json).collect();
        let measured: Vec<String> = measurements.iter().map(measurement_json).collect();
        json(
            StatusCode::OK,
            format!(
                r#"{{{},"quantities":[{}],"measurements":[{}]}}"#,
                takeoff_fields(&rec),
                items.join(","),
                measured.join(",")
            ),
        )
    }

    /// Compares `takeoff` (the base) with the takeoff named by `?with=`. Both must be completed.
    /// Export a completed takeoff's quantities as CSV or XLSX. The file is written to the
    /// export bucket and a time-limited GET URL is returned. Nothing touches local disk (spec §1,
    /// §7). Only the quantity, unit and provenance columns are written: no money (spec §1).
    /// Pair each quantity with the code and note of the rule that produced it (ADR 0021).
    /// Every quantity of one takeoff came from one rule set, so that set is read once.
    async fn export_rows(
        &self,
        tenant: &str,
        project: &str,
        takeoff: &str,
        quantities: Vec<QuantityRecord>,
    ) -> Result<Vec<export::ExportRow>, Response<Full<Bytes>>> {
        let Some(first) = quantities.first() else {
            return Ok(Vec::new());
        };
        let rule_set_id = first.rule_id.clone();
        let rule_set = match self.repo.get_rule_set(tenant, project, &rule_set_id).await {
            Ok(Some(r)) => r,
            Ok(None) => {
                return Err(error(
                    StatusCode::NOT_FOUND,
                    "not_found",
                    "rule set not found",
                ))
            }
            Err(e) => return Err(repo_error(&e)),
        };
        let set = match rules::parse(&rule_set.rules_json) {
            Ok(set) => set,
            Err(_) => {
                return Err(error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal",
                    "stored rule set could not be read",
                ))
            }
        };
        let measurements = match self.repo.list_measurements(tenant, takeoff).await {
            Ok(m) => m,
            Err(e) => return Err(repo_error(&e)),
        };
        let index_of: BTreeMap<&str, Option<usize>> = measurements
            .iter()
            .map(|m| (m.id.as_str(), m.rule_index))
            .collect();
        Ok(quantities
            .iter()
            .map(|q| {
                let index = index_of.get(q.measurement_id.as_str()).copied().flatten();
                let rule = index.and_then(|i| set.rules.get(i));
                export::ExportRow {
                    quantity: q.clone(),
                    rule_code: rule.and_then(|r| r.code.clone()),
                    rule_note: rule.and_then(|r| r.note.clone()),
                }
            })
            .collect())
    }

    async fn export_takeoff(
        &self,
        id: &Identity,
        project: &str,
        takeoff: &str,
        body: &Bytes,
        now: u64,
    ) -> Response<Full<Bytes>> {
        let text = match body_text(body) {
            Ok(t) => t,
            Err(res) => return res,
        };
        let input = match nanojson::parse::<ExportCreate>(text) {
            Ok(v) => v,
            Err(_) => return invalid_json(),
        };
        let (ext, render) = match input.format.as_str() {
            "csv" => ("csv", export::csv_bytes as RenderFn),
            "xlsx" => ("xlsx", xlsx::to_xlsx as RenderFn),
            _ => {
                return error(
                    StatusCode::BAD_REQUEST,
                    "invalid_format",
                    "format must be csv or xlsx",
                )
            }
        };
        let tenant = id.tenant_id.as_str();
        if let Err(res) = self.require_project(tenant, project).await {
            return res;
        }
        let Some(bucket) = self.export_bucket.as_deref() else {
            return error(
                StatusCode::SERVICE_UNAVAILABLE,
                "object_store_unavailable",
                "no export bucket is configured",
            );
        };
        if let Err(e) = self.recover_stale_takeoffs(tenant, project, now).await {
            return repo_error(&e);
        }
        let rec = match self.repo.get_takeoff(tenant, project, takeoff).await {
            Ok(Some(t)) => t,
            Ok(None) => return error(StatusCode::NOT_FOUND, "not_found", "takeoff not found"),
            Err(e) => return repo_error(&e),
        };
        if rec.status != "completed" {
            return error(
                StatusCode::CONFLICT,
                "takeoff_not_completed",
                "only a completed takeoff can be exported",
            );
        }
        let quantities = match self.repo.list_quantities(tenant, takeoff).await {
            Ok(rows) => rows,
            Err(e) => return repo_error(&e),
        };
        let rows = match self.export_rows(tenant, project, takeoff, quantities).await {
            Ok(rows) => rows,
            Err(res) => return res,
        };
        let key = export_key(tenant, project, takeoff, ext, now);
        if let Err(e) = self
            .blobs
            .put(bucket, &key, Bytes::from(render(&rows)))
            .await
        {
            return blob_store_error(&e);
        }
        let url = match self
            .blobs
            .presign_get(bucket, &key, EXPORT_URL_TTL_SECS, now)
        {
            Ok(url) => url,
            Err(e) => return blob_store_error(&e),
        };
        json(
            StatusCode::CREATED,
            format!(
                r#"{{"format":{},"key":{},"url":{},"expires_in":{}}}"#,
                to_json(&input.format),
                to_json(&key),
                to_json(&url),
                EXPORT_URL_TTL_SECS
            ),
        )
    }

    async fn compare_takeoffs(
        &self,
        id: &Identity,
        project: &str,
        takeoff: &str,
        query: Option<&str>,
        now: u64,
    ) -> Response<Full<Bytes>> {
        let tenant = id.tenant_id.as_str();
        if let Err(res) = self.require_project(tenant, project).await {
            return res;
        }
        if let Err(e) = self.recover_stale_takeoffs(tenant, project, now).await {
            return repo_error(&e);
        }
        let Some(with) = query_param(query, "with") else {
            return error(
                StatusCode::BAD_REQUEST,
                "missing_parameter",
                "query parameter `with` is required",
            );
        };
        let base = match self.repo.get_takeoff(tenant, project, takeoff).await {
            Ok(Some(t)) => t,
            Ok(None) => return error(StatusCode::NOT_FOUND, "not_found", "takeoff not found"),
            Err(e) => return repo_error(&e),
        };
        let other = match self.repo.get_takeoff(tenant, project, with).await {
            Ok(Some(t)) => t,
            Ok(None) => {
                return error(
                    StatusCode::NOT_FOUND,
                    "not_found",
                    "takeoff to compare with not found",
                )
            }
            Err(e) => return repo_error(&e),
        };
        if base.status != "completed" || other.status != "completed" {
            return error(
                StatusCode::CONFLICT,
                "takeoff_not_completed",
                "both takeoffs must be completed before they can be compared",
            );
        }
        let base_q = match self.repo.list_quantities(tenant, takeoff).await {
            Ok(q) => q,
            Err(e) => return repo_error(&e),
        };
        let other_q = match self.repo.list_quantities(tenant, with).await {
            Ok(q) => q,
            Err(e) => return repo_error(&e),
        };

        let d = compare::diff(&base_q, &other_q);
        let added: Vec<String> = d.added.iter().map(|q| quantity_json(q)).collect();
        let removed: Vec<String> = d.removed.iter().map(|q| quantity_json(q)).collect();
        let changed: Vec<String> = d
            .changed
            .iter()
            .map(|(a, b)| {
                format!(
                    r#"{{"element_id":{},"unit":{},"from":{},"to":{}}}"#,
                    to_json(&a.element_id),
                    to_json(&a.unit),
                    quantity_json(a),
                    quantity_json(b)
                )
            })
            .collect();
        json(
            StatusCode::OK,
            format!(
                r#"{{"takeoff_id":{},"with":{},"added":[{}],"removed":[{}],"changed":[{}],"unchanged":{}}}"#,
                to_json(&takeoff.to_owned()),
                to_json(&with.to_owned()),
                added.join(","),
                removed.join(","),
                changed.join(","),
                d.unchanged
            ),
        )
    }

    async fn list_takeoff_audit(
        &self,
        id: &Identity,
        project: &str,
        takeoff: &str,
    ) -> Response<Full<Bytes>> {
        let tenant = id.tenant_id.as_str();
        if let Err(res) = self.require_project(tenant, project).await {
            return res;
        }
        match self.repo.get_takeoff(tenant, project, takeoff).await {
            Ok(Some(_)) => {}
            Ok(None) => return error(StatusCode::NOT_FOUND, "not_found", "takeoff not found"),
            Err(e) => return repo_error(&e),
        }
        match self.repo.list_audit(tenant, takeoff).await {
            Ok(rows) => {
                let items: Vec<String> = rows.iter().map(audit_json).collect();
                json(
                    StatusCode::OK,
                    format!(r#"{{"items":[{}]}}"#, items.join(",")),
                )
            }
            Err(e) => repo_error(&e),
        }
    }

    async fn list_rules(&self, id: &Identity, project: &str) -> Response<Full<Bytes>> {
        if let Err(res) = self.require_project(&id.tenant_id, project).await {
            return res;
        }
        match self.repo.list_rule_sets(&id.tenant_id, project).await {
            Ok(rows) => {
                let mut items = Vec::with_capacity(rows.len());
                for rec in &rows {
                    match rule_set_body(rec) {
                        Ok(body) => items.push(body),
                        Err(res) => return res,
                    }
                }
                json(
                    StatusCode::OK,
                    format!(r#"{{"items":[{}]}}"#, items.join(",")),
                )
            }
            Err(e) => repo_error(&e),
        }
    }

    async fn create_rule(
        &self,
        id: &Identity,
        project: &str,
        body: &Bytes,
    ) -> Response<Full<Bytes>> {
        let doc = match parse_rule_document(body) {
            Ok(doc) => doc,
            Err(res) => return res,
        };
        if let Err(res) = self.require_project(&id.tenant_id, project).await {
            return res;
        }
        let rules_json = rules::to_json(&doc.set);
        match self
            .repo
            .create_rule_set(
                &id.tenant_id,
                project,
                &doc.name,
                doc.set.standard.as_str(),
                &rules_json,
            )
            .await
        {
            Ok(rec) => match rule_set_body(&rec) {
                Ok(body) => json(StatusCode::CREATED, body),
                Err(res) => res,
            },
            Err(e) => repo_error(&e),
        }
    }

    async fn get_rule(&self, id: &Identity, project: &str, rule: &str) -> Response<Full<Bytes>> {
        match self.repo.get_rule_set(&id.tenant_id, project, rule).await {
            Ok(Some(rec)) => match rule_set_body(&rec) {
                Ok(body) => json(StatusCode::OK, body),
                Err(res) => res,
            },
            Ok(None) => error(StatusCode::NOT_FOUND, "not_found", "rule set not found"),
            Err(e) => repo_error(&e),
        }
    }

    async fn update_rule(
        &self,
        id: &Identity,
        project: &str,
        rule: &str,
        body: &Bytes,
    ) -> Response<Full<Bytes>> {
        let doc = match parse_rule_document(body) {
            Ok(doc) => doc,
            Err(res) => return res,
        };
        let rules_json = rules::to_json(&doc.set);
        match self
            .repo
            .update_rule_set(
                &id.tenant_id,
                project,
                rule,
                &doc.name,
                doc.set.standard.as_str(),
                &rules_json,
            )
            .await
        {
            Ok(Some(rec)) => match rule_set_body(&rec) {
                Ok(body) => json(StatusCode::OK, body),
                Err(res) => res,
            },
            Ok(None) => error(StatusCode::NOT_FOUND, "not_found", "rule set not found"),
            Err(e) => repo_error(&e),
        }
    }
}

fn transition_error(_: TransitionError) -> RepoError {
    RepoError::Unavailable("takeoff state machine refused a transition".into())
}

fn expect_takeoff(row: Option<TakeoffRecord>) -> Result<TakeoffRecord, RepoError> {
    row.ok_or_else(|| RepoError::Unavailable("takeoff disappeared during its run".into()))
}

/// The takeoff members without the enclosing braces, so callers can add more members.
fn takeoff_fields(rec: &TakeoffRecord) -> String {
    let reason = match &rec.failure_reason {
        Some(r) => to_json(r),
        None => "null".to_owned(),
    };
    let completed = match rec.completed_at {
        Some(t) => t.to_string(),
        None => "null".to_owned(),
    };
    format!(
        r#""id":{},"project_id":{},"model_id":{},"rule_set_id":{},"status":{},"failure_reason":{},"created_at":{},"completed_at":{}"#,
        to_json(&rec.id),
        to_json(&rec.project_id),
        to_json(&rec.model_id),
        to_json(&rec.rule_set_id),
        to_json(&rec.status),
        reason,
        rec.created_at,
        completed
    )
}

/// How long a takeoff may stay `running` before it is treated as interrupted (ADR 0014).
pub const TAKEOFF_LEASE_SECS: u64 = 15 * 60;
const STALE_TAKEOFF_REASON: &str = "interrupted: the takeoff did not finish within its lease";

/// The value of `name` in a query string such as `with=t-2&x=1`. Empty values count as absent.
fn query_param<'a>(query: Option<&'a str>, name: &str) -> Option<&'a str> {
    query?
        .split('&')
        .find_map(|pair| pair.strip_prefix(name)?.strip_prefix('='))
        .filter(|v| !v.is_empty())
}

/// One stored measurement (ADR 0013). A quantity's `provenance.measurement_id` names one.
fn measurement_json(m: &MeasurementRecord) -> String {
    format!(
        r#"{{"id":{},"takeoff_id":{},"element_id":{},"classification":{},"value":{},"unit":{},"rule_id":{},"measured_at":{}}}"#,
        to_json(&m.id),
        to_json(&m.takeoff_id),
        to_json(&m.element_id),
        to_json(&m.classification),
        to_json(&m.value),
        to_json(&m.unit),
        to_json(&m.rule_id),
        m.measured_at
    )
}

/// One audit event. `old_value` is `null` for `created`.
fn audit_json(a: &AuditRecord) -> String {
    let old = match a.old_value {
        Some(v) => to_json(&v),
        None => "null".to_owned(),
    };
    let new = match a.new_value {
        Some(v) => to_json(&v),
        None => "null".to_owned(),
    };
    format!(
        r#"{{"id":{},"takeoff_id":{},"quantity_id":{},"kind":{},"old_value":{},"new_value":{},"changed_by":{},"changed_at":{}}}"#,
        to_json(&a.id),
        to_json(&a.takeoff_id),
        to_json(&a.quantity_id),
        to_json(&a.kind),
        old,
        new,
        to_json(&a.changed_by),
        a.changed_at
    )
}

/// One stored quantity in the `QuantityResponse` shape (spec §11).
fn quantity_json(q: &QuantityRecord) -> String {
    to_json(&payload::QuantityResponse {
        id: q.id.clone(),
        element_id: q.element_id.clone(),
        classification: q.classification.clone(),
        quantity: q.quantity,
        unit: q.unit.clone(),
        provenance: payload::Provenance {
            measurement_id: q.measurement_id.clone(),
            rule_id: q.rule_id.clone(),
            computed_at: q.computed_at.to_string(),
        },
    })
}

/// Parses and validates a rule-set request body, or returns the 400 or 422 response.
fn parse_rule_document(body: &Bytes) -> Result<rules::Document, Response<Full<Bytes>>> {
    let text = body_text(body)?;
    rules::parse_document(text).map_err(|e| rule_error(&e))
}

fn rule_error(e: &rules::RuleError) -> Response<Full<Bytes>> {
    match e {
        rules::RuleError::Malformed(why) => error(StatusCode::BAD_REQUEST, "invalid_rule_set", why),
        rules::RuleError::Invalid(violations) => {
            let list: Vec<BTreeMap<String, String>> = violations
                .iter()
                .map(|v| {
                    let mut m = BTreeMap::new();
                    m.insert("path".to_owned(), v.path.clone());
                    m.insert("message".to_owned(), v.message.clone());
                    m
                })
                .collect();
            json(
                StatusCode::UNPROCESSABLE_ENTITY,
                format!(
                    r#"{{"error":{{"code":"invalid_rule_set","message":"the rule set has {} problem(s)"}},"violations":{}}}"#,
                    violations.len(),
                    to_json(&list)
                ),
            )
        }
    }
}

/// Renders a stored rule set: metadata plus the rule document.
fn rule_set_body(rec: &RuleSetRecord) -> Result<String, Response<Full<Bytes>>> {
    // Stored rules were validated on the way in, so this only fails if the store was altered by hand.
    let set = rules::parse(&rec.rules_json).map_err(|_| {
        error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "stored rule set could not be read",
        )
    })?;
    let doc = rules::Document {
        name: rec.name.clone(),
        set,
    };
    Ok(format!(
        r#"{{"id":{},"project_id":{},"updated_at":{},"document":{}}}"#,
        to_json(&rec.id),
        to_json(&rec.project_id),
        rec.updated_at,
        rules::document_json(&doc)
    ))
}

fn model_response(rec: ModelRecord) -> ModelResponse {
    ModelResponse {
        id: rec.id,
        project_id: rec.project_id,
        name: rec.name,
        neutral_model_key: rec.neutral_model_key,
        version: rec.version,
    }
}

fn identity_body(id: &Identity) -> String {
    let mut body = BTreeMap::new();
    body.insert("sub".to_owned(), id.sub.clone());
    body.insert("tenant_id".to_owned(), id.tenant_id.clone());
    to_json(&body)
}

fn body_text(body: &Bytes) -> Result<&str, Response<Full<Bytes>>> {
    std::str::from_utf8(body).map_err(|_| invalid_json())
}

fn invalid_json() -> Response<Full<Bytes>> {
    error(
        StatusCode::BAD_REQUEST,
        "invalid_json",
        "request body is not valid JSON for this route",
    )
}

/// Object key for one export. The tenant prefix keeps tenants apart. The random suffix stops
/// two exports in the same second from overwriting each other, including across replicas.
fn export_key(tenant: &str, project: &str, takeoff: &str, ext: &str, now: u64) -> String {
    use std::hash::{BuildHasher, Hasher};
    let nonce = std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish();
    format!("exports/{tenant}/{project}/{takeoff}/{now}-{nonce:016x}.{ext}")
}

fn blob_store_error(e: &BlobError) -> Response<Full<Bytes>> {
    match e {
        BlobError::NotConfigured => error(
            StatusCode::SERVICE_UNAVAILABLE,
            "object_store_unavailable",
            "no object store is configured",
        ),
        _ => error(
            StatusCode::BAD_GATEWAY,
            "object_store_error",
            "object store request failed",
        ),
    }
}

fn repo_error(e: &RepoError) -> Response<Full<Bytes>> {
    match e {
        RepoError::Rejected(_) => error(
            StatusCode::FORBIDDEN,
            "forbidden",
            "the store refused this request for the caller's tenant",
        ),
        RepoError::Unavailable(_) => error(
            StatusCode::SERVICE_UNAVAILABLE,
            "store_unavailable",
            "the data store is unavailable",
        ),
    }
}

fn method_not_allowed(allow: &str) -> Response<Full<Bytes>> {
    error(
        StatusCode::METHOD_NOT_ALLOWED,
        "method_not_allowed",
        &format!("use {allow} on this path"),
    )
}

/// The JSON error envelope used by every non-2xx response:
/// `{"error":{"code":"...","message":"..."}}`.
pub fn error_body(code: &str, message: &str) -> String {
    let mut inner = BTreeMap::new();
    inner.insert("code".to_owned(), code.to_owned());
    inner.insert("message".to_owned(), message.to_owned());
    let mut outer = BTreeMap::new();
    outer.insert("error".to_owned(), inner);
    to_json(&outer)
}

/// `auth` tells clients whether they must sign in: `local` means requests act as the local
/// identity with no token (ADR 0019); `token` means a bearer token is required.
fn health_body(local: bool) -> String {
    let mut body = BTreeMap::new();
    body.insert("status".to_owned(), "ok".to_owned());
    body.insert(
        "auth".to_owned(),
        if local { "local" } else { "token" }.to_owned(),
    );
    to_json(&body)
}

fn to_json<T: nanojson::Serialize>(value: &T) -> String {
    // Serializing string maps cannot fail; the fallback keeps the envelope valid JSON anyway.
    nanojson::stringify(value).unwrap_or_else(|_| {
        r#"{"error":{"code":"internal","message":"serialization failed"}}"#.to_owned()
    })
}

/// Content type for an export file, from its extension.
fn content_type_for(key: &str) -> &'static str {
    match key.rsplit('.').next() {
        Some("csv") => "text/csv; charset=utf-8",
        Some("xlsx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        _ => "application/octet-stream",
    }
}

fn json(status: StatusCode, body: String) -> Response<Full<Bytes>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Full::new(Bytes::from(body)))
        .unwrap_or_else(|_| Response::new(Full::new(Bytes::new())))
}

fn error(status: StatusCode, code: &str, message: &str) -> Response<Full<Bytes>> {
    json(status, error_body(code, message))
}

#[cfg(test)]
mod tests {
    use super::*;
    use blobs::NoBlobs;
    use http_body_util::BodyExt;
    use repo::{InMemoryRepo, UnavailableRepo};
    use tpt_app_bim_qto_auth::sign_hs256;

    const SECRET: &[u8] = b"test-secret-not-for-production";
    const NOW: u64 = 1_000;

    /// Serves one fixture object at `models/p/m.json`; every other key is missing.
    struct Fixture(Bytes);

    impl BlobSource for Fixture {
        async fn fetch(&self, bucket: &str, key: &str) -> Result<Bytes, BlobError> {
            if bucket == "models" && key == "p/m.json" {
                Ok(self.0.clone())
            } else {
                Err(BlobError::NotFound)
            }
        }
    }

    fn valid_model() -> Bytes {
        Bytes::from(ingest::mock_neutral_model_bytes(3, 1))
    }

    fn gw<R: Repo, B: BlobSource>(repo: R, blobs: B) -> Gateway<R, B> {
        Gateway::new(Some(Validator::new(SECRET).with_issuer("idp")), repo, blobs)
    }

    fn token(tenant: &str) -> String {
        sign_hs256(
            &format!(r#"{{"sub":"u1","tenant_id":"{tenant}","exp":2000000000,"iss":"idp"}}"#),
            SECRET,
        )
    }

    fn req(method: Method, path: &str, auth: Option<&str>, body: &str) -> Request<Bytes> {
        let mut b = Request::builder().method(method).uri(path);
        if let Some(t) = auth {
            b = b.header(header::AUTHORIZATION, format!("Bearer {t}"));
        }
        b.body(Bytes::from(body.to_owned())).expect("request")
    }

    async fn text(res: Response<Full<Bytes>>) -> (StatusCode, String) {
        let status = res.status();
        let bytes = res
            .into_body()
            .collect()
            .await
            .expect("infallible")
            .to_bytes();
        (status, String::from_utf8(bytes.to_vec()).expect("utf8"))
    }

    fn project_id(body: &str) -> String {
        nanojson::parse::<ProjectResponse>(body)
            .expect("project body")
            .id
    }

    #[tokio::test]
    async fn health_returns_exact_body() {
        let g = gw(InMemoryRepo::new(), NoBlobs);
        let (status, body) = text(g.handle(req(Method::GET, "/health", None, ""), 0).await).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, r#"{"auth":"token","status":"ok"}"#);
    }

    #[tokio::test]
    async fn health_reports_local_mode_only_without_a_validator() {
        let local =
            Gateway::new(None, InMemoryRepo::new(), NoBlobs).with_local_identity(Identity {
                sub: "local".to_owned(),
                tenant_id: "local".to_owned(),
            });
        let (_, body) = text(local.handle(req(Method::GET, "/health", None, ""), 0).await).await;
        assert_eq!(body, r#"{"auth":"local","status":"ok"}"#);

        let (_, body) = text(
            gw(InMemoryRepo::new(), NoBlobs)
                .handle(req(Method::GET, "/health", None, ""), 0)
                .await,
        )
        .await;
        assert_eq!(body, r#"{"auth":"token","status":"ok"}"#);
    }

    #[tokio::test]
    async fn health_rejects_other_methods() {
        let g = gw(InMemoryRepo::new(), NoBlobs);
        let res = g.handle(req(Method::POST, "/health", None, ""), 0).await;
        assert_eq!(res.status(), StatusCode::METHOD_NOT_ALLOWED);
    }

    #[tokio::test]
    async fn unknown_path_is_404_with_envelope() {
        let g = gw(InMemoryRepo::new(), NoBlobs);
        let (status, body) = text(g.handle(req(Method::GET, "/nope", None, ""), 0).await).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(body.contains(r#""code":"not_found""#), "got {body}");
    }

    #[test]
    fn error_body_is_exact_and_escapes_quotes() {
        assert_eq!(
            error_body("not_found", "x"),
            r#"{"error":{"code":"not_found","message":"x"}}"#
        );
        let body = error_body("bad", r#"say "hi""#);
        assert!(body.contains(r#"say \"hi\""#), "got {body}");
    }

    #[tokio::test]
    async fn me_returns_identity_for_valid_token() {
        let g = gw(InMemoryRepo::new(), NoBlobs);
        let t = token("tenant-A");
        let (status, body) =
            text(g.handle(req(Method::GET, ME_PATH, Some(&t), ""), NOW).await).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, r#"{"sub":"u1","tenant_id":"tenant-A"}"#);
    }

    #[tokio::test]
    async fn me_without_or_with_bad_token_is_401() {
        let g = gw(InMemoryRepo::new(), NoBlobs);
        let res = g.handle(req(Method::GET, ME_PATH, None, ""), NOW).await;
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
        let basic = Request::builder()
            .method(Method::GET)
            .uri(ME_PATH)
            .header(header::AUTHORIZATION, format!("Basic {}", token("t")))
            .body(Bytes::new())
            .expect("req");
        assert_eq!(
            g.handle(basic, NOW).await.status(),
            StatusCode::UNAUTHORIZED
        );
        let expired = sign_hs256(
            r#"{"sub":"u","tenant_id":"t","exp":500,"iss":"idp"}"#,
            SECRET,
        );
        let res = g
            .handle(req(Method::GET, ME_PATH, Some(&expired), ""), NOW)
            .await;
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn unconfigured_auth_fails_closed() {
        let g: Gateway<InMemoryRepo, NoBlobs> = Gateway::new(None, InMemoryRepo::new(), NoBlobs);
        let t = token("t1");
        let res = g.handle(req(Method::GET, ME_PATH, Some(&t), ""), NOW).await;
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn me_rejects_other_methods() {
        let g = gw(InMemoryRepo::new(), NoBlobs);
        let res = g.handle(req(Method::POST, ME_PATH, None, ""), NOW).await;
        assert_eq!(res.status(), StatusCode::METHOD_NOT_ALLOWED);
    }

    #[tokio::test]
    async fn project_routes_require_auth() {
        let g = gw(InMemoryRepo::new(), NoBlobs);
        let res = g
            .handle(
                req(Method::POST, "/api/v1/projects", None, r#"{"name":"A"}"#),
                NOW,
            )
            .await;
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
        let res = g
            .handle(
                req(Method::GET, "/api/v1/projects/p-1/models", None, ""),
                NOW,
            )
            .await;
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn list_projects_returns_only_the_callers_tenant_oldest_first() {
        let g = gw(InMemoryRepo::new(), NoBlobs);
        let t1 = token("t1");
        let t2 = token("t2");
        for name in ["First", "Second"] {
            g.handle(
                req(
                    Method::POST,
                    "/api/v1/projects",
                    Some(&t1),
                    &format!(r#"{{"name":"{name}"}}"#),
                ),
                NOW,
            )
            .await;
        }
        g.handle(
            req(
                Method::POST,
                "/api/v1/projects",
                Some(&t2),
                r#"{"name":"Other"}"#,
            ),
            NOW,
        )
        .await;

        let (status, body) = text(
            g.handle(req(Method::GET, "/api/v1/projects", Some(&t1), ""), NOW)
                .await,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let first = body.find("First").expect("first project listed");
        let second = body.find("Second").expect("second project listed");
        assert!(first < second, "oldest first: {body}");
        assert!(!body.contains("Other"), "other tenant leaked: {body}");

        let (_, empty) = text(
            g.handle(
                req(Method::GET, "/api/v1/projects", Some(&token("t3")), ""),
                NOW,
            )
            .await,
        )
        .await;
        assert_eq!(empty, r#"{"items":[]}"#);
    }

    #[tokio::test]
    async fn list_projects_requires_a_token() {
        let g = gw(InMemoryRepo::new(), NoBlobs);
        let (status, _) = text(
            g.handle(req(Method::GET, "/api/v1/projects", None, ""), NOW)
                .await,
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn create_project_rejects_unknown_fields_and_blank_names() {
        let g = gw(InMemoryRepo::new(), NoBlobs);
        let t = token("t1");
        let res = g
            .handle(
                req(
                    Method::POST,
                    "/api/v1/projects",
                    Some(&t),
                    r#"{"name":"A","x":1}"#,
                ),
                NOW,
            )
            .await;
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        let res = g
            .handle(
                req(
                    Method::POST,
                    "/api/v1/projects",
                    Some(&t),
                    r#"{"name":"  "}"#,
                ),
                NOW,
            )
            .await;
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn project_then_models_flow() {
        let g = gw(InMemoryRepo::new(), Fixture(valid_model()));
        let t = token("t1");
        let (status, body) = text(
            g.handle(
                req(
                    Method::POST,
                    "/api/v1/projects",
                    Some(&t),
                    r#"{"name":"Site A"}"#,
                ),
                NOW,
            )
            .await,
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        let pid = project_id(&body);
        let path = format!("/api/v1/projects/{pid}/models");
        let create = r#"{"neutral_model_key":"s3://models/p/m.json"}"#;

        let (status, body) = text(
            g.handle(req(Method::POST, &path, Some(&t), create), NOW)
                .await,
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "got {body}");
        let first = nanojson::parse::<ModelResponse>(&body).expect("model body");
        assert_eq!(first.version, 1);
        assert_eq!(first.project_id, pid);
        assert_eq!(first.name, "m.json");

        let (_, body) = text(
            g.handle(req(Method::POST, &path, Some(&t), create), NOW)
                .await,
        )
        .await;
        assert_eq!(
            nanojson::parse::<ModelResponse>(&body)
                .expect("model")
                .version,
            2
        );

        let (status, body) = text(g.handle(req(Method::GET, &path, Some(&t), ""), NOW).await).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            nanojson::parse::<ModelList>(&body)
                .expect("list")
                .items
                .len(),
            2
        );

        let item = format!("{path}/{}", first.id);
        let (status, _) = text(g.handle(req(Method::GET, &item, Some(&t), ""), NOW).await).await;
        assert_eq!(status, StatusCode::OK);
    }

    #[tokio::test]
    async fn other_tenants_get_404_for_projects_and_models() {
        let g = gw(InMemoryRepo::new(), Fixture(valid_model()));
        let owner = token("t1");
        let other = token("t2");
        let (_, body) = text(
            g.handle(
                req(
                    Method::POST,
                    "/api/v1/projects",
                    Some(&owner),
                    r#"{"name":"A"}"#,
                ),
                NOW,
            )
            .await,
        )
        .await;
        let pid = project_id(&body);
        let path = format!("/api/v1/projects/{pid}/models");
        let create = r#"{"neutral_model_key":"s3://models/p/m.json"}"#;
        let (_, body) = text(
            g.handle(req(Method::POST, &path, Some(&owner), create), NOW)
                .await,
        )
        .await;
        let mid = nanojson::parse::<ModelResponse>(&body).expect("model").id;

        let res = g
            .handle(req(Method::GET, &path, Some(&other), ""), NOW)
            .await;
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
        let res = g
            .handle(req(Method::POST, &path, Some(&other), create), NOW)
            .await;
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
        let res = g
            .handle(
                req(Method::GET, &format!("{path}/{mid}"), Some(&other), ""),
                NOW,
            )
            .await;
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn invalid_model_key_is_400() {
        let g = gw(InMemoryRepo::new(), Fixture(valid_model()));
        let t = token("t1");
        let (_, body) = text(
            g.handle(
                req(
                    Method::POST,
                    "/api/v1/projects",
                    Some(&t),
                    r#"{"name":"A"}"#,
                ),
                NOW,
            )
            .await,
        )
        .await;
        let path = format!("/api/v1/projects/{}/models", project_id(&body));
        let res = g
            .handle(
                req(
                    Method::POST,
                    &path,
                    Some(&t),
                    r#"{"neutral_model_key":"http://x/y"}"#,
                ),
                NOW,
            )
            .await;
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn missing_and_malformed_objects_are_422() {
        let t = token("t1");
        let g = gw(
            InMemoryRepo::new(),
            Fixture(Bytes::from_static(b"{not a model")),
        );
        let (_, body) = text(
            g.handle(
                req(
                    Method::POST,
                    "/api/v1/projects",
                    Some(&t),
                    r#"{"name":"A"}"#,
                ),
                NOW,
            )
            .await,
        )
        .await;
        let path = format!("/api/v1/projects/{}/models", project_id(&body));
        let missing = g
            .handle(
                req(
                    Method::POST,
                    &path,
                    Some(&t),
                    r#"{"neutral_model_key":"s3://models/p/none.json"}"#,
                ),
                NOW,
            )
            .await;
        assert_eq!(missing.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let malformed = g
            .handle(
                req(
                    Method::POST,
                    &path,
                    Some(&t),
                    r#"{"neutral_model_key":"s3://models/p/m.json"}"#,
                ),
                NOW,
            )
            .await;
        assert_eq!(malformed.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    /// Reports every object as over the size limit.
    struct TooBig;

    impl BlobSource for TooBig {
        async fn fetch(&self, _: &str, _: &str) -> Result<Bytes, BlobError> {
            Err(BlobError::TooLarge)
        }
    }

    #[tokio::test]
    async fn oversized_object_is_413() {
        let repo = InMemoryRepo::new();
        let p = repo.create_project("t1", "A").await.expect("project");
        let g = gw(repo, TooBig);
        let t = token("t1");
        let path = format!("/api/v1/projects/{}/models", p.id);
        let res = g
            .handle(
                req(
                    Method::POST,
                    &path,
                    Some(&t),
                    r#"{"neutral_model_key":"s3://models/p/m.json"}"#,
                ),
                NOW,
            )
            .await;
        assert_eq!(res.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }

    #[tokio::test]
    async fn no_object_store_is_503() {
        let repo = InMemoryRepo::new();
        let p = repo.create_project("t1", "A").await.expect("project");
        let g = gw(repo, NoBlobs);
        let t = token("t1");
        let path = format!("/api/v1/projects/{}/models", p.id);
        let res = g
            .handle(
                req(
                    Method::POST,
                    &path,
                    Some(&t),
                    r#"{"neutral_model_key":"s3://models/p/m.json"}"#,
                ),
                NOW,
            )
            .await;
        assert_eq!(res.status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn unavailable_repo_fails_closed_with_503() {
        let g = gw(UnavailableRepo, NoBlobs);
        let t = token("t1");
        let res = g
            .handle(
                req(
                    Method::POST,
                    "/api/v1/projects",
                    Some(&t),
                    r#"{"name":"A"}"#,
                ),
                NOW,
            )
            .await;
        assert_eq!(res.status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    fn rule_doc(name: &str, standard: &str, rules: &str) -> String {
        format!(r#"{{"name":"{name}","standard":"{standard}","rules":[{rules}]}}"#)
    }

    /// Reads a top-level string field out of a response body (ids here never contain quotes).
    fn string_field(body: &str, key: &str) -> String {
        let needle = format!(r#""{key}":""#);
        let start = body.find(&needle).expect("field present") + needle.len();
        let end = body[start..].find('"').expect("closing quote") + start;
        body[start..end].to_owned()
    }

    #[tokio::test]
    async fn rule_set_lifecycle_and_tenant_isolation() {
        let g = gw(InMemoryRepo::new(), NoBlobs);
        let t1 = token("t1");
        let t2 = token("t2");
        let (_, body) = text(
            g.handle(
                req(
                    Method::POST,
                    "/api/v1/projects",
                    Some(&t1),
                    r#"{"name":"A"}"#,
                ),
                NOW,
            )
            .await,
        )
        .await;
        let base = format!("/api/v1/projects/{}/rules", project_id(&body));
        let draft = rule_doc(
            "Draft",
            "NRM2",
            r#"{"target":"concrete","category":"wall","waste":0.12}"#,
        );

        let (status, body) = text(
            g.handle(req(Method::POST, &base, Some(&t1), &draft), NOW)
                .await,
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "got {body}");
        assert!(
            body.contains(r#""document":{"name":"Draft","standard":"NRM2""#),
            "got {body}"
        );
        assert!(body.contains(r#""target":"concrete""#), "got {body}");
        let rid = string_field(&body, "id");
        let item = format!("{base}/{rid}");

        let (status, body) =
            text(g.handle(req(Method::GET, &base, Some(&t1), ""), NOW).await).await;
        assert_eq!(status, StatusCode::OK);
        assert!(
            body.starts_with(r#"{"items":[{"#) && body.contains("Draft"),
            "got {body}"
        );

        let (status, _) = text(g.handle(req(Method::GET, &item, Some(&t1), ""), NOW).await).await;
        assert_eq!(status, StatusCode::OK);

        let final_doc = rule_doc("Final", "Custom", "");
        let (status, body) = text(
            g.handle(req(Method::PUT, &item, Some(&t1), &final_doc), NOW)
                .await,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "got {body}");
        assert!(body.contains(r#""name":"Final""#) && body.contains(r#""standard":"Custom""#));

        // Invalid content is refused with each violation's path.
        let bad = rule_doc("X", "bogus", "");
        let (status, body) = text(
            g.handle(req(Method::PUT, &item, Some(&t1), &bad), NOW)
                .await,
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(body.contains(r#""path":"standard""#), "got {body}");
        // Unknown fields are a shape error, not a violation.
        let extra = r#"{"name":"X","standard":"NRM2","rules":[],"owner":"me"}"#;
        let (status, _) = text(
            g.handle(req(Method::POST, &base, Some(&t1), extra), NOW)
                .await,
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        // Another tenant sees the same 404s as for a missing row.
        let (status, _) = text(g.handle(req(Method::GET, &base, Some(&t2), ""), NOW).await).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _) = text(g.handle(req(Method::GET, &item, Some(&t2), ""), NOW).await).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _) = text(
            g.handle(req(Method::PUT, &item, Some(&t2), &final_doc), NOW)
                .await,
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        let missing = format!("{base}/r-999");
        let (status, _) = text(
            g.handle(req(Method::GET, &missing, Some(&t1), ""), NOW)
                .await,
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let res = g.handle(req(Method::POST, &base, None, &draft), NOW).await;
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
        let res = g
            .handle(req(Method::DELETE, &item, Some(&t1), ""), NOW)
            .await;
        assert_eq!(res.status(), StatusCode::METHOD_NOT_ALLOWED);
    }

    #[tokio::test]
    async fn wrong_method_on_models_is_405() {
        let g = gw(InMemoryRepo::new(), NoBlobs);
        let t = token("t1");
        let res = g
            .handle(
                req(Method::DELETE, "/api/v1/projects/p/models", Some(&t), ""),
                NOW,
            )
            .await;
        assert_eq!(res.status(), StatusCode::METHOD_NOT_ALLOWED);
    }

    /// Serves `first` on the first fetch (model creation) and `later` after that.
    struct Swap {
        first: Bytes,
        later: Option<Bytes>,
        calls: std::sync::atomic::AtomicUsize,
    }

    impl BlobSource for Swap {
        async fn fetch(&self, _: &str, _: &str) -> Result<Bytes, BlobError> {
            if self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                Ok(self.first.clone())
            } else {
                self.later.clone().ok_or(BlobError::NotFound)
            }
        }
    }

    const WASTE_RULE: &str = r#"{"target":"concrete","category":"wall","waste":0.12}"#;

    /// Creates a project, a model over `models/p/m.json` and a rule set. Returns their ids.
    async fn seed<B: BlobSource>(
        g: &Gateway<InMemoryRepo, B>,
        tenant: &str,
    ) -> (String, String, String) {
        let t = token(tenant);
        let (_, p) = text(
            g.handle(
                req(
                    Method::POST,
                    "/api/v1/projects",
                    Some(&t),
                    r#"{"name":"A"}"#,
                ),
                NOW,
            )
            .await,
        )
        .await;
        let pid = project_id(&p);
        let (s, m) = text(
            g.handle(
                req(
                    Method::POST,
                    &format!("/api/v1/projects/{pid}/models"),
                    Some(&t),
                    r#"{"neutral_model_key":"s3://models/p/m.json"}"#,
                ),
                NOW,
            )
            .await,
        )
        .await;
        assert_eq!(s, StatusCode::CREATED, "{m}");
        let (s, r) = text(
            g.handle(
                req(
                    Method::POST,
                    &format!("/api/v1/projects/{pid}/rules"),
                    Some(&t),
                    &rule_doc("Std", "Custom", WASTE_RULE),
                ),
                NOW,
            )
            .await,
        )
        .await;
        assert_eq!(s, StatusCode::CREATED, "{r}");
        (pid, string_field(&m, "id"), string_field(&r, "id"))
    }

    async fn takeoff<B: BlobSource>(
        g: &Gateway<InMemoryRepo, B>,
        tenant: &str,
        pid: &str,
        model: &str,
        rule_set: &str,
    ) -> (StatusCode, String) {
        let t = token(tenant);
        let body = format!(r#"{{"model_id":"{model}","rule_set_id":"{rule_set}"}}"#);
        text(
            g.handle(
                req(
                    Method::POST,
                    &format!("/api/v1/projects/{pid}/takeoffs"),
                    Some(&t),
                    &body,
                ),
                NOW,
            )
            .await,
        )
        .await
    }

    #[tokio::test]
    async fn takeoff_runs_to_completion_and_reads_back() {
        let g = gw(InMemoryRepo::new(), Fixture(valid_model()));
        let (pid, mid, rid) = seed(&g, "t1").await;
        let (status, body) = takeoff(&g, "t1", &pid, &mid, &rid).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        assert!(body.contains(r#""status":"completed""#), "{body}");
        assert!(!body.contains(r#""completed_at":null"#), "{body}");
        assert!(
            body.contains(&format!(r#""rule_set_id":"{rid}""#)),
            "{body}"
        );

        let tid = string_field(&body, "id");
        let t = token("t1");
        let (status, body) = text(
            g.handle(
                req(
                    Method::GET,
                    &format!("/api/v1/projects/{pid}/takeoffs/{tid}"),
                    Some(&t),
                    "",
                ),
                NOW,
            )
            .await,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(body.contains(r#""quantities":[{"#), "{body}");
        assert!(body.contains(&format!(r#""rule_id":"{rid}""#)), "{body}");
        assert!(body.contains(r#""unit":"#), "{body}");
    }

    /// Serves the model at `models/p/m.json` and keeps every exported object in memory.
    struct Exports {
        model: Bytes,
        objects: Arc<std::sync::Mutex<BTreeMap<String, Bytes>>>,
    }

    impl BlobSource for Exports {
        async fn fetch(&self, bucket: &str, key: &str) -> Result<Bytes, BlobError> {
            if bucket == "models" && key == "p/m.json" {
                Ok(self.model.clone())
            } else {
                Err(BlobError::NotFound)
            }
        }

        async fn put(&self, bucket: &str, key: &str, body: Bytes) -> Result<(), BlobError> {
            self.objects
                .lock()
                .expect("lock")
                .insert(format!("{bucket}/{key}"), body);
            Ok(())
        }

        fn presign_get(
            &self,
            bucket: &str,
            key: &str,
            expires_secs: u64,
            now: u64,
        ) -> Result<String, BlobError> {
            Ok(format!(
                "https://signed.example/{bucket}/{key}?expires={}",
                now + expires_secs
            ))
        }
    }

    /// Phase 4 path (spec section 17) through the gateway: ingest, rules, takeoff, export.
    #[tokio::test]
    async fn export_carries_each_rules_code_and_note() {
        let objects = Arc::new(std::sync::Mutex::new(BTreeMap::new()));
        let exports = Exports {
            model: valid_model(),
            objects: objects.clone(),
        };
        let g = gw(InMemoryRepo::new(), exports).with_export_bucket("exports");
        let (pid, mid, _) = seed(&g, "t1").await;
        let t = token("t1");
        // A rule set whose wall rule carries the user's own code and note (ADR 0020, ADR 0021).
        let doc = r#"{"name":"Walls","standard":"Custom","rules":[{"target":"concrete","category":"wall","waste":0.12,"code":"C25/30","note":"Pour loss"}]}"#;
        let (s, r) = text(
            g.handle(
                req(
                    Method::POST,
                    &format!("/api/v1/projects/{pid}/rules"),
                    Some(&t),
                    doc,
                ),
                NOW,
            )
            .await,
        )
        .await;
        assert_eq!(s, StatusCode::CREATED, "{r}");
        let rid = string_field(&r, "id");
        let (status, body) = takeoff(&g, "t1", &pid, &mid, &rid).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let tid = string_field(&body, "id");
        let (status, body) = text(
            g.handle(
                req(
                    Method::POST,
                    &format!("/api/v1/projects/{pid}/takeoffs/{tid}/export"),
                    Some(&t),
                    r#"{"format":"csv"}"#,
                ),
                NOW,
            )
            .await,
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let key = string_field(&body, "key");
        let stored = objects
            .lock()
            .expect("lock")
            .get(&format!("exports/{key}"))
            .cloned()
            .expect("csv object stored");
        let csv = String::from_utf8(stored.to_vec()).expect("utf8");

        // Fields in this export contain no commas, so a plain split reads each column.
        let mut lines = csv.lines();
        let header: Vec<&str> = lines.next().expect("header").split(',').collect();
        let code_col = header
            .iter()
            .position(|h| *h == "rule_code")
            .expect("rule_code column");
        let note_col = header
            .iter()
            .position(|h| *h == "rule_note")
            .expect("rule_note column");
        let mut with_rule = 0;
        for line in lines {
            let cells: Vec<&str> = line.split(',').collect();
            if cells[code_col] == "C25/30" {
                assert_eq!(cells[note_col], "Pour loss", "{line}");
                with_rule += 1;
            } else {
                assert_eq!(cells[code_col], "", "no rule, so no code: {line}");
                assert_eq!(cells[note_col], "", "no rule, so no note: {line}");
            }
        }
        assert!(
            with_rule > 0,
            "the wall rule must match a concrete quantity: {csv}"
        );
    }

    #[tokio::test]
    async fn export_after_takeoff_writes_csv_and_xlsx_to_the_bucket() {
        let objects = Arc::new(std::sync::Mutex::new(BTreeMap::new()));
        let exports = Exports {
            model: valid_model(),
            objects: objects.clone(),
        };
        let g = gw(InMemoryRepo::new(), exports).with_export_bucket("exports");
        let (pid, mid, rid) = seed(&g, "t1").await;
        let (status, body) = takeoff(&g, "t1", &pid, &mid, &rid).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let tid = string_field(&body, "id");
        let t = token("t1");
        let (_, detail) = text(
            g.handle(
                req(
                    Method::GET,
                    &format!("/api/v1/projects/{pid}/takeoffs/{tid}"),
                    Some(&t),
                    "",
                ),
                NOW,
            )
            .await,
        )
        .await;
        let quantity_count = detail.matches(r#""provenance":"#).count();
        assert!(quantity_count > 0, "fixture must produce quantities");

        let export = |format: &str| {
            req(
                Method::POST,
                &format!("/api/v1/projects/{pid}/takeoffs/{tid}/export"),
                Some(&t),
                &format!(r#"{{"format":"{format}"}}"#),
            )
        };

        // CSV: one header line plus one line per quantity, with no money column.
        let (status, body) = text(g.handle(export("csv"), NOW).await).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        assert!(body.contains(r#""format":"csv""#), "{body}");
        assert!(
            body.contains(r#""url":"https://signed.example/exports/exports/t1/"#),
            "{body}"
        );
        assert!(body.contains(r#""expires_in":900"#), "{body}");
        let key = string_field(&body, "key");
        assert!(
            key.starts_with(&format!("exports/t1/{pid}/{tid}/")),
            "{key}"
        );
        assert!(key.ends_with(".csv"), "{key}");
        let stored = objects
            .lock()
            .expect("lock")
            .get(&format!("exports/{key}"))
            .cloned()
            .expect("csv object stored");
        let csv = String::from_utf8(stored.to_vec()).expect("utf8");
        assert_eq!(csv.lines().count(), quantity_count + 1, "{csv}");
        assert!(csv.starts_with("takeoff_id,element_id,classification,quantity,unit,"));
        assert!(csv.contains(&tid) && csv.contains(&rid), "{csv}");
        let lower = csv.to_lowercase();
        // boundary-allow: the test lists the banned words on purpose.
        for banned in ["cost", "price", "rate", "currency", "money", "$"] {
            assert!(
                !lower.contains(banned),
                "export must not carry {banned}: {csv}"
            );
        }

        // XLSX: a zip container with the workbook parts, stored under the same bucket.
        let (status, body) = text(g.handle(export("xlsx"), NOW).await).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let key = string_field(&body, "key");
        assert!(key.ends_with(".xlsx"), "{key}");
        let stored = objects
            .lock()
            .expect("lock")
            .get(&format!("exports/{key}"))
            .cloned()
            .expect("xlsx object stored");
        assert_eq!(&stored[..4], b"PK\x03\x04");
        for part in [
            "xl/workbook.xml",
            "xl/worksheets/sheet1.xml",
            "[Content_Types].xml",
        ] {
            assert!(
                stored.windows(part.len()).any(|w| w == part.as_bytes()),
                "missing part {part}"
            );
        }

        // Another tenant cannot export this takeoff.
        let (status, body) = text(
            g.handle(
                req(
                    Method::POST,
                    &format!("/api/v1/projects/{pid}/takeoffs/{tid}/export"),
                    Some(&token("t2")),
                    r#"{"format":"csv"}"#,
                ),
                NOW,
            )
            .await,
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{body}");

        // Unknown format is a 400 and writes nothing.
        let before = objects.lock().expect("lock").len();
        let (status, body) = text(g.handle(export("xml"), NOW).await).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert!(body.contains("invalid_format"), "{body}");
        assert_eq!(objects.lock().expect("lock").len(), before);
    }

    #[tokio::test]
    async fn export_without_a_bucket_is_503_and_writes_nothing() {
        let g = gw(InMemoryRepo::new(), Fixture(valid_model()));
        let (pid, mid, rid) = seed(&g, "t1").await;
        let (_, body) = takeoff(&g, "t1", &pid, &mid, &rid).await;
        let tid = string_field(&body, "id");
        let (status, body) = text(
            g.handle(
                req(
                    Method::POST,
                    &format!("/api/v1/projects/{pid}/takeoffs/{tid}/export"),
                    Some(&token("t1")),
                    r#"{"format":"csv"}"#,
                ),
                NOW,
            )
            .await,
        )
        .await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
        assert!(body.contains("object_store_unavailable"), "{body}");
    }

    #[tokio::test]
    async fn takeoff_records_missing_object_as_failed() {
        let blobs = Swap {
            first: valid_model(),
            later: None,
            calls: std::sync::atomic::AtomicUsize::new(0),
        };
        let g = gw(InMemoryRepo::new(), blobs);
        let (pid, mid, rid) = seed(&g, "t1").await;
        let (status, body) = takeoff(&g, "t1", &pid, &mid, &rid).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        assert!(body.contains(r#""status":"failed""#), "{body}");
        assert!(
            body.contains(r#""failure_reason":"neutral model object is missing""#),
            "{body}"
        );
    }

    #[tokio::test]
    async fn takeoff_records_unreadable_model_as_failed() {
        let blobs = Swap {
            first: valid_model(),
            later: Some(Bytes::from_static(b"not json")),
            calls: std::sync::atomic::AtomicUsize::new(0),
        };
        let g = gw(InMemoryRepo::new(), blobs);
        let (pid, mid, rid) = seed(&g, "t1").await;
        let (_, body) = takeoff(&g, "t1", &pid, &mid, &rid).await;
        assert!(body.contains(r#""status":"failed""#), "{body}");
        assert!(
            body.contains(r#""failure_reason":"neutral model could not be read""#),
            "{body}"
        );
    }

    #[tokio::test]
    async fn takeoffs_are_tenant_scoped() {
        let g = gw(InMemoryRepo::new(), Fixture(valid_model()));
        let (pid, mid, rid) = seed(&g, "t1").await;
        let (_, body) = takeoff(&g, "t1", &pid, &mid, &rid).await;
        let tid = string_field(&body, "id");
        let other = token("t2");

        let list = g
            .handle(
                req(
                    Method::GET,
                    &format!("/api/v1/projects/{pid}/takeoffs"),
                    Some(&other),
                    "",
                ),
                NOW,
            )
            .await;
        assert_eq!(list.status(), StatusCode::NOT_FOUND);

        let one = g
            .handle(
                req(
                    Method::GET,
                    &format!("/api/v1/projects/{pid}/takeoffs/{tid}"),
                    Some(&other),
                    "",
                ),
                NOW,
            )
            .await;
        assert_eq!(one.status(), StatusCode::NOT_FOUND);

        let (status, _) = takeoff(&g, "t2", &pid, &mid, &rid).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn takeoff_rejects_unknown_model_and_bad_body() {
        let g = gw(InMemoryRepo::new(), Fixture(valid_model()));
        let (pid, _, rid) = seed(&g, "t1").await;
        let (status, _) = takeoff(&g, "t1", &pid, "no-such-model", &rid).await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        let t = token("t1");
        let res = g
            .handle(
                req(
                    Method::POST,
                    &format!("/api/v1/projects/{pid}/takeoffs"),
                    Some(&t),
                    r#"{"model_id":"x"}"#,
                ),
                NOW,
            )
            .await;
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn takeoff_audit_has_one_created_row_per_quantity() {
        let g = gw(InMemoryRepo::new(), Fixture(valid_model()));
        let (pid, mid, rid) = seed(&g, "t1").await;
        let (_, body) = takeoff(&g, "t1", &pid, &mid, &rid).await;
        let tid = string_field(&body, "id");
        let t = token("t1");

        let (_, quantities) = text(
            g.handle(
                req(
                    Method::GET,
                    &format!("/api/v1/projects/{pid}/takeoffs/{tid}"),
                    Some(&t),
                    "",
                ),
                NOW,
            )
            .await,
        )
        .await;
        let (status, audit) = text(
            g.handle(
                req(
                    Method::GET,
                    &format!("/api/v1/projects/{pid}/takeoffs/{tid}/audit"),
                    Some(&t),
                    "",
                ),
                NOW,
            )
            .await,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{audit}");
        let events = audit.matches(r#""quantity_id":"#).count();
        assert!(events > 0, "{audit}");
        // The response also lists measurements, which carry element_id; count quantities only.
        let quantity_part = quantities
            .split_once(r#""measurements":["#)
            .expect("measurements array present")
            .0;
        assert_eq!(events, quantity_part.matches(r#""element_id":"#).count());
        assert_eq!(audit.matches(r#""kind":"created""#).count(), events);
        assert_eq!(audit.matches(r#""changed_by":"u1""#).count(), events);
        assert_eq!(audit.matches(r#""old_value":null"#).count(), events);

        let other = token("t2");
        let res = g
            .handle(
                req(
                    Method::GET,
                    &format!("/api/v1/projects/{pid}/takeoffs/{tid}/audit"),
                    Some(&other),
                    "",
                ),
                NOW,
            )
            .await;
        assert_eq!(res.status(), StatusCode::NOT_FOUND);

        let res = g
            .handle(
                req(
                    Method::GET,
                    &format!("/api/v1/projects/{pid}/takeoffs/no-such/audit"),
                    Some(&t),
                    "",
                ),
                NOW,
            )
            .await;
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
    }

    /// Every string value stored under `"key":"..."` in `body`, in order.
    fn all_values(body: &str, key: &str) -> Vec<String> {
        let needle = format!(r#""{key}":""#);
        body.match_indices(&needle)
            .map(|(i, _)| {
                let start = i + needle.len();
                let end = body[start..].find('"').expect("closing quote") + start;
                body[start..end].to_owned()
            })
            .collect()
    }

    #[tokio::test]
    async fn every_quantity_traces_to_a_measurement_and_its_rule() {
        let g = gw(InMemoryRepo::new(), Fixture(valid_model()));
        let (pid, mid, rid) = seed(&g, "t1").await;
        let (_, body) = takeoff(&g, "t1", &pid, &mid, &rid).await;
        let tid = string_field(&body, "id");
        let t = token("t1");
        let (status, detail) = text(
            g.handle(
                req(
                    Method::GET,
                    &format!("/api/v1/projects/{pid}/takeoffs/{tid}"),
                    Some(&t),
                    "",
                ),
                NOW,
            )
            .await,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{detail}");

        let (quantities, measurements) = detail
            .split_once(r#""measurements":["#)
            .expect("measurements array present");
        let refs = all_values(quantities, "measurement_id");
        let measured_ids = all_values(measurements, "id");
        assert!(!refs.is_empty(), "{detail}");
        assert_eq!(refs.len(), measured_ids.len(), "{detail}");
        for r in &refs {
            assert!(
                measured_ids.contains(r),
                "quantity points at {r}, not stored: {detail}"
            );
        }
        assert!(all_values(quantities, "rule_id").iter().all(|r| *r == rid));
        assert!(all_values(measurements, "rule_id")
            .iter()
            .all(|r| *r == rid));
    }

    /// Serves one object per key, so two models can be different sizes.
    struct Objects(Vec<(&'static str, Bytes)>);

    impl BlobSource for Objects {
        async fn fetch(&self, _: &str, key: &str) -> Result<Bytes, BlobError> {
            self.0
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, b)| b.clone())
                .ok_or(BlobError::NotFound)
        }
    }

    #[tokio::test]
    async fn takeoffs_compare_reports_added_elements_and_guards_inputs() {
        let blobs = Objects(vec![
            (
                "p/m.json",
                Bytes::from(ingest::mock_neutral_model_bytes(3, 1)),
            ),
            (
                "p/m2.json",
                Bytes::from(ingest::mock_neutral_model_bytes(5, 1)),
            ),
        ]);
        let g = gw(InMemoryRepo::new(), blobs);
        let (pid, m1, rid) = seed(&g, "t1").await;
        let t = token("t1");
        let (s, m2_body) = text(
            g.handle(
                req(
                    Method::POST,
                    &format!("/api/v1/projects/{pid}/models"),
                    Some(&t),
                    r#"{"neutral_model_key":"s3://models/p/m2.json"}"#,
                ),
                NOW,
            )
            .await,
        )
        .await;
        assert_eq!(s, StatusCode::CREATED, "{m2_body}");
        let m2 = string_field(&m2_body, "id");
        let (_, b1) = takeoff(&g, "t1", &pid, &m1, &rid).await;
        let t1 = string_field(&b1, "id");
        let (_, b2) = takeoff(&g, "t1", &pid, &m2, &rid).await;
        let t2 = string_field(&b2, "id");

        let compare_path = |base: &str, with: Option<&str>| match with {
            Some(w) => format!("/api/v1/projects/{pid}/takeoffs/{base}/compare?with={w}"),
            None => format!("/api/v1/projects/{pid}/takeoffs/{base}/compare"),
        };
        let get = |path: String, tenant: &str| {
            let g = &g;
            let t = token(tenant);
            async move { g.handle(req(Method::GET, &path, Some(&t), ""), NOW).await }
        };

        let (s, same) = text(get(compare_path(&t1, Some(&t1)), "t1").await).await;
        assert_eq!(s, StatusCode::OK, "{same}");
        assert!(
            same.contains(r#""added":[],"removed":[],"changed":[],"unchanged":"#),
            "{same}"
        );

        let (s, diff) = text(get(compare_path(&t1, Some(&t2)), "t1").await).await;
        assert_eq!(s, StatusCode::OK, "{diff}");
        assert!(
            !diff.contains(r#""added":[],"#),
            "the larger model's extra elements should be added: {diff}"
        );

        let (s, body) = text(get(compare_path(&t1, None), "t1").await).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{body}");
        let (s, _) = text(get(compare_path(&t1, Some("no-such")), "t1").await).await;
        assert_eq!(s, StatusCode::NOT_FOUND);
        let (s, _) = text(get(compare_path(&t1, Some(&t2)), "t2").await).await;
        assert_eq!(s, StatusCode::NOT_FOUND, "other tenant must not compare");
    }
}

#[cfg(test)]
mod local_mode_tests {
    //! Local single-user mode (ADR 0019): the local identity, token priority, and the
    //! local file route's tenant and bucket checks.
    use super::blobs::NoBlobs;
    use super::repo::InMemoryRepo;
    use super::*;
    use http_body_util::BodyExt;
    use std::collections::HashMap;

    const NOW: u64 = 1_000;

    fn local_identity() -> Identity {
        Identity {
            sub: "local".to_owned(),
            tenant_id: "local".to_owned(),
        }
    }

    /// In-memory objects keyed by (bucket, key).
    #[derive(Default)]
    struct Objects(HashMap<(String, String), Bytes>);

    impl BlobSource for Objects {
        async fn fetch(&self, bucket: &str, key: &str) -> Result<Bytes, BlobError> {
            self.0
                .get(&(bucket.to_owned(), key.to_owned()))
                .cloned()
                .ok_or(BlobError::NotFound)
        }
    }

    fn with_objects() -> Objects {
        let mut objects = Objects::default();
        objects.0.insert(
            ("exports".into(), "exports/local/p1/a.csv".into()),
            Bytes::from_static(b"element,quantity\n"),
        );
        objects.0.insert(
            ("exports".into(), "exports/other/p1/b.csv".into()),
            Bytes::from_static(b"secret\n"),
        );
        objects
    }

    fn req(method: Method, path: &str, auth: Option<&str>, body: &str) -> Request<Bytes> {
        let mut b = Request::builder().method(method).uri(path);
        if let Some(t) = auth {
            b = b.header(header::AUTHORIZATION, format!("Bearer {t}"));
        }
        b.body(Bytes::from(body.to_owned())).expect("request")
    }

    async fn status_and_body(res: Response<Full<Bytes>>) -> (StatusCode, Bytes) {
        let status = res.status();
        let bytes = res
            .into_body()
            .collect()
            .await
            .expect("infallible")
            .to_bytes();
        (status, bytes)
    }

    #[tokio::test]
    async fn local_identity_serves_requests_without_a_token() {
        let g =
            Gateway::new(None, InMemoryRepo::new(), NoBlobs).with_local_identity(local_identity());
        let res = g
            .handle(
                req(
                    Method::POST,
                    "/api/v1/projects",
                    None,
                    r#"{"name":"Site A"}"#,
                ),
                NOW,
            )
            .await;
        assert_eq!(res.status(), StatusCode::CREATED);
    }

    #[tokio::test]
    async fn without_a_validator_or_local_identity_routes_fail_closed() {
        let g = Gateway::new(None, InMemoryRepo::new(), NoBlobs);
        let res = g
            .handle(
                req(Method::POST, "/api/v1/projects", None, r#"{"name":"x"}"#),
                NOW,
            )
            .await;
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn a_configured_validator_takes_priority_over_the_local_identity() {
        let validator = Validator::new(b"test-secret-not-for-production").with_issuer("idp");
        let g = Gateway::new(Some(validator), InMemoryRepo::new(), NoBlobs)
            .with_local_identity(local_identity());
        let res = g
            .handle(
                req(Method::POST, "/api/v1/projects", None, r#"{"name":"x"}"#),
                NOW,
            )
            .await;
        assert_eq!(
            res.status(),
            StatusCode::UNAUTHORIZED,
            "no token, so no access"
        );
    }

    #[tokio::test]
    async fn local_file_route_serves_the_callers_own_export_with_its_type() {
        let g = Gateway::new(None, InMemoryRepo::new(), with_objects())
            .with_local_identity(local_identity())
            .with_export_bucket("exports");
        let res = g
            .handle(
                req(
                    Method::GET,
                    "/api/v1/local-files/exports/exports/local/p1/a.csv",
                    None,
                    "",
                ),
                NOW,
            )
            .await;
        let content_type = res.headers().get(header::CONTENT_TYPE).cloned();
        let (status, body) = status_and_body(res).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(&body[..], b"element,quantity\n");
        assert_eq!(content_type.unwrap(), "text/csv; charset=utf-8");
    }

    #[tokio::test]
    async fn local_file_route_never_serves_another_tenants_export() {
        let g = Gateway::new(None, InMemoryRepo::new(), with_objects())
            .with_local_identity(local_identity())
            .with_export_bucket("exports");
        let res = g
            .handle(
                req(
                    Method::GET,
                    "/api/v1/local-files/exports/exports/other/p1/b.csv",
                    None,
                    "",
                ),
                NOW,
            )
            .await;
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn local_file_route_only_serves_the_export_bucket() {
        let g = Gateway::new(None, InMemoryRepo::new(), with_objects())
            .with_local_identity(local_identity())
            .with_export_bucket("exports");
        let res = g
            .handle(
                req(
                    Method::GET,
                    "/api/v1/local-files/models/exports/local/p1/a.csv",
                    None,
                    "",
                ),
                NOW,
            )
            .await;
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn local_file_route_needs_the_local_identity_and_a_get() {
        let g =
            Gateway::new(None, InMemoryRepo::new(), with_objects()).with_export_bucket("exports");
        let res = g
            .handle(
                req(
                    Method::GET,
                    "/api/v1/local-files/exports/exports/local/p1/a.csv",
                    None,
                    "",
                ),
                NOW,
            )
            .await;
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

        let g = Gateway::new(None, InMemoryRepo::new(), with_objects())
            .with_local_identity(local_identity())
            .with_export_bucket("exports");
        let res = g
            .handle(
                req(
                    Method::POST,
                    "/api/v1/local-files/exports/exports/local/p1/a.csv",
                    None,
                    "",
                ),
                NOW,
            )
            .await;
        assert_eq!(res.status(), StatusCode::METHOD_NOT_ALLOWED);
    }
}
