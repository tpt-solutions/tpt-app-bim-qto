// SPDX-License-Identifier: MIT OR Apache-2.0
//! Storage interface for the gateway (spec §8).
//!
//! Every method takes the caller's tenant and returns only rows that tenant owns. That
//! mirrors the Postgres row-level security policy (ADR 0006), so a cross-tenant lookup
//! looks the same as a missing row.
//!
//! [`InMemoryRepo`] is for tests and for `TPT_STORE=memory` development runs. It is not
//! stateless. Production uses the Postgres adapter in `tpt-app-bim-qto-persist`.

use std::fmt;
use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use tpt_app_bim_qto_audit::{AuditError, AuditEvent};
use tpt_app_bim_qto_rules::takeoff::Measurement;

/// A project row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectRecord {
    pub id: String,
    pub tenant_id: String,
    pub name: String,
}

/// A model row: one ingested neutral model, numbered per project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelRecord {
    pub id: String,
    pub project_id: String,
    pub tenant_id: String,
    pub name: String,
    pub neutral_model_key: String,
    pub version: u32,
}

/// A rule-set row. `rules_json` is the `{"standard","rules"}` JSON from
/// `tpt_app_bim_qto_rules::to_json`, already validated when it was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleSetRecord {
    pub id: String,
    pub project_id: String,
    pub tenant_id: String,
    pub name: String,
    pub standard: String,
    pub rules_json: String,
    /// Unix seconds of the last write.
    pub updated_at: i64,
}

/// A takeoff job row. `status` is one of `pending`, `running`, `completed`, `failed`
/// (see `takeoff_status`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakeoffRecord {
    pub id: String,
    pub project_id: String,
    pub tenant_id: String,
    pub model_id: String,
    pub rule_set_id: String,
    pub status: String,
    pub failure_reason: Option<String>,
    /// Unix seconds.
    pub created_at: i64,
    /// Unix seconds, set once the job reaches `completed` or `failed`.
    pub completed_at: Option<i64>,
}

/// One stored quantity: a measurement of one element by one takeoff (spec §11).
#[derive(Debug, Clone, PartialEq)]
pub struct QuantityRecord {
    pub id: String,
    pub takeoff_id: String,
    pub element_id: String,
    pub classification: String,
    pub quantity: f64,
    pub unit: String,
    pub measurement_id: String,
    pub rule_id: String,
    /// Unix seconds.
    pub computed_at: i64,
}

/// The engine's raw result for one element (ADR 0013, `measurements`). Quantities reference it.
#[derive(Debug, Clone, PartialEq)]
pub struct MeasurementRecord {
    pub id: String,
    pub takeoff_id: String,
    pub element_id: String,
    pub classification: String,
    /// Net value in the SI base unit for `unit`, as the engine reported it.
    pub value: f64,
    pub unit: String,
    pub rule_id: String,
    /// Position in the rule set's `rules` of the rule the engine applied; `None` for the engine default.
    pub rule_index: Option<usize>,
    /// Unix seconds.
    pub measured_at: i64,
}

/// One audit event for one quantity (spec §8, `quantity_audit`).
#[derive(Debug, Clone, PartialEq)]
pub struct AuditRecord {
    pub id: String,
    pub takeoff_id: String,
    pub quantity_id: String,
    /// `created`, `adjusted` or `overridden`.
    pub kind: String,
    pub old_value: Option<f64>,
    pub new_value: Option<f64>,
    /// The subject of the JWT that made the change.
    pub changed_by: String,
    /// Unix seconds.
    pub changed_at: i64,
}

/// The store could not answer, or refused the request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepoError {
    /// The store could not answer (connection lost, lock poisoned, and so on).
    Unavailable(String),
    /// The store refused the request on purpose: the tenant or project id is not valid for
    /// this store, or the project is not owned by the tenant.
    Rejected(String),
}

impl fmt::Display for RepoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RepoError::Unavailable(why) => write!(f, "store unavailable: {why}"),
            RepoError::Rejected(why) => write!(f, "store rejected request: {why}"),
        }
    }
}

impl std::error::Error for RepoError {}

/// Tenant-scoped storage for projects, models, rule sets, and takeoffs.
pub trait Repo: Send + Sync {
    fn create_project(
        &self,
        tenant: &str,
        name: &str,
    ) -> impl Future<Output = Result<ProjectRecord, RepoError>> + Send;

