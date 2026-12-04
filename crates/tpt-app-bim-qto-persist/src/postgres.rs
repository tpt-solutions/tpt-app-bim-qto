// SPDX-License-Identifier: MIT OR Apache-2.0
//! Postgres adapter for the gateway's [`Repo`] (spec §8, ADR 0006).
//!
//! Every query runs in a transaction that first sets `app.tenant_id` to the caller's
//! tenant. The RLS policies in `migrations/` key on that setting, so a query cannot see
//! another tenant's rows even if a `WHERE` clause is missing. The `tenant_id` filters in
//! the SQL are a second layer, not the only one.
//!
//! The connection is plain TCP (`NoTls`), like the object store. Connect as a role that
//! does not own the tables and is not a superuser: owners and superusers bypass RLS
//! unless it is forced, and superusers bypass it always.

use deadpool_postgres::{Manager, ManagerConfig, Object, Pool, RecyclingMethod, Runtime};
use tokio_postgres::{NoTls, Row};
use tpt_app_bim_qto_api::repo::{
    AuditRecord, MeasurementRecord, ModelRecord, ProjectRecord, QuantityRecord, Repo, RepoError,
    RuleSetRecord, TakeoffRecord,
};
use tpt_app_bim_qto_audit::AuditEvent;
use tpt_app_bim_qto_rules::takeoff::Measurement;

/// Pooled Postgres repository.
#[derive(Clone)]
pub struct PgRepo {
    pool: Pool,
}

/// Why a [`PgRepo`] could not be built.
#[derive(Debug)]
pub enum PgConfigError {
    /// The connection string did not parse.
    BadUrl,
    /// The pool could not be built.
    Pool(String),
}

impl std::fmt::Display for PgConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PgConfigError::BadUrl => {
                write!(f, "database URL is not a valid Postgres connection string")
            }
            PgConfigError::Pool(e) => write!(f, "could not build the connection pool: {e}"),
        }
    }
}

impl std::error::Error for PgConfigError {}

impl PgRepo {
    /// Builds a pool from a `postgres://user:pass@host:port/db` URL. No connection is made
    /// until the first request, so the server starts even if the database is down.
    pub fn connect(url: &str, max_connections: usize) -> Result<Self, PgConfigError> {
        let config: tokio_postgres::Config = url.parse().map_err(|_| PgConfigError::BadUrl)?;
        let manager = Manager::from_config(
            config,
            NoTls,
            ManagerConfig {
                recycling_method: RecyclingMethod::Fast,
            },
        );
        let pool = Pool::builder(manager)
            .max_size(max_connections)
            .runtime(Runtime::Tokio1)
            .build()
            .map_err(|e| PgConfigError::Pool(e.to_string()))?;
        Ok(Self { pool })
    }

    async fn client(&self) -> Result<Object, RepoError> {
        self.pool.get().await.map_err(|_| unavailable())
    }
}

/// Runs `f` in a transaction scoped to `tenant`. The transaction commits only if `f` succeeds.
macro_rules! in_tenant {
    ($self:ident, $tenant:expr, |$tx:ident| $body:expr) => {{
        let mut client = $self.client().await?;
        let $tx = scoped(&mut client, $tenant).await?;
        let out = $body;
        match out {
            Ok(v) => {
                $tx.commit().await.map_err(|_| unavailable())?;
                Ok(v)
            }
            Err(e) => Err(e),
        }
    }};
}

async fn scoped<'a>(
    client: &'a mut Object,
    tenant: &str,
) -> Result<deadpool_postgres::Transaction<'a>, RepoError> {
    let tx = client.transaction().await.map_err(|_| unavailable())?;
    // `true` makes the setting local to this transaction, so it cannot leak to the next user of the pooled connection.
    tx.execute("SELECT set_config('app.tenant_id', $1, true)", &[&tenant])
        .await
        .map_err(|_| unavailable())?;
    Ok(tx)
}

fn unavailable() -> RepoError {
    // The database error text can contain SQL and parameter values, so it is not returned.
    RepoError::Unavailable("database request failed".into())
}

fn bad_id(what: &str) -> RepoError {
    RepoError::Rejected(format!("{what} is not a valid id"))
}

/// True for the canonical 8-4-4-4-12 hexadecimal form. Ids are UUIDs in the schema, and
/// anything else is rejected before it reaches SQL.
fn is_uuid(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
}

