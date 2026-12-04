// SPDX-License-Identifier: MIT OR Apache-2.0
//! SQLite adapter for the gateway's [`Repo`] (spec §8, todo Phase 3 "Edge").
//!
//! Same tables and columns as the Postgres migrations (001 to 010), for a local field-device
//! store. Differences from Postgres, and why:
//!
//! - No Row-Level Security. SQLite has none. Every query filters on `tenant_id`, which is the
//!   only tenant guard here. A device store holds one site's data, so the risk is lower, but
//!   the filter is still applied to every statement.
//! - Timestamps are Unix seconds (`INTEGER`), matching the gateway's record fields.
//! - Ids are random 128-bit hex in UUID layout. They are unique, not secret.
//! - The connection is synchronous. Each call holds a mutex for one short transaction and
//!   never awaits while holding it.
//!
//! Writes use `BEGIN IMMEDIATE`, so two writers cannot pick the same model version.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension, Row, TransactionBehavior};
use tpt_app_bim_qto_api::repo::{
    AuditRecord, MeasurementRecord, ModelRecord, ProjectRecord, QuantityRecord, Repo, RepoError,
    RuleSetRecord, TakeoffRecord,
};
use tpt_app_bim_qto_audit::AuditEvent;
use tpt_app_bim_qto_rules::takeoff::Measurement;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS projects (
    id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    name TEXT NOT NULL,
    created_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now'))
);
CREATE TABLE IF NOT EXISTS models (
    id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    project_id TEXT NOT NULL REFERENCES projects(id),
    name TEXT NOT NULL,
    neutral_model_key TEXT NOT NULL,
    version INTEGER NOT NULL CHECK (version >= 1),
    created_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now')),
    UNIQUE (project_id, version)
);
CREATE TABLE IF NOT EXISTS rule_sets (
    id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    project_id TEXT NOT NULL REFERENCES projects(id),
    name TEXT NOT NULL,
    standard TEXT NOT NULL,
    rules TEXT NOT NULL,
    updated_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now'))
);
CREATE TABLE IF NOT EXISTS takeoffs (
    id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    project_id TEXT NOT NULL REFERENCES projects(id),
    model_id TEXT NOT NULL REFERENCES models(id),
    rule_set_id TEXT NOT NULL REFERENCES rule_sets(id),
    status TEXT NOT NULL CHECK (status IN ('pending', 'running', 'completed', 'failed')),
    failure_reason TEXT,
    created_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now')),
    completed_at INTEGER
);
CREATE TABLE IF NOT EXISTS measurements (
    id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    takeoff_id TEXT NOT NULL REFERENCES takeoffs(id),
    element_id TEXT NOT NULL,
    classification TEXT NOT NULL,
    value REAL NOT NULL,
    unit TEXT NOT NULL,
    rule_id TEXT NOT NULL,
    rule_index INTEGER,
    measured_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now'))
);
CREATE TABLE IF NOT EXISTS quantities (
    id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    takeoff_id TEXT NOT NULL REFERENCES takeoffs(id),
    element_id TEXT NOT NULL,
    classification TEXT NOT NULL,
    quantity REAL NOT NULL,
    unit TEXT NOT NULL,
    measurement_id TEXT NOT NULL REFERENCES measurements(id),
    rule_id TEXT NOT NULL,
    computed_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now'))
);
CREATE TABLE IF NOT EXISTS quantity_audit (
    id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    quantity_id TEXT NOT NULL REFERENCES quantities(id),
    event_type TEXT NOT NULL CHECK (event_type IN ('created', 'adjusted', 'overridden')),
    old_value REAL,
    new_value REAL,
    changed_by TEXT NOT NULL,
    changed_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now'))
);
";

/// Local SQLite repository. Clones share one connection.
#[derive(Clone)]
pub struct SqliteRepo {
    conn: Arc<Mutex<Connection>>,
}