    fn project_exists(
        &self,
        tenant: &str,
        project: &str,
    ) -> impl Future<Output = Result<bool, RepoError>> + Send;

    /// Projects in the tenant, oldest first.
    fn list_projects(
        &self,
        tenant: &str,
    ) -> impl Future<Output = Result<Vec<ProjectRecord>, RepoError>> + Send;

    /// Adds a model with the next version number for the project.
    fn create_model(
        &self,
        tenant: &str,
        project: &str,
        name: &str,
        neutral_model_key: &str,
    ) -> impl Future<Output = Result<ModelRecord, RepoError>> + Send;

    fn list_models(
        &self,
        tenant: &str,
        project: &str,
    ) -> impl Future<Output = Result<Vec<ModelRecord>, RepoError>> + Send;

    fn get_model(
        &self,
        tenant: &str,
        project: &str,
        model: &str,
    ) -> impl Future<Output = Result<Option<ModelRecord>, RepoError>> + Send;

    fn create_rule_set(
        &self,
        tenant: &str,
        project: &str,
        name: &str,
        standard: &str,
        rules_json: &str,
    ) -> impl Future<Output = Result<RuleSetRecord, RepoError>> + Send;

    fn list_rule_sets(
        &self,
        tenant: &str,
        project: &str,
    ) -> impl Future<Output = Result<Vec<RuleSetRecord>, RepoError>> + Send;

    fn get_rule_set(
        &self,
        tenant: &str,
        project: &str,
        rule_set: &str,
    ) -> impl Future<Output = Result<Option<RuleSetRecord>, RepoError>> + Send;

    /// Replaces the name, standard, and rules, and sets `updated_at`. `None` if the rule set
    /// is not found for this tenant and project.
    fn update_rule_set(
        &self,
        tenant: &str,
        project: &str,
        rule_set: &str,
        name: &str,
        standard: &str,
        rules_json: &str,
    ) -> impl Future<Output = Result<Option<RuleSetRecord>, RepoError>> + Send;

    /// Creates a takeoff in `pending` state for a model and rule set of this project.
    fn create_takeoff(
        &self,
        tenant: &str,
        project: &str,
        model: &str,
        rule_set: &str,
    ) -> impl Future<Output = Result<TakeoffRecord, RepoError>> + Send;

    /// Moves a takeoff to `status`. `reason` is stored for `failed`. `completed_at` is set
    /// for `completed` and `failed`. `None` if the takeoff is not found.
    fn set_takeoff_status(
        &self,
        tenant: &str,
        project: &str,
        takeoff: &str,
        status: &str,
        reason: Option<&str>,
    ) -> impl Future<Output = Result<Option<TakeoffRecord>, RepoError>> + Send;

    fn get_takeoff(
        &self,
        tenant: &str,
        project: &str,
        takeoff: &str,
    ) -> impl Future<Output = Result<Option<TakeoffRecord>, RepoError>> + Send;

    fn list_takeoffs(
        &self,
        tenant: &str,
        project: &str,
    ) -> impl Future<Output = Result<Vec<TakeoffRecord>, RepoError>> + Send;

    /// Stores one quantity row per measurement, each with a `created` audit row, all or nothing.
    /// `actor` is the JWT subject recorded as `changed_by`. Returns the stored rows.
    fn insert_quantities(
        &self,
        tenant: &str,
        takeoff: &str,
        rows: &[Measurement],
        actor: &str,
    ) -> impl Future<Output = Result<Vec<QuantityRecord>, RepoError>> + Send;

    fn list_quantities(
        &self,
        tenant: &str,
        takeoff: &str,
    ) -> impl Future<Output = Result<Vec<QuantityRecord>, RepoError>> + Send;

    /// Marks this project's takeoffs that are `running` and were created before `started_before`
    /// (Unix seconds) as failed with `reason` (ADR 0014). Only the given tenant's rows change.
    /// Returns how many takeoffs were failed.
    fn fail_stale_takeoffs(
        &self,
        tenant: &str,
        project: &str,
        started_before: i64,
        reason: &str,
    ) -> impl Future<Output = Result<u64, RepoError>> + Send;