fn model_from_row(row: &Row, tenant: &str) -> Result<ModelRecord, RepoError> {
    let version: i32 = row.get("version");
    Ok(ModelRecord {
        id: row.get("id"),
        project_id: row.get("project_id"),
        tenant_id: tenant.to_owned(),
        name: row.get("name"),
        neutral_model_key: row.get("neutral_model_key"),
        version: u32::try_from(version).map_err(|_| unavailable())?,
    })
}

const RULE_SET_COLUMNS: &str = "id::text AS id, project_id::text AS project_id, name, standard, \
     rules::text AS rules, (EXTRACT(EPOCH FROM updated_at))::bigint AS updated_at";

fn rule_set_from_row(row: &Row, tenant: &str) -> Result<RuleSetRecord, RepoError> {
    Ok(RuleSetRecord {
        id: row.get("id"),
        project_id: row.get("project_id"),
        tenant_id: tenant.to_owned(),
        name: row.get("name"),
        standard: row.get("standard"),
        rules_json: row.get("rules"),
        updated_at: row.get("updated_at"),
    })
}

const MODEL_COLUMNS: &str =
    "id::text AS id, project_id::text AS project_id, name, neutral_model_key, version";

impl Repo for PgRepo {
    async fn create_project(&self, tenant: &str, name: &str) -> Result<ProjectRecord, RepoError> {
        if !is_uuid(tenant) {
            return Err(bad_id("tenant"));
        }
        in_tenant!(self, tenant, |tx| {
            let row = tx
                .query_one(
                    "INSERT INTO projects (id, name, tenant_id) \
                     VALUES (gen_random_uuid(), $1, $2::text::uuid) \
                     RETURNING id::text AS id, name",
                    &[&name, &tenant],
                )
                .await
                .map_err(|_| unavailable());
            row.map(|r| ProjectRecord {
                id: r.get("id"),
                tenant_id: tenant.to_owned(),
                name: r.get("name"),
            })
        })
    }

    async fn list_projects(&self, tenant: &str) -> Result<Vec<ProjectRecord>, RepoError> {
        if !is_uuid(tenant) {
            return Ok(Vec::new());
        }
        in_tenant!(self, tenant, |tx| {
            let rows = tx
                .query(
                    "SELECT id::text AS id, name FROM projects                      WHERE tenant_id = $1::text::uuid ORDER BY created_at, id",
                    &[&tenant],
                )
                .await
                .map_err(|_| unavailable());
            rows.map(|rows| {
                rows.iter()
                    .map(|r| ProjectRecord {
                        id: r.get("id"),
                        tenant_id: tenant.to_owned(),
                        name: r.get("name"),
                    })
                    .collect()
            })
        })
    }

    async fn project_exists(&self, tenant: &str, project: &str) -> Result<bool, RepoError> {
        if !is_uuid(tenant) || !is_uuid(project) {
            return Ok(false);
        }
        in_tenant!(self, tenant, |tx| {
            tx.query_one(
                "SELECT EXISTS (SELECT 1 FROM projects WHERE id = $1::text::uuid AND tenant_id = $2::text::uuid)",
                &[&project, &tenant],
            )
            .await
            .map(|r| r.get::<_, bool>(0))
            .map_err(|_| unavailable())
        })
    }

    async fn create_model(
        &self,
        tenant: &str,
        project: &str,
        name: &str,
        neutral_model_key: &str,
    ) -> Result<ModelRecord, RepoError> {
        if !is_uuid(tenant) {
            return Err(bad_id("tenant"));
        }
        if !is_uuid(project) {
            return Err(RepoError::Rejected(
                "project is not owned by this tenant".into(),
            ));
        }
        in_tenant!(self, tenant, |tx| {
            // Lock the project row so two uploads to the same project cannot pick the same version.
            let owned = tx
                .query_opt(
                    "SELECT id FROM projects WHERE id = $1::text::uuid AND tenant_id = $2::text::uuid FOR UPDATE",
                    &[&project, &tenant],
                )
                .await
                .map_err(|_| unavailable());
            match owned {
                Err(e) => Err(e),
                Ok(None) => Err(RepoError::Rejected(
                    "project is not owned by this tenant".into(),
                )),
                Ok(Some(_)) => {
                    let next = tx
                        .query_one(
                            "SELECT COALESCE(MAX(version), 0) + 1 FROM models WHERE project_id = $1::text::uuid",
                            &[&project],
                        )
                        .await
                        .map(|r| r.get::<_, i32>(0))
                        .map_err(|_| unavailable());
                    match next {
                        Err(e) => Err(e),
                        Ok(version) => tx
                            .query_one(
                                "INSERT INTO models (id, tenant_id, project_id, name, neutral_model_key, version) \
                                 VALUES (gen_random_uuid(), $1::text::uuid, $2::text::uuid, $3, $4, $5) \
                                 RETURNING id::text AS id, project_id::text AS project_id, name, neutral_model_key, version",
                                &[&tenant, &project, &name, &neutral_model_key, &version],
                            )
                            .await
                            .map_err(|_| unavailable())
                            .and_then(|r| model_from_row(&r, tenant)),
                    }
                }
            }
        })
    }