impl SqliteRepo {
    /// Open or create a database file and apply the schema.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, RepoError> {
        let conn = Connection::open(path).map_err(|_| unavailable())?;
        Self::init(conn)
    }

    /// A database that lives only as long as this value. Used by tests.
    pub fn open_in_memory() -> Result<Self, RepoError> {
        let conn = Connection::open_in_memory().map_err(|_| unavailable())?;
        Self::init(conn)
    }

    fn init(conn: Connection) -> Result<Self, RepoError> {
        conn.pragma_update(None, "foreign_keys", true)
            .map_err(|_| unavailable())?;
        conn.execute_batch(SCHEMA).map_err(|_| unavailable())?;
        add_missing_measurement_columns(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    fn with<T>(
        &self,
        f: impl FnOnce(&mut Connection) -> Result<T, RepoError>,
    ) -> Result<T, RepoError> {
        let mut conn = self.conn.lock().map_err(|_| unavailable())?;
        f(&mut conn)
    }
}

/// Database errors are not returned to callers: their text can contain SQL and values.
fn unavailable() -> RepoError {
    RepoError::Unavailable("database request failed".into())
}

fn db<T>(r: rusqlite::Result<T>) -> Result<T, RepoError> {
    r.map_err(|_| unavailable())
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// A random id in UUID layout (8-4-4-4-12 hex). Built from two independently keyed hashers.
fn gen_id() -> String {
    let a = RandomState::new().build_hasher().finish();
    let b = RandomState::new().build_hasher().finish();
    let hex = format!("{a:016x}{b:016x}");
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

fn project_owned(c: &Connection, tenant: &str, project: &str) -> Result<bool, RepoError> {
    db(c.query_row(
        "SELECT EXISTS (SELECT 1 FROM projects WHERE id = ?1 AND tenant_id = ?2)",
        params![project, tenant],
        |r| r.get::<_, bool>(0),
    ))
}

fn version_u32(v: i64) -> Result<u32, RepoError> {
    u32::try_from(v).map_err(|_| unavailable())
}

const MODEL_COLUMNS: &str = "id, project_id, name, neutral_model_key, version";

fn model_from_row(row: &Row<'_>, tenant: &str) -> rusqlite::Result<ModelRecord> {
    let version: i64 = row.get("version")?;
    Ok(ModelRecord {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        tenant_id: tenant.to_owned(),
        name: row.get("name")?,
        neutral_model_key: row.get("neutral_model_key")?,
        version: u32::try_from(version).unwrap_or(0),
    })
}

const RULE_SET_COLUMNS: &str = "id, project_id, name, standard, rules, updated_at";

fn rule_set_from_row(row: &Row<'_>, tenant: &str) -> rusqlite::Result<RuleSetRecord> {
    Ok(RuleSetRecord {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        tenant_id: tenant.to_owned(),
        name: row.get("name")?,
        standard: row.get("standard")?,
        rules_json: row.get("rules")?,
        updated_at: row.get("updated_at")?,
    })
}

const TAKEOFF_COLUMNS: &str = "id, project_id, model_id, rule_set_id, status, failure_reason, \
     created_at, completed_at";

fn takeoff_from_row(row: &Row<'_>, tenant: &str) -> rusqlite::Result<TakeoffRecord> {
    Ok(TakeoffRecord {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        tenant_id: tenant.to_owned(),
        model_id: row.get("model_id")?,
        rule_set_id: row.get("rule_set_id")?,
        status: row.get("status")?,
        failure_reason: row.get("failure_reason")?,
        created_at: row.get("created_at")?,
        completed_at: row.get("completed_at")?,
    })
}

fn get_takeoff(
    c: &Connection,
    tenant: &str,
    project: &str,
    takeoff: &str,
) -> Result<Option<TakeoffRecord>, RepoError> {
    let sql = format!(
        "SELECT {TAKEOFF_COLUMNS} FROM takeoffs \
         WHERE id = ?1 AND project_id = ?2 AND tenant_id = ?3"
    );
    db(c.query_row(&sql, params![takeoff, project, tenant], |r| {
        takeoff_from_row(r, tenant)
    })
    .optional())
}

fn get_rule_set(
    c: &Connection,
    tenant: &str,
    project: &str,
    rule_set: &str,
) -> Result<Option<RuleSetRecord>, RepoError> {
    let sql = format!(
        "SELECT {RULE_SET_COLUMNS} FROM rule_sets \
         WHERE id = ?1 AND project_id = ?2 AND tenant_id = ?3"
    );
    db(c.query_row(&sql, params![rule_set, project, tenant], |r| {
        rule_set_from_row(r, tenant)
    })
    .optional())
}

impl Repo for SqliteRepo {
    async fn create_project(&self, tenant: &str, name: &str) -> Result<ProjectRecord, RepoError> {
        self.with(|c| {
            let id = gen_id();
            db(c.execute(
                "INSERT INTO projects (id, tenant_id, name) VALUES (?1, ?2, ?3)",
                params![id, tenant, name],
            ))?;
            Ok(ProjectRecord {
                id,
                tenant_id: tenant.to_owned(),
                name: name.to_owned(),
            })
        })
    }

    async fn project_exists(&self, tenant: &str, project: &str) -> Result<bool, RepoError> {
        self.with(|c| project_owned(c, tenant, project))
    }

    async fn list_projects(&self, tenant: &str) -> Result<Vec<ProjectRecord>, RepoError> {
        self.with(|c| {
            let mut stmt = db(c.prepare(
                "SELECT id, name FROM projects WHERE tenant_id = ?1 ORDER BY created_at, rowid",
            ))?;
            let rows = db(stmt.query_map(params![tenant], |r| {
                Ok(ProjectRecord {
                    id: r.get("id")?,
                    tenant_id: tenant.to_owned(),
                    name: r.get("name")?,
                })
            }))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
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
        self.with(|c| {
            let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
            if !project_owned(&tx, tenant, project)? {
                return Err(RepoError::Rejected(
                    "project is not owned by this tenant".into(),
                ));
            }
            let next: i64 = db(tx.query_row(
                "SELECT COALESCE(MAX(version), 0) + 1 FROM models WHERE project_id = ?1",
                params![project],
                |r| r.get(0),
            ))?;
            let id = gen_id();
            db(tx.execute(
                "INSERT INTO models (id, tenant_id, project_id, name, neutral_model_key, version) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, tenant, project, name, neutral_model_key, next],
            ))?;
            db(tx.commit())?;
            Ok(ModelRecord {
                id,
                project_id: project.to_owned(),
                tenant_id: tenant.to_owned(),
                name: name.to_owned(),
                neutral_model_key: neutral_model_key.to_owned(),
                version: version_u32(next)?,
            })
        })
    }

    async fn list_models(
        &self,
        tenant: &str,
        project: &str,
    ) -> Result<Vec<ModelRecord>, RepoError> {
        self.with(|c| {
            let sql = format!(
                "SELECT {MODEL_COLUMNS} FROM models \
                 WHERE project_id = ?1 AND tenant_id = ?2 ORDER BY version"
            );
            let mut stmt = db(c.prepare(&sql))?;
            let rows = db(stmt.query_map(params![project, tenant], |r| model_from_row(r, tenant)))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|_| unavailable())
        })
    }

    async fn get_model(
        &self,
        tenant: &str,
        project: &str,
        model: &str,
    ) -> Result<Option<ModelRecord>, RepoError> {
        self.with(|c| {
            let sql = format!(
                "SELECT {MODEL_COLUMNS} FROM models \
                 WHERE id = ?1 AND project_id = ?2 AND tenant_id = ?3"
            );
            db(c.query_row(&sql, params![model, project, tenant], |r| {
                model_from_row(r, tenant)
            })
            .optional())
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
        self.with(|c| {
            if !project_owned(c, tenant, project)? {
                return Err(RepoError::Rejected(
                    "project is not owned by this tenant".into(),
                ));
            }
            let id = gen_id();
            let now = now_unix();
            db(c.execute(
                "INSERT INTO rule_sets (id, tenant_id, project_id, name, standard, rules, updated_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![id, tenant, project, name, standard, rules_json, now],
            ))?;
            Ok(RuleSetRecord {
                id,
                project_id: project.to_owned(),
                tenant_id: tenant.to_owned(),
                name: name.to_owned(),
                standard: standard.to_owned(),
                rules_json: rules_json.to_owned(),
                updated_at: now,
            })
        })
    }

    async fn list_rule_sets(
        &self,
        tenant: &str,
        project: &str,
    ) -> Result<Vec<RuleSetRecord>, RepoError> {
        self.with(|c| {
            let sql = format!(
                "SELECT {RULE_SET_COLUMNS} FROM rule_sets \
                 WHERE project_id = ?1 AND tenant_id = ?2 ORDER BY rowid"
            );
            let mut stmt = db(c.prepare(&sql))?;
            let rows =
                db(stmt.query_map(params![project, tenant], |r| rule_set_from_row(r, tenant)))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|_| unavailable())
        })
    }

    async fn get_rule_set(
        &self,
        tenant: &str,
        project: &str,
        rule_set: &str,
    ) -> Result<Option<RuleSetRecord>, RepoError> {
        self.with(|c| get_rule_set(c, tenant, project, rule_set))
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
        self.with(|c| {
            let now = now_unix();
            let changed = db(c.execute(
                "UPDATE rule_sets SET name = ?4, standard = ?5, rules = ?6, updated_at = ?7 \
                 WHERE id = ?1 AND project_id = ?2 AND tenant_id = ?3",
                params![rule_set, project, tenant, name, standard, rules_json, now],
            ))?;
            if changed == 0 {
                return Ok(None);
            }
            get_rule_set(c, tenant, project, rule_set)
        })
    }

    async fn create_takeoff(
        &self,
        tenant: &str,
        project: &str,
        model: &str,
        rule_set: &str,
    ) -> Result<TakeoffRecord, RepoError> {
        self.with(|c| {
            let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
            // Foreign keys do not check tenant, so check that the model and rule set are in this
            // project and belong to this tenant.
            let refs: Option<i64> = db(tx
                .query_row(
                    "SELECT 1 FROM models m JOIN rule_sets r ON r.project_id = m.project_id \
                     WHERE m.id = ?1 AND r.id = ?2 AND m.project_id = ?3 \
                       AND m.tenant_id = ?4 AND r.tenant_id = ?4",
                    params![model, rule_set, project, tenant],
                    |r| r.get(0),
                )
                .optional())?;
            if refs.is_none() {
                return Err(RepoError::Rejected(
                    "model or rule set is not in this project".into(),
                ));
            }
            let id = gen_id();
            db(tx.execute(
                "INSERT INTO takeoffs (id, tenant_id, project_id, model_id, rule_set_id, status) \
                 VALUES (?1, ?2, ?3, ?4, ?5, 'pending')",
                params![id, tenant, project, model, rule_set],
            ))?;
            let record = get_takeoff(&tx, tenant, project, &id)?.ok_or_else(unavailable)?;
            db(tx.commit())?;
            Ok(record)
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
        self.with(|c| {
            let now = now_unix();
            let changed = db(c.execute(
                "UPDATE takeoffs SET status = ?4, failure_reason = ?5, \
                 completed_at = CASE WHEN ?4 IN ('completed', 'failed') THEN ?6 ELSE completed_at END \
                 WHERE id = ?1 AND project_id = ?2 AND tenant_id = ?3",
                params![takeoff, project, tenant, status, reason, now],
            ))?;
            if changed == 0 {
                return Ok(None);
            }
            get_takeoff(c, tenant, project, takeoff)
        })
    }

    async fn fail_stale_takeoffs(
        &self,
        tenant: &str,
        project: &str,
        started_before: i64,
        reason: &str,
    ) -> Result<u64, RepoError> {
        self.with(|c| {
            let changed = db(c.execute(
                "UPDATE takeoffs SET status = 'failed', failure_reason = ?4, completed_at = ?5 \
                 WHERE project_id = ?1 AND tenant_id = ?2 \
                   AND status = 'running' AND created_at < ?3",
                params![project, tenant, started_before, reason, now_unix()],
            ))?;
            Ok(changed as u64)
        })
    }

    async fn get_takeoff(
        &self,
        tenant: &str,
        project: &str,
        takeoff: &str,
    ) -> Result<Option<TakeoffRecord>, RepoError> {
        self.with(|c| get_takeoff(c, tenant, project, takeoff))
    }

    async fn list_takeoffs(
        &self,
        tenant: &str,
        project: &str,
    ) -> Result<Vec<TakeoffRecord>, RepoError> {
        self.with(|c| {
            let sql = format!(
                "SELECT {TAKEOFF_COLUMNS} FROM takeoffs \
                 WHERE project_id = ?1 AND tenant_id = ?2 ORDER BY created_at, rowid"
            );
            let mut stmt = db(c.prepare(&sql))?;
            let rows =
                db(stmt.query_map(params![project, tenant], |r| takeoff_from_row(r, tenant)))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|_| unavailable())
        })
    }

    async fn insert_quantities(
        &self,
        tenant: &str,
        takeoff: &str,
        rows: &[Measurement],
        actor: &str,
    ) -> Result<Vec<QuantityRecord>, RepoError> {
        self.with(|c| {
            let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
            let owned: Option<i64> = db(tx
                .query_row(
                    "SELECT 1 FROM takeoffs WHERE id = ?1 AND tenant_id = ?2",
                    params![takeoff, tenant],
                    |r| r.get(0),
                )
                .optional())?;
            if owned.is_none() {
                return Err(RepoError::Rejected(
                    "takeoff is not owned by this tenant".into(),
                ));
            }
            // All or nothing: any error returns before commit, and the transaction rolls back.
            let mut stored = Vec::with_capacity(rows.len());
            for row in rows {
                let measurement_id = gen_id();
                let computed_at = now_unix();
                db(tx.execute(
                    "INSERT INTO measurements \
                     (id, tenant_id, takeoff_id, element_id, classification, value, unit, rule_id, rule_index, measured_at) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    params![
                        measurement_id,
                        tenant,
                        takeoff,
                        row.element_id,
                        row.classification,
                        row.quantity,
                        row.unit,
                        row.rule_id,
                        row.rule_index.map(|i| i as i64),
                        computed_at
                    ],
                ))?;
                let id = gen_id();
                db(tx.execute(
                    "INSERT INTO quantities \
                     (id, tenant_id, takeoff_id, element_id, classification, quantity, unit, \
                      measurement_id, rule_id, computed_at) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    params![
                        id,
                        tenant,
                        takeoff,
                        row.element_id,
                        row.classification,
                        row.quantity,
                        row.unit,
                        measurement_id,
                        row.rule_id,
                        computed_at
                    ],
                ))?;
                let event = AuditEvent::created(&id, row.quantity, actor).map_err(|e| {
                    RepoError::Rejected(format!("audit event refused: {e:?}"))
                })?;
                let kind = event.kind.as_db_str();
                db(tx.execute(
                    "INSERT INTO quantity_audit \
                     (id, tenant_id, quantity_id, event_type, old_value, new_value, changed_by, changed_at) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        gen_id(),
                        tenant,
                        id,
                        kind,
                        event.old_value,
                        event.new_value,
                        event.changed_by,
                        computed_at
                    ],
                ))?;
                stored.push(QuantityRecord {
                    id,
                    takeoff_id: takeoff.to_owned(),
                    element_id: row.element_id.clone(),
                    classification: row.classification.clone(),
                    quantity: row.quantity,
                    unit: row.unit.to_owned(),
                    measurement_id,
                    rule_id: row.rule_id.clone(),
                    computed_at,
                });
            }
            db(tx.commit())?;
            Ok(stored)
        })
    }

    async fn list_quantities(
        &self,
        tenant: &str,
        takeoff: &str,
    ) -> Result<Vec<QuantityRecord>, RepoError> {
        self.with(|c| {
            let mut stmt = db(c.prepare(
                "SELECT id, takeoff_id, element_id, classification, quantity, unit, \
                 measurement_id, rule_id, computed_at FROM quantities \
                 WHERE takeoff_id = ?1 AND tenant_id = ?2 ORDER BY element_id, measurement_id",
            ))?;
            let rows = db(stmt.query_map(params![takeoff, tenant], |r| {
                Ok(QuantityRecord {
                    id: r.get("id")?,
                    takeoff_id: r.get("takeoff_id")?,
                    element_id: r.get("element_id")?,
                    classification: r.get("classification")?,
                    quantity: r.get("quantity")?,
                    unit: r.get("unit")?,
                    measurement_id: r.get("measurement_id")?,
                    rule_id: r.get("rule_id")?,
                    computed_at: r.get("computed_at")?,
                })
            }))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|_| unavailable())
        })
    }

    async fn list_measurements(
        &self,
        tenant: &str,
        takeoff: &str,
    ) -> Result<Vec<MeasurementRecord>, RepoError> {
        self.with(|c| {
            let mut stmt = db(c.prepare(
                "SELECT id, takeoff_id, element_id, classification, value, unit, rule_id, rule_index, measured_at \
                 FROM measurements WHERE takeoff_id = ?1 AND tenant_id = ?2 ORDER BY element_id, id",
            ))?;
            let rows = db(stmt.query_map(params![takeoff, tenant], |r| {
                Ok(MeasurementRecord {
                    id: r.get("id")?,
                    takeoff_id: r.get("takeoff_id")?,
                    element_id: r.get("element_id")?,
                    classification: r.get("classification")?,
                    value: r.get("value")?,
                    unit: r.get("unit")?,
                    rule_id: r.get("rule_id")?,
                    rule_index: r.get::<_, Option<i64>>("rule_index")?.map(|i| i as usize),
                    measured_at: r.get("measured_at")?,
                })
            }))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|_| unavailable())
        })
    }

    async fn list_audit(&self, tenant: &str, takeoff: &str) -> Result<Vec<AuditRecord>, RepoError> {
        self.with(|c| {
            let mut stmt = db(c.prepare(
                "SELECT a.id, q.takeoff_id, a.quantity_id, a.event_type, a.old_value, a.new_value, \
                 a.changed_by, a.changed_at FROM quantity_audit a \
                 JOIN quantities q ON q.id = a.quantity_id \
                 WHERE q.takeoff_id = ?1 AND a.tenant_id = ?2 ORDER BY a.changed_at, a.rowid",
            ))?;
            let rows = db(stmt.query_map(params![takeoff, tenant], |r| {
                Ok(AuditRecord {
                    id: r.get("id")?,
                    takeoff_id: r.get("takeoff_id")?,
                    quantity_id: r.get("quantity_id")?,
                    kind: r.get("event_type")?,
                    old_value: r.get("old_value")?,
                    new_value: r.get("new_value")?,
                    changed_by: r.get("changed_by")?,
                    changed_at: r.get("changed_at")?,
                })
            }))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|_| unavailable())
        })
    }
}