    /// The stored measurements of a takeoff. Each quantity's `measurement_id` names one of them.
    fn list_measurements(
        &self,
        tenant: &str,
        takeoff: &str,
    ) -> impl Future<Output = Result<Vec<MeasurementRecord>, RepoError>> + Send;

    /// Audit events for every quantity of a takeoff, oldest first.
    fn list_audit(
        &self,
        tenant: &str,
        takeoff: &str,
    ) -> impl Future<Output = Result<Vec<AuditRecord>, RepoError>> + Send;
}

/// Store that answers every call with [`RepoError::Unavailable`]. The server uses it when
/// no database is configured, so protected routes fail closed.
#[derive(Debug, Clone, Copy, Default)]
pub struct UnavailableRepo;

fn unavailable() -> RepoError {
    RepoError::Unavailable(
        "no database is configured (set TPT_STORE=memory for development)".into(),
    )
}

impl Repo for UnavailableRepo {
    async fn create_project(&self, _: &str, _: &str) -> Result<ProjectRecord, RepoError> {
        Err(unavailable())
    }

    async fn project_exists(&self, _: &str, _: &str) -> Result<bool, RepoError> {
        Err(unavailable())
    }

    async fn list_projects(&self, _: &str) -> Result<Vec<ProjectRecord>, RepoError> {
        Err(unavailable())
    }

    async fn create_model(
        &self,
        _: &str,
        _: &str,
        _: &str,
        _: &str,
    ) -> Result<ModelRecord, RepoError> {
        Err(unavailable())
    }

    async fn list_models(&self, _: &str, _: &str) -> Result<Vec<ModelRecord>, RepoError> {
        Err(unavailable())
    }

    async fn get_model(&self, _: &str, _: &str, _: &str) -> Result<Option<ModelRecord>, RepoError> {
        Err(unavailable())
    }

    async fn create_rule_set(
        &self,
        _: &str,
        _: &str,
        _: &str,
        _: &str,
        _: &str,
    ) -> Result<RuleSetRecord, RepoError> {
        Err(unavailable())
    }

    async fn list_rule_sets(&self, _: &str, _: &str) -> Result<Vec<RuleSetRecord>, RepoError> {
        Err(unavailable())
    }

    async fn get_rule_set(
        &self,
        _: &str,
        _: &str,
        _: &str,
    ) -> Result<Option<RuleSetRecord>, RepoError> {
        Err(unavailable())
    }

    async fn update_rule_set(
        &self,
        _: &str,
        _: &str,
        _: &str,
        _: &str,
        _: &str,
        _: &str,
    ) -> Result<Option<RuleSetRecord>, RepoError> {
        Err(unavailable())
    }

    async fn create_takeoff(
        &self,
        _: &str,
        _: &str,
        _: &str,
        _: &str,
    ) -> Result<TakeoffRecord, RepoError> {
        Err(unavailable())
    }

    async fn set_takeoff_status(
        &self,
        _: &str,
        _: &str,
        _: &str,
        _: &str,
        _: Option<&str>,
    ) -> Result<Option<TakeoffRecord>, RepoError> {
        Err(unavailable())
    }

    async fn get_takeoff(
        &self,
        _: &str,
        _: &str,
        _: &str,
    ) -> Result<Option<TakeoffRecord>, RepoError> {
        Err(unavailable())
    }

    async fn fail_stale_takeoffs(
        &self,
        _: &str,
        _: &str,
        _: i64,
        _: &str,
    ) -> Result<u64, RepoError> {
        Err(unavailable())
    }

    async fn list_takeoffs(&self, _: &str, _: &str) -> Result<Vec<TakeoffRecord>, RepoError> {
        Err(unavailable())
    }

    async fn insert_quantities(
        &self,
        _: &str,
        _: &str,
        _: &[Measurement],
        _: &str,
    ) -> Result<Vec<QuantityRecord>, RepoError> {
        Err(unavailable())
    }

    async fn list_quantities(&self, _: &str, _: &str) -> Result<Vec<QuantityRecord>, RepoError> {
        Err(unavailable())
    }

    async fn list_audit(&self, _: &str, _: &str) -> Result<Vec<AuditRecord>, RepoError> {
        Err(unavailable())
    }

    async fn list_measurements(
        &self,
        _: &str,
        _: &str,
    ) -> Result<Vec<MeasurementRecord>, RepoError> {
        Err(unavailable())
    }
}