    async fn list_models(
        &self,
        tenant: &str,
        project: &str,
    ) -> Result<Vec<ModelRecord>, RepoError> {
        if !is_uuid(tenant) || !is_uuid(project) {
            return Ok(Vec::new());
        }
        in_tenant!(self, tenant, |tx| {
            let sql = format!(
                "SELECT {MODEL_COLUMNS} FROM models \
                 WHERE project_id = $1::text::uuid AND tenant_id = $2::text::uuid ORDER BY version"
            );
            let rows = tx
                .query(sql.as_str(), &[&project, &tenant])
                .await
                .map_err(|_| unavailable());
            rows.and_then(|rows| rows.iter().map(|r| model_from_row(r, tenant)).collect())
        })
    }

    async fn get_model(
        &self,
        tenant: &str,
        project: &str,
        model: &str,
    ) -> Result<Option<ModelRecord>, RepoError> {
        if !is_uuid(tenant) || !is_uuid(project) || !is_uuid(model) {
            return Ok(None);
        }
        in_tenant!(self, tenant, |tx| {
            let sql = format!(
                "SELECT {MODEL_COLUMNS} FROM models \
                 WHERE id = $1::text::uuid AND project_id = $2::text::uuid AND tenant_id = $3::text::uuid"
            );
            let row = tx
                .query_opt(sql.as_str(), &[&model, &project, &tenant])
                .await
                .map_err(|_| unavailable());
            row.and_then(|r| r.map(|r| model_from_row(&r, tenant)).transpose())
        })
    }

    async fn create_rule_set(
        &self,
        tenant: &str,
        project: &str,
        name: &str,
        standard: &str,
        rules_json: &str,
    ) -> Result<RuleSetRecord, RepoError> {
        if !is_uuid(tenant) {
            return Err(bad_id("tenant"));
        }
        if !is_uuid(project) {
            return Err(RepoError::Rejected(
                "project is not owned by this tenant".into(),
            ));
        }
        in_tenant!(self, tenant, |tx| {
            // The project lookup runs under RLS, so another tenant's project is not visible here.
            let owned = tx
                .query_opt(
                    "SELECT id FROM projects WHERE id = $1::text::uuid AND tenant_id = $2::text::uuid",
                    &[&project, &tenant],
                )
                .await
                .map_err(|_| unavailable());
            match owned {
                Err(e) => Err(e),
                Ok(None) => Err(RepoError::Rejected(
                    "project is not owned by this tenant".into(),
                )),
                Ok(Some(_)) => {
                    let sql = format!(
                        "INSERT INTO rule_sets (id, tenant_id, project_id, name, standard, rules) \
                         VALUES (gen_random_uuid(), $1::text::uuid, $2::text::uuid, $3, $4, $5::text::jsonb) \
                         RETURNING {RULE_SET_COLUMNS}"
                    );
                    tx.query_one(
                        sql.as_str(),
                        &[&tenant, &project, &name, &standard, &rules_json],
                    )
                    .await
                    .map_err(|_| unavailable())
                    .and_then(|r| rule_set_from_row(&r, tenant))
                }
            }
        })
    }