/// Databases created before migration 011 lack `measurements.rule_index`. Add it in place, so a
/// local data directory from an earlier build keeps working (ADR 0019, ADR 0021).
fn add_missing_measurement_columns(conn: &Connection) -> Result<(), RepoError> {
    let mut stmt = db(conn.prepare("PRAGMA table_info(measurements)"))?;
    let names = db(stmt.query_map([], |r| r.get::<_, String>("name")))?
        .collect::<rusqlite::Result<Vec<String>>>()
        .map_err(|_| unavailable())?;
    if !names.iter().any(|n| n == "rule_index") {
        db(conn.execute("ALTER TABLE measurements ADD COLUMN rule_index INTEGER", []))?;
    }
    Ok(())
}

#[cfg(test)]
mod schema_upgrade_tests {
    use super::*;

    /// A database from before migration 011 has no `measurements.rule_index`. Opening it must add
    /// the column, so local data directories from earlier builds keep working (ADR 0019, ADR 0021).
    #[test]
    fn opening_an_older_database_adds_the_rule_index_column() {
        let conn = Connection::open_in_memory().expect("memory db");
        conn.execute_batch(SCHEMA).expect("schema");
        conn.execute_batch("ALTER TABLE measurements DROP COLUMN rule_index;")
            .expect("simulate the older table");
        let repo = SqliteRepo::init(conn).expect("open upgrades the table");
        let conn = repo.conn.lock().expect("lock");
        let mut stmt = conn
            .prepare("PRAGMA table_info(measurements)")
            .expect("pragma");
        let names: Vec<String> = stmt
            .query_map([], |r| r.get::<_, String>("name"))
            .expect("query")
            .collect::<rusqlite::Result<_>>()
            .expect("names");
        assert!(names.iter().any(|n| n == "rule_index"), "{names:?}");
    }
}