#[derive(Default)]
struct State {
    projects: Vec<ProjectRecord>,
    models: Vec<ModelRecord>,
    rule_sets: Vec<RuleSetRecord>,
    takeoffs: Vec<TakeoffRecord>,
    quantities: Vec<QuantityRecord>,
    audits: Vec<AuditRecord>,
    measurements: Vec<MeasurementRecord>,
}

fn audit_error(e: AuditError) -> RepoError {
    RepoError::Rejected(format!("audit event refused: {e:?}"))
}

/// Process-local store for tests and development. State is lost on restart.
#[derive(Default)]
pub struct InMemoryRepo {
    state: Mutex<State>,
    next_id: AtomicU64,
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn not_owned() -> RepoError {
    RepoError::Rejected("project is not owned by this tenant".into())
}

impl InMemoryRepo {
    pub fn new() -> Self {
        Self::default()
    }

    fn next_id(&self, prefix: &str) -> String {
        let n = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        format!("{prefix}-{n}")
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, State>, RepoError> {
        self.state
            .lock()
            .map_err(|_| RepoError::Unavailable("in-memory store lock is poisoned".into()))
    }
}

impl Repo for InMemoryRepo {
    async fn create_project(&self, tenant: &str, name: &str) -> Result<ProjectRecord, RepoError> {
        let record = ProjectRecord {
            id: self.next_id("p"),
            tenant_id: tenant.to_owned(),
            name: name.to_owned(),
        };
        self.lock()?.projects.push(record.clone());
        Ok(record)
    }

    async fn project_exists(&self, tenant: &str, project: &str) -> Result<bool, RepoError> {
        Ok(self
            .lock()?
            .projects
            .iter()
            .any(|p| p.tenant_id == tenant && p.id == project))
    }

    async fn list_projects(&self, tenant: &str) -> Result<Vec<ProjectRecord>, RepoError> {
        Ok(self
            .lock()?
            .projects
            .iter()
            .filter(|p| p.tenant_id == tenant)
            .cloned()
            .collect())
    }

    async fn create_model(
        &self,
        tenant: &str,
        project: &str,
        name: &str,
        neutral_model_key: &str,
    ) -> Result<ModelRecord, RepoError> {
        let state = self.lock()?;
        let owned = state
            .projects
            .iter()
            .any(|p| p.tenant_id == tenant && p.id == project);
        if !owned {
            return Err(not_owned());
        }
        let version = state
            .models
            .iter()
            .filter(|m| m.project_id == project)
            .map(|m| m.version)
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or_else(|| RepoError::Unavailable("model version overflow".into()))?;
        drop(state);
        let record = ModelRecord {
            id: self.next_id("m"),
            project_id: project.to_owned(),
            tenant_id: tenant.to_owned(),
            name: name.to_owned(),
            neutral_model_key: neutral_model_key.to_owned(),
            version,
        };
        self.lock()?.models.push(record.clone());
        Ok(record)
    }

    async fn list_models(
        &self,
        tenant: &str,
        project: &str,
    ) -> Result<Vec<ModelRecord>, RepoError> {
        let state = self.lock()?;
        let mut out: Vec<ModelRecord> = state
            .models
            .iter()
            .filter(|m| m.tenant_id == tenant && m.project_id == project)
            .cloned()
            .collect();
        out.sort_by_key(|m| m.version);
        Ok(out)
    }

    async fn get_model(
        &self,
        tenant: &str,
        project: &str,
        model: &str,
    ) -> Result<Option<ModelRecord>, RepoError> {
        Ok(self
            .lock()?
            .models
            .iter()
            .find(|m| m.tenant_id == tenant && m.project_id == project && m.id == model)
            .cloned())
    }

    async fn create_rule_set(
        &self,
        tenant: &str,
        project: &str,
        name: &str,
        standard: &str,
        rules_json: &str,
    ) -> Result<RuleSetRecord, RepoError> {
        let mut state = self.lock()?;
        let owned = state
            .projects
            .iter()
            .any(|p| p.tenant_id == tenant && p.id == project);
        if !owned {
            return Err(not_owned());
        }
        let record = RuleSetRecord {
            id: self.next_id("r"),
            project_id: project.to_owned(),
            tenant_id: tenant.to_owned(),
            name: name.to_owned(),
            standard: standard.to_owned(),
            rules_json: rules_json.to_owned(),
            updated_at: now_unix(),
        };
        state.rule_sets.push(record.clone());
        Ok(record)
    }