    async fn list_rule_sets(
        &self,
        tenant: &str,
        project: &str,
    ) -> Result<Vec<RuleSetRecord>, RepoError> {
        if !is_uuid(tenant) || !is_uuid(project) {
            return Ok(Vec::new());
        }
        in_tenant!(self, tenant, |tx| {
            let sql = format!(
                "SELECT {RULE_SET_COLUMNS} FROM rule_sets \
                 WHERE project_id = $1::text::uuid AND tenant_id = $2::text::uuid ORDER BY created_at, id"
            );
            let rows = tx
                .query(sql.as_str(), &[&project, &tenant])
                .await
                .map_err(|_| unavailable());
            rows.and_then(|rows| rows.iter().map(|r| rule_set_from_row(r, tenant)).collect())
        })
    }

    async fn get_rule_set(
        &self,
        tenant: &str,
        project: &str,
        rule_set: &str,
    ) -> Result<Option<RuleSetRecord>, RepoError> {
        if !is_uuid(tenant) || !is_uuid(project) || !is_uuid(rule_set) {
            return Ok(None);
        }
        in_tenant!(self, tenant, |tx| {
            let sql = format!(
                "SELECT {RULE_SET_COLUMNS} FROM rule_sets \
                 WHERE id = $1::text::uuid AND project_id = $2::text::uuid AND tenant_id = $3::text::uuid"
            );
            let row = tx
                .query_opt(sql.as_str(), &[&rule_set, &project, &tenant])
                .await
                .map_err(|_| unavailable());
            row.and_then(|r| r.map(|r| rule_set_from_row(&r, tenant)).transpose())
        })
    }

    async fn update_rule_set(
        &self,
        tenant: &str,
        project: &str,
        rule_set: &str,
        name: &str,
        standard: &str,
        rules_json: &str,
    ) -> Result<Option<RuleSetRecord>, RepoError> {
        if !is_uuid(tenant) || !is_uuid(project) || !is_uuid(rule_set) {
            return Ok(None);
        }
        in_tenant!(self, tenant, |tx| {
            let sql = format!(
                "UPDATE rule_sets SET name = $4, standard = $5, rules = $6::text::jsonb, updated_at = NOW() \
                 WHERE id = $1::text::uuid AND project_id = $2::text::uuid AND tenant_id = $3::text::uuid \
                 RETURNING {RULE_SET_COLUMNS}"
            );
            let row = tx
                .query_opt(
                    sql.as_str(),
                    &[&rule_set, &project, &tenant, &name, &standard, &rules_json],
                )
                .await
                .map_err(|_| unavailable());
            row.and_then(|r| r.map(|r| rule_set_from_row(&r, tenant)).transpose())
        })
    }

    async fn create_takeoff(
        &self,
        tenant: &str,
        project: &str,
        model: &str,
        rule_set: &str,
    ) -> Result<TakeoffRecord, RepoError> {
        if !is_uuid(tenant) {
            return Err(bad_id("tenant"));
        }
        if !is_uuid(project) {
            return Err(RepoError::Rejected(
                "project is not owned by this tenant".into(),
            ));
        }
        if !is_uuid(model) || !is_uuid(rule_set) {
            return Err(bad_id("model or rule set"));
        }
        in_tenant!(self, tenant, |tx| {
            // The foreign keys do not apply RLS, so check here that the model and rule set are in this project.
            let refs = tx
                .query_opt(
                    "SELECT 1 FROM models m JOIN rule_sets r ON r.project_id = m.project_id \
                     WHERE m.id = $1::text::uuid AND r.id = $2::text::uuid AND m.project_id = $3::text::uuid",
                    &[&model, &rule_set, &project],
                )
                .await
                .map_err(|_| unavailable());
            match refs {
                Err(e) => Err(e),
                Ok(None) => Err(RepoError::Rejected(
                    "model or rule set is not in this project".into(),
                )),
                Ok(Some(_)) => {
                    let sql = format!(
                        "INSERT INTO takeoffs (id, tenant_id, project_id, model_id, rule_set_id, status) \
                         VALUES (gen_random_uuid(), $1::text::uuid, $2::text::uuid, $3::text::uuid, $4::text::uuid, 'pending') \
                         RETURNING {TAKEOFF_COLUMNS}"
                    );
                    tx.query_one(sql.as_str(), &[&tenant, &project, &model, &rule_set])
                        .await
                        .map_err(|_| unavailable())
                        .and_then(|r| takeoff_from_row(&r, tenant))
                }
            }
        })
    }