    async fn list_rule_sets(
        &self,
        tenant: &str,
        project: &str,
    ) -> Result<Vec<RuleSetRecord>, RepoError> {
        let state = self.lock()?;
        Ok(state
            .rule_sets
            .iter()
            .filter(|r| r.tenant_id == tenant && r.project_id == project)
            .cloned()
            .collect())
    }

    async fn get_rule_set(
        &self,
        tenant: &str,
        project: &str,
        rule_set: &str,
    ) -> Result<Option<RuleSetRecord>, RepoError> {
        Ok(self
            .lock()?
            .rule_sets
            .iter()
            .find(|r| r.tenant_id == tenant && r.project_id == project && r.id == rule_set)
            .cloned())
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
        let mut state = self.lock()?;
        let Some(record) = state
            .rule_sets
            .iter_mut()
            .find(|r| r.tenant_id == tenant && r.project_id == project && r.id == rule_set)
        else {
            return Ok(None);
        };
        record.name = name.to_owned();
        record.standard = standard.to_owned();
        record.rules_json = rules_json.to_owned();
        record.updated_at = now_unix();
        Ok(Some(record.clone()))
    }

    async fn create_takeoff(
        &self,
        tenant: &str,
        project: &str,
        model: &str,
        rule_set: &str,
    ) -> Result<TakeoffRecord, RepoError> {
        let mut state = self.lock()?;
        let owned = state
            .projects
            .iter()
            .any(|p| p.tenant_id == tenant && p.id == project);
        if !owned {
            return Err(not_owned());
        }
        // Same check as the Postgres adapter: both references must be in this project and tenant.
        let model_ok = state
            .models
            .iter()
            .any(|m| m.tenant_id == tenant && m.project_id == project && m.id == model);
        let rules_ok = state
            .rule_sets
            .iter()
            .any(|r| r.tenant_id == tenant && r.project_id == project && r.id == rule_set);
        if !(model_ok && rules_ok) {
            return Err(RepoError::Rejected(
                "model or rule set is not in this project".into(),
            ));
        }
        let record = TakeoffRecord {
            id: self.next_id("t"),
            project_id: project.to_owned(),
            tenant_id: tenant.to_owned(),
            model_id: model.to_owned(),
            rule_set_id: rule_set.to_owned(),
            status: "pending".to_owned(),
            failure_reason: None,
            created_at: now_unix(),
            completed_at: None,
        };
        state.takeoffs.push(record.clone());
        Ok(record)
    }

    async fn set_takeoff_status(
        &self,
        tenant: &str,
        project: &str,
        takeoff: &str,
        status: &str,
        reason: Option<&str>,
    ) -> Result<Option<TakeoffRecord>, RepoError> {
        let mut state = self.lock()?;
        let Some(record) = state
            .takeoffs
            .iter_mut()
            .find(|t| t.tenant_id == tenant && t.project_id == project && t.id == takeoff)
        else {
            return Ok(None);
        };
        record.status = status.to_owned();
        record.failure_reason = reason.map(str::to_owned);
        if status == "completed" || status == "failed" {
            record.completed_at = Some(now_unix());
        }
        Ok(Some(record.clone()))
    }

    async fn fail_stale_takeoffs(
        &self,
        tenant: &str,
        project: &str,
        started_before: i64,
        reason: &str,
    ) -> Result<u64, RepoError> {
        let mut state = self.lock()?;
        let now = now_unix();
        let mut count = 0;
        for t in state.takeoffs.iter_mut().filter(|t| {
            t.tenant_id == tenant
                && t.project_id == project
                && t.status == "running"
                && t.created_at < started_before
        }) {
            t.status = "failed".to_owned();
            t.failure_reason = Some(reason.to_owned());
            t.completed_at = Some(now);
            count += 1;
        }
        Ok(count)
    }

    async fn get_takeoff(
        &self,
        tenant: &str,
        project: &str,
        takeoff: &str,
    ) -> Result<Option<TakeoffRecord>, RepoError> {
        Ok(self
            .lock()?
            .takeoffs
            .iter()
            .find(|t| t.tenant_id == tenant && t.project_id == project && t.id == takeoff)
            .cloned())
    }