    async fn set_takeoff_status(
        &self,
        tenant: &str,
        project: &str,
        takeoff: &str,
        status: &str,
        reason: Option<&str>,
    ) -> Result<Option<TakeoffRecord>, RepoError> {
        if !is_uuid(tenant) || !is_uuid(project) || !is_uuid(takeoff) {
            return Ok(None);
        }
        in_tenant!(self, tenant, |tx| {
            let sql = format!(
                "UPDATE takeoffs SET status = $4, failure_reason = $5, \
                 completed_at = CASE WHEN $4 IN ('completed', 'failed') THEN NOW() ELSE completed_at END \
                 WHERE id = $1::text::uuid AND project_id = $2::text::uuid AND tenant_id = $3::text::uuid \
                 RETURNING {TAKEOFF_COLUMNS}"
            );
            let row = tx
                .query_opt(
                    sql.as_str(),
                    &[&takeoff, &project, &tenant, &status, &reason],
                )
                .await
                .map_err(|_| unavailable());
            row.and_then(|r| r.map(|r| takeoff_from_row(&r, tenant)).transpose())
        })
    }

    async fn fail_stale_takeoffs(
        &self,
        tenant: &str,
        project: &str,
        started_before: i64,
        reason: &str,
    ) -> Result<u64, RepoError> {
        if !is_uuid(tenant) || !is_uuid(project) {
            return Ok(0);
        }
        in_tenant!(self, tenant, |tx| {
            tx.execute(
                "UPDATE takeoffs SET status = 'failed', failure_reason = $4, completed_at = NOW() \
                 WHERE project_id = $1::text::uuid AND tenant_id = $2::text::uuid \
                 AND status = 'running' AND (EXTRACT(EPOCH FROM created_at)) < $3::bigint",
                &[&project, &tenant, &started_before, &reason],
            )
            .await
            .map_err(|_| unavailable())
        })
    }

    async fn get_takeoff(
        &self,
        tenant: &str,
        project: &str,
        takeoff: &str,
    ) -> Result<Option<TakeoffRecord>, RepoError> {
        if !is_uuid(tenant) || !is_uuid(project) || !is_uuid(takeoff) {
            return Ok(None);
        }
        in_tenant!(self, tenant, |tx| {
            let sql = format!(
                "SELECT {TAKEOFF_COLUMNS} FROM takeoffs \
                 WHERE id = $1::text::uuid AND project_id = $2::text::uuid AND tenant_id = $3::text::uuid"
            );
            let row = tx
                .query_opt(sql.as_str(), &[&takeoff, &project, &tenant])
                .await
                .map_err(|_| unavailable());
            row.and_then(|r| r.map(|r| takeoff_from_row(&r, tenant)).transpose())
        })
    }

    async fn list_takeoffs(
        &self,
        tenant: &str,
        project: &str,
    ) -> Result<Vec<TakeoffRecord>, RepoError> {
        if !is_uuid(tenant) || !is_uuid(project) {
            return Ok(Vec::new());
        }
        in_tenant!(self, tenant, |tx| {
            let sql = format!(
                "SELECT {TAKEOFF_COLUMNS} FROM takeoffs \
                 WHERE project_id = $1::text::uuid AND tenant_id = $2::text::uuid ORDER BY created_at, id"
            );
            let rows = tx
                .query(sql.as_str(), &[&project, &tenant])
                .await
                .map_err(|_| unavailable());
            rows.and_then(|rows| rows.iter().map(|r| takeoff_from_row(r, tenant)).collect())
        })
    }

    async fn insert_quantities(
        &self,
        tenant: &str,
        takeoff: &str,
        rows: &[Measurement],
        actor: &str,
    ) -> Result<Vec<QuantityRecord>, RepoError> {
        if !is_uuid(tenant) {
            return Err(bad_id("tenant"));
        }
        if !is_uuid(takeoff) {
            return Err(RepoError::Rejected(
                "takeoff is not owned by this tenant".into(),
            ));
        }
        in_tenant!(self, tenant, |tx| {
            let owned = tx
                .query_opt(
                    "SELECT 1 FROM takeoffs WHERE id = $1::text::uuid AND tenant_id = $2::text::uuid",
                    &[&takeoff, &tenant],
                )
                .await
                .map_err(|_| unavailable());
            match owned {
                Err(e) => Err(e),
                Ok(None) => Err(RepoError::Rejected(
                    "takeoff is not owned by this tenant".into(),
                )),
                Ok(Some(_)) => {
                    // The whole batch commits with the transaction, or none of it does:
                    // any failure returns early and the transaction is dropped unchanged.
                    let mut stored = Vec::with_capacity(rows.len());
                    let mut failure: Option<RepoError> = None;
                    for row in rows {
                        // The engine's result is stored first (ADR 0013); the quantity points at it.
                        let rule_index = row.rule_index.map(|i| i as i32);
                        let measured = tx
                            .query_one(
                                "INSERT INTO measurements \
                                 (id, tenant_id, takeoff_id, element_id, classification, value, unit, rule_id, rule_index) \
                                 VALUES (gen_random_uuid(), $1::text::uuid, $2::text::uuid, $3, $4, $5, $6, $7, $8) \
                                 RETURNING id::text AS id",
                                &[
                                    &tenant,
                                    &takeoff,
                                    &row.element_id,
                                    &row.classification,
                                    &row.quantity,
                                    &row.unit,
                                    &row.rule_id,
                                    &rule_index,
                                ],
                            )
                            .await;
                        let Ok(measurement) = measured else {
                            failure = Some(unavailable());
                            break;
                        };
                        let measurement_id: String = measurement.get("id");
                        let inserted = tx
                            .query_one(
                                "INSERT INTO quantities \
                                 (id, tenant_id, takeoff_id, element_id, classification, quantity, unit, measurement_id, rule_id) \
                                 VALUES (gen_random_uuid(), $1::text::uuid, $2::text::uuid, $3, $4, $5, $6, $8::text::uuid, $7) \
                                 RETURNING id::text AS id, (EXTRACT(EPOCH FROM computed_at))::bigint AS computed_at",
                                &[
                                    &tenant,
                                    &takeoff,
                                    &row.element_id,
                                    &row.classification,
                                    &row.quantity,
                                    &row.unit,
                                    &row.rule_id,
                                    &measurement_id,
                                ],
                            )
                            .await;
                        let Ok(record) = inserted else {
                            failure = Some(unavailable());
                            break;
                        };
                        let id: String = record.get("id");
                        let event = match AuditEvent::created(&id, row.quantity, actor) {
                            Ok(event) => event,
                            Err(e) => {
                                failure = Some(RepoError::Rejected(format!(
                                    "audit event refused: {e:?}"
                                )));
                                break;
                            }
                        };
                        let kind = event.kind.as_db_str();
                        let audited = tx
                            .execute(
                                "INSERT INTO quantity_audit \
                                 (id, tenant_id, quantity_id, event_type, old_value, new_value, changed_by) \
                                 VALUES (gen_random_uuid(), $1::text::uuid, $2::text::uuid, $3, $4, $5, $6)",
                                &[
                                    &tenant,
                                    &id,
                                    &kind,
                                    &event.old_value,
                                    &event.new_value,
                                    &event.changed_by,
                                ],
                            )
                            .await;
                        if audited.is_err() {
                            failure = Some(unavailable());
                            break;
                        }
                        stored.push(QuantityRecord {
                            id,
                            takeoff_id: takeoff.to_owned(),
                            element_id: row.element_id.clone(),
                            classification: row.classification.clone(),
                            quantity: row.quantity,
                            unit: row.unit.to_owned(),
                            measurement_id,
                            rule_id: row.rule_id.clone(),
                            computed_at: record.get("computed_at"),
                        });
                    }
                    match failure {
                        Some(e) => Err(e),
                        None => Ok(stored),
                    }
                }
            }
        })
    }

    async fn list_quantities(
        &self,
        tenant: &str,
        takeoff: &str,
    ) -> Result<Vec<QuantityRecord>, RepoError> {
        if !is_uuid(tenant) || !is_uuid(takeoff) {
            return Ok(Vec::new());
        }
        in_tenant!(self, tenant, |tx| {
            let rows = tx
                .query(
                    "SELECT id::text AS id, takeoff_id::text AS takeoff_id, element_id, classification, quantity, unit, \
                     measurement_id::text AS measurement_id, rule_id, (EXTRACT(EPOCH FROM computed_at))::bigint AS computed_at \
                     FROM quantities WHERE takeoff_id = $1::text::uuid AND tenant_id = $2::text::uuid \
                     ORDER BY element_id, measurement_id",
                    &[&takeoff, &tenant],
                )
                .await
                .map_err(|_| unavailable());
            rows.map(|rows| rows.iter().map(quantity_from_row).collect())
        })
    }