    async fn list_takeoffs(
        &self,
        tenant: &str,
        project: &str,
    ) -> Result<Vec<TakeoffRecord>, RepoError> {
        Ok(self
            .lock()?
            .takeoffs
            .iter()
            .filter(|t| t.tenant_id == tenant && t.project_id == project)
            .cloned()
            .collect())
    }

    async fn insert_quantities(
        &self,
        tenant: &str,
        takeoff: &str,
        rows: &[Measurement],
        actor: &str,
    ) -> Result<Vec<QuantityRecord>, RepoError> {
        let mut state = self.lock()?;
        let owned = state
            .takeoffs
            .iter()
            .any(|t| t.tenant_id == tenant && t.id == takeoff);
        if !owned {
            return Err(RepoError::Rejected(
                "takeoff is not owned by this tenant".into(),
            ));
        }
        // Build everything first, so a refused row leaves the state untouched.
        let now = now_unix();
        let mut quantities = Vec::with_capacity(rows.len());
        let mut audits = Vec::with_capacity(rows.len());
        let mut measurements = Vec::with_capacity(rows.len());
        for row in rows {
            let id = self.next_id("q");
            let event = AuditEvent::created(&id, row.quantity, actor).map_err(audit_error)?;
            let measurement_id = self.next_id("m");
            measurements.push(MeasurementRecord {
                id: measurement_id.clone(),
                takeoff_id: takeoff.to_owned(),
                element_id: row.element_id.clone(),
                classification: row.classification.clone(),
                value: row.quantity,
                unit: row.unit.to_owned(),
                rule_id: row.rule_id.clone(),
                rule_index: row.rule_index,
                measured_at: now,
            });
            audits.push(AuditRecord {
                id: self.next_id("a"),
                takeoff_id: takeoff.to_owned(),
                quantity_id: id.clone(),
                kind: event.kind.as_db_str().to_owned(),
                old_value: event.old_value,
                new_value: event.new_value,
                changed_by: event.changed_by,
                changed_at: now,
            });
            quantities.push(QuantityRecord {
                id,
                takeoff_id: takeoff.to_owned(),
                element_id: row.element_id.clone(),
                classification: row.classification.clone(),
                quantity: row.quantity,
                unit: row.unit.to_owned(),
                measurement_id,
                rule_id: row.rule_id.clone(),
                computed_at: now,
            });
        }
        state.quantities.extend(quantities.iter().cloned());
        state.audits.extend(audits);
        state.measurements.extend(measurements);
        Ok(quantities)
    }

    async fn list_measurements(
        &self,
        tenant: &str,
        takeoff: &str,
    ) -> Result<Vec<MeasurementRecord>, RepoError> {
        let state = self.lock()?;
        let owned = state
            .takeoffs
            .iter()
            .any(|t| t.tenant_id == tenant && t.id == takeoff);
        if !owned {
            return Ok(Vec::new());
        }
        Ok(state
            .measurements
            .iter()
            .filter(|m| m.takeoff_id == takeoff)
            .cloned()
            .collect())
    }

    async fn list_quantities(
        &self,
        tenant: &str,
        takeoff: &str,
    ) -> Result<Vec<QuantityRecord>, RepoError> {
        let state = self.lock()?;
        // A quantity belongs to the tenant that owns its takeoff, so check the takeoff first.
        let owned = state
            .takeoffs
            .iter()
            .any(|t| t.tenant_id == tenant && t.id == takeoff);
        if !owned {
            return Ok(Vec::new());
        }
        Ok(state
            .quantities
            .iter()
            .filter(|q| q.takeoff_id == takeoff)
            .cloned()
            .collect())
    }