    async fn list_audit(&self, tenant: &str, takeoff: &str) -> Result<Vec<AuditRecord>, RepoError> {
        if !is_uuid(tenant) || !is_uuid(takeoff) {
            return Ok(Vec::new());
        }
        in_tenant!(self, tenant, |tx| {
            let rows = tx
                .query(
                    "SELECT a.id::text AS id, q.takeoff_id::text AS takeoff_id, \
                     a.quantity_id::text AS quantity_id, a.event_type, a.old_value, a.new_value, \
                     a.changed_by, (EXTRACT(EPOCH FROM a.changed_at))::bigint AS changed_at \
                     FROM quantity_audit a JOIN quantities q ON q.id = a.quantity_id \
                     WHERE q.takeoff_id = $1::text::uuid AND a.tenant_id = $2::text::uuid \
                     ORDER BY a.changed_at, a.id",
                    &[&takeoff, &tenant],
                )
                .await
                .map_err(|_| unavailable());
            rows.map(|rows| rows.iter().map(audit_from_row).collect())
        })
    }

    async fn list_measurements(
        &self,
        tenant: &str,
        takeoff: &str,
    ) -> Result<Vec<MeasurementRecord>, RepoError> {
        if !is_uuid(tenant) || !is_uuid(takeoff) {
            return Ok(Vec::new());
        }
        in_tenant!(self, tenant, |tx| {
            let rows = tx
                .query(
                    "SELECT id::text AS id, takeoff_id::text AS takeoff_id, element_id, classification, value, unit, rule_id, rule_index, \
                     (EXTRACT(EPOCH FROM measured_at))::bigint AS measured_at \
                     FROM measurements WHERE takeoff_id = $1::text::uuid AND tenant_id = $2::text::uuid \
                     ORDER BY element_id, id",
                    &[&takeoff, &tenant],
                )
                .await
                .map_err(|_| unavailable());
            rows.map(|rows| rows.iter().map(measurement_from_row).collect())
        })
    }
}

fn measurement_from_row(row: &Row) -> MeasurementRecord {
    MeasurementRecord {
        id: row.get("id"),
        takeoff_id: row.get("takeoff_id"),
        element_id: row.get("element_id"),
        classification: row.get("classification"),
        value: row.get("value"),
        unit: row.get("unit"),
        rule_id: row.get("rule_id"),
        rule_index: row.get::<_, Option<i32>>("rule_index").map(|i| i as usize),
        measured_at: row.get("measured_at"),
    }
}

fn audit_from_row(row: &Row) -> AuditRecord {
    AuditRecord {
        id: row.get("id"),
        takeoff_id: row.get("takeoff_id"),
        quantity_id: row.get("quantity_id"),
        kind: row.get("event_type"),
        old_value: row.get("old_value"),
        new_value: row.get("new_value"),
        changed_by: row
            .get::<_, Option<String>>("changed_by")
            .unwrap_or_default(),
        changed_at: row.get("changed_at"),
    }
}

const TAKEOFF_COLUMNS: &str =
    "id::text AS id, project_id::text AS project_id, model_id::text AS model_id, \
     rule_set_id::text AS rule_set_id, status, failure_reason, \
     (EXTRACT(EPOCH FROM created_at))::bigint AS created_at, \
     (EXTRACT(EPOCH FROM completed_at))::bigint AS completed_at";

fn takeoff_from_row(row: &Row, tenant: &str) -> Result<TakeoffRecord, RepoError> {
    Ok(TakeoffRecord {
        id: row.get("id"),
        project_id: row.get("project_id"),
        tenant_id: tenant.to_owned(),
        model_id: row.get("model_id"),
        rule_set_id: row.get("rule_set_id"),
        status: row.get("status"),
        failure_reason: row.get("failure_reason"),
        created_at: row.get("created_at"),
        completed_at: row.get("completed_at"),
    })
}

fn quantity_from_row(row: &Row) -> QuantityRecord {
    QuantityRecord {
        id: row.get("id"),
        takeoff_id: row.get("takeoff_id"),
        element_id: row.get("element_id"),
        classification: row.get("classification"),
        quantity: row.get("quantity"),
        unit: row.get("unit"),
        measurement_id: row.get("measurement_id"),
        rule_id: row.get("rule_id"),
        computed_at: row.get("computed_at"),
    }
}