    async fn list_audit(&self, tenant: &str, takeoff: &str) -> Result<Vec<AuditRecord>, RepoError> {
        let state = self.lock()?;
        let owned = state
            .takeoffs
            .iter()
            .any(|t| t.tenant_id == tenant && t.id == takeoff);
        if !owned {
            return Ok(Vec::new());
        }
        Ok(state
            .audits
            .iter()
            .filter(|a| a.takeoff_id == takeoff)
            .cloned()
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn versions_increase_per_project() {
        let repo = InMemoryRepo::new();
        let p = repo.create_project("t1", "Site A").await.unwrap();
        let q = repo.create_project("t1", "Site B").await.unwrap();
        assert_eq!(
            repo.create_model("t1", &p.id, "m", "s3://b/1")
                .await
                .unwrap()
                .version,
            1
        );
        assert_eq!(
            repo.create_model("t1", &p.id, "m", "s3://b/2")
                .await
                .unwrap()
                .version,
            2
        );
        // A different project starts again at 1.
        assert_eq!(
            repo.create_model("t1", &q.id, "m", "s3://b/3")
                .await
                .unwrap()
                .version,
            1
        );
    }

    #[tokio::test]
    async fn other_tenants_see_nothing() {
        let repo = InMemoryRepo::new();
        let p = repo.create_project("t1", "Site A").await.unwrap();
        let m = repo
            .create_model("t1", &p.id, "m", "s3://b/1")
            .await
            .unwrap();
        assert!(!repo.project_exists("t2", &p.id).await.unwrap());
        assert!(repo.list_models("t2", &p.id).await.unwrap().is_empty());
        assert_eq!(repo.get_model("t2", &p.id, &m.id).await.unwrap(), None);
        assert!(repo
            .create_model("t2", &p.id, "m", "s3://b/x")
            .await
            .is_err());
    }

    #[tokio::test]
    async fn rule_sets_update_in_place_and_stay_tenant_scoped() {
        let repo = InMemoryRepo::new();
        let p = repo.create_project("t1", "Site A").await.unwrap();
        let r = repo
            .create_rule_set("t1", &p.id, "Draft", "NRM2", "{}")
            .await
            .unwrap();
        let updated = repo
            .update_rule_set("t1", &p.id, &r.id, "Final", "Custom", "{\"x\":1}")
            .await
            .unwrap()
            .expect("found");
        assert_eq!(
            (updated.name.as_str(), updated.standard.as_str()),
            ("Final", "Custom")
        );
        assert!(updated.updated_at >= r.updated_at);
        assert_eq!(repo.get_rule_set("t2", &p.id, &r.id).await.unwrap(), None);
        assert_eq!(
            repo.update_rule_set("t2", &p.id, &r.id, "x", "NRM2", "{}")
                .await
                .unwrap(),
            None
        );
        assert!(repo
            .create_rule_set("t2", &p.id, "x", "NRM2", "{}")
            .await
            .is_err());
    }

    /// A model and a rule set in `project`, so a takeoff over them is accepted (as in Postgres).
    async fn seed_refs(repo: &InMemoryRepo, project: &str) -> (String, String) {
        let model = repo
            .create_model("t1", project, "m", "models/p/m.json")
            .await
            .unwrap();
        let rules = repo
            .create_rule_set("t1", project, "r", "NRM2", "{}")
            .await
            .unwrap();
        (model.id, rules.id)
    }

    #[tokio::test]
    async fn takeoff_status_and_quantities_are_tenant_scoped() {
        let repo = InMemoryRepo::new();
        let p = repo.create_project("t1", "Site A").await.unwrap();
        let ref_ids = seed_refs(&repo, &p.id).await;
        let t = repo
            .create_takeoff("t1", &p.id, &ref_ids.0, &ref_ids.1)
            .await
            .unwrap();
        assert_eq!(t.status, "pending");
        let done = repo
            .set_takeoff_status("t1", &p.id, &t.id, "failed", Some("object missing"))
            .await
            .unwrap()
            .expect("found");
        assert_eq!(done.failure_reason.as_deref(), Some("object missing"));
        assert!(done.completed_at.is_some());

        assert_eq!(repo.get_takeoff("t2", &p.id, &t.id).await.unwrap(), None);
        assert!(repo.list_takeoffs("t2", &p.id).await.unwrap().is_empty());
        assert!(repo
            .set_takeoff_status("t2", &p.id, &t.id, "completed", None)
            .await
            .unwrap()
            .is_none());

        let row = Measurement {
            element_id: "e-1".into(),
            classification: "unclassified".into(),
            quantity: 2.5,
            unit: "m3",
            rule_id: "r-1".into(),
            rule_index: None,
        };
        let stored = repo
            .insert_quantities("t1", &t.id, std::slice::from_ref(&row), "u1")
            .await
            .unwrap();
        assert_eq!(stored.len(), 1);
        assert_eq!(repo.list_quantities("t1", &t.id).await.unwrap().len(), 1);
        assert!(repo.list_quantities("t2", &t.id).await.unwrap().is_empty());
        assert!(repo
            .insert_quantities("t2", &t.id, std::slice::from_ref(&row), "u2")
            .await
            .is_err());

        let audit = repo.list_audit("t1", &t.id).await.unwrap();
        assert_eq!(audit.len(), 1);
        assert_eq!(audit[0].kind, "created");
        assert_eq!(audit[0].quantity_id, stored[0].id);
        assert_eq!(audit[0].changed_by, "u1");
        assert_eq!((audit[0].old_value, audit[0].new_value), (None, Some(2.5)));
        assert!(repo.list_audit("t2", &t.id).await.unwrap().is_empty());

        let measurements = repo.list_measurements("t1", &t.id).await.unwrap();
        assert_eq!(measurements.len(), 1);
        assert_eq!(stored[0].measurement_id, measurements[0].id);
        assert_eq!(measurements[0].rule_id, "r-1");
        assert_eq!(measurements[0].value, 2.5);
        assert!(repo
            .list_measurements("t2", &t.id)
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn refused_row_stores_nothing() {
        let repo = InMemoryRepo::new();
        let p = repo.create_project("t1", "Site A").await.unwrap();
        let ref_ids = seed_refs(&repo, &p.id).await;
        let t = repo
            .create_takeoff("t1", &p.id, &ref_ids.0, &ref_ids.1)
            .await
            .unwrap();
        let good = Measurement {
            element_id: "e-1".into(),
            classification: "unclassified".into(),
            quantity: 1.0,
            unit: "m3",
            rule_id: "r-1".into(),
            rule_index: None,
        };
        let bad = Measurement {
            quantity: f64::NAN,
            ..good.clone()
        };
        assert!(matches!(
            repo.insert_quantities("t1", &t.id, &[good.clone(), bad], "u1")
                .await,
            Err(RepoError::Rejected(_))
        ));
        assert!(repo.list_quantities("t1", &t.id).await.unwrap().is_empty());
        assert!(repo.list_audit("t1", &t.id).await.unwrap().is_empty());
        assert!(repo
            .insert_quantities("t1", &t.id, &[good], "")
            .await
            .is_err());
    }

    #[tokio::test]
    async fn stale_running_takeoffs_are_failed_for_one_tenant_only() {
        let repo = InMemoryRepo::new();
        let p = repo.create_project("t1", "Site A").await.unwrap();
        let ref_ids = seed_refs(&repo, &p.id).await;
        let t = repo
            .create_takeoff("t1", &p.id, &ref_ids.0, &ref_ids.1)
            .await
            .unwrap();
        repo.set_takeoff_status("t1", &p.id, &t.id, "running", None)
            .await
            .unwrap();

        // Another tenant's sweep never touches this takeoff.
        assert_eq!(
            repo.fail_stale_takeoffs("t2", &p.id, i64::MAX, "interrupted")
                .await
                .unwrap(),
            0
        );
        // A cut-off before the takeoff started leaves it running.
        assert_eq!(
            repo.fail_stale_takeoffs("t1", &p.id, 0, "interrupted")
                .await
                .unwrap(),
            0
        );
        let still = repo.get_takeoff("t1", &p.id, &t.id).await.unwrap().unwrap();
        assert_eq!(still.status, "running");

        assert_eq!(
            repo.fail_stale_takeoffs("t1", &p.id, i64::MAX, "interrupted")
                .await
                .unwrap(),
            1
        );
        let failed = repo.get_takeoff("t1", &p.id, &t.id).await.unwrap().unwrap();
        assert_eq!(failed.status, "failed");
        assert_eq!(failed.failure_reason.as_deref(), Some("interrupted"));
        assert!(failed.completed_at.is_some());
    }

    #[tokio::test]
    async fn unavailable_repo_fails_every_call() {
        let repo = UnavailableRepo;
        assert!(repo.create_project("t", "x").await.is_err());
        assert!(repo.project_exists("t", "p").await.is_err());
        assert!(repo.list_rule_sets("t", "p").await.is_err());
        assert!(repo.list_takeoffs("t", "p").await.is_err());
    }
}
