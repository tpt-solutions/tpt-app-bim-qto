// SPDX-License-Identifier: MIT OR Apache-2.0
//! Repo conformance: the same scenarios run against the in-memory reference and the SQLite
//! edge store. Any difference in behaviour fails here, not in production.

use tpt_app_bim_qto_api::repo::{InMemoryRepo, Repo, RepoError};
use tpt_app_bim_qto_persist::sqlite::SqliteRepo;
use tpt_app_bim_qto_rules::takeoff::Measurement;

fn measurement(element: &str, quantity: f64) -> Measurement {
    Measurement {
        element_id: element.to_owned(),
        classification: "wall".to_owned(),
        quantity,
        unit: "m2",
        rule_id: "rs-1".to_owned(),
        rule_index: None,
    }
}

/// Seeds one project, model and rule set for `t1`. Returns (project, model, rule set).
async fn seed<R: Repo>(repo: &R, tenant: &str) -> (String, String, String) {
    let project = repo
        .create_project(tenant, "Site A")
        .await
        .expect("project");
    let model = repo
        .create_model(tenant, &project.id, "m", "models/p/m.json")
        .await
        .expect("model");
    let rules = repo
        .create_rule_set(
            tenant,
            &project.id,
            "Draft",
            "NRM2",
            r#"{"standard":"NRM2","rules":[]}"#,
        )
        .await
        .expect("rule set");
    (project.id, model.id, rules.id)
}

/// Scenarios every adapter must pass. Each step asserts what the gateway relies on.
async fn conformance<R: Repo>(repo: &R) {
    // Projects: create, list, existence, tenant scope.
    let p = repo.create_project("t1", "Site A").await.expect("create");
    assert_eq!(p.name, "Site A");
    assert!(repo.project_exists("t1", &p.id).await.unwrap());
    assert!(!repo.project_exists("t2", &p.id).await.unwrap());
    assert_eq!(repo.list_projects("t1").await.unwrap().len(), 1);
    assert!(repo.list_projects("t2").await.unwrap().is_empty());

    // Models: versions count up per project, and are tenant scoped.
    let m1 = repo
        .create_model("t1", &p.id, "a", "models/p/a.json")
        .await
        .unwrap();
    let m2 = repo
        .create_model("t1", &p.id, "b", "models/p/b.json")
        .await
        .unwrap();
    assert_eq!((m1.version, m2.version), (1, 2));
    let listed = repo.list_models("t1", &p.id).await.unwrap();
    assert_eq!(
        listed.iter().map(|m| m.version).collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert!(repo.get_model("t2", &p.id, &m1.id).await.unwrap().is_none());
    assert!(repo.create_model("t2", &p.id, "x", "k").await.is_err());

    // Rule sets: create, get, update in place, tenant scope.
    let rs = repo
        .create_rule_set("t1", &p.id, "Draft", "NRM2", "{}")
        .await
        .unwrap();
    assert!(repo
        .get_rule_set("t1", &p.id, &rs.id)
        .await
        .unwrap()
        .is_some());
    assert!(repo
        .get_rule_set("t2", &p.id, &rs.id)
        .await
        .unwrap()
        .is_none());
    let updated = repo
        .update_rule_set("t1", &p.id, &rs.id, "Final", "Custom", "{\"x\":1}")
        .await
        .unwrap()
        .expect("updated");
    assert_eq!(
        (updated.name.as_str(), updated.standard.as_str()),
        ("Final", "Custom")
    );
    assert!(repo
        .update_rule_set("t2", &p.id, &rs.id, "Hijack", "Custom", "{}")
        .await
        .unwrap()
        .is_none());
    assert_eq!(repo.list_rule_sets("t1", &p.id).await.unwrap().len(), 1);

    // Takeoffs: refused when the model or rule set is in another project.
    let other = repo.create_project("t1", "Site B").await.unwrap();
    assert!(matches!(
        repo.create_takeoff("t1", &other.id, &m1.id, &rs.id).await,
        Err(RepoError::Rejected(_))
    ));
    let t = repo
        .create_takeoff("t1", &p.id, &m1.id, &rs.id)
        .await
        .unwrap();
    assert_eq!(t.status, "pending");
    assert!(repo
        .get_takeoff("t2", &p.id, &t.id)
        .await
        .unwrap()
        .is_none());

    // Status: running, then a stale sweep marks it failed; then completion sets completed_at.
    repo.set_takeoff_status("t1", &p.id, &t.id, "running", None)
        .await
        .unwrap();
    let swept = repo
        .fail_stale_takeoffs("t1", &p.id, i64::MAX, "interrupted")
        .await
        .unwrap();
    assert_eq!(swept, 1);
    let failed = repo.get_takeoff("t1", &p.id, &t.id).await.unwrap().unwrap();
    assert_eq!(failed.status, "failed");
    assert_eq!(failed.failure_reason.as_deref(), Some("interrupted"));
    assert!(failed.completed_at.is_some());

    // Quantities, measurements and audit for a second takeoff.
    let t2 = repo
        .create_takeoff("t1", &p.id, &m1.id, &rs.id)
        .await
        .unwrap();
    let rows = [measurement("wall-1", 42.0), measurement("wall-2", 7.5)];
    let stored = repo
        .insert_quantities("t1", &t2.id, &rows, "u1")
        .await
        .unwrap();
    assert_eq!(stored.len(), 2);
    assert_eq!(repo.list_quantities("t1", &t2.id).await.unwrap().len(), 2);
    assert_eq!(repo.list_measurements("t1", &t2.id).await.unwrap().len(), 2);
    let audit = repo.list_audit("t1", &t2.id).await.unwrap();
    assert_eq!(audit.len(), 2);
    assert!(audit
        .iter()
        .all(|a| a.kind == "created" && a.changed_by == "u1"));
    assert!(repo
        .insert_quantities("t2", &t2.id, &rows, "u2")
        .await
        .is_err());
    assert!(repo.list_quantities("t2", &t2.id).await.unwrap().is_empty());
}

#[tokio::test]
async fn in_memory_reference_passes_conformance() {
    conformance(&InMemoryRepo::new()).await;
}

#[tokio::test]
async fn sqlite_passes_the_same_conformance() {
    let repo = SqliteRepo::open_in_memory().expect("open");
    conformance(&repo).await;
}

#[tokio::test]
async fn sqlite_seed_helper_builds_a_usable_takeoff() {
    let repo = SqliteRepo::open_in_memory().expect("open");
    let (project, model, rules) = seed(&repo, "t1").await;
    let t = repo
        .create_takeoff("t1", &project, &model, &rules)
        .await
        .expect("takeoff");
    assert_eq!(t.model_id, model);
    assert_eq!(t.rule_set_id, rules);
}

#[tokio::test]
async fn sqlite_insert_is_all_or_nothing() {
    let repo = SqliteRepo::open_in_memory().expect("open");
    let (project, model, rules) = seed(&repo, "t1").await;
    let t = repo
        .create_takeoff("t1", &project, &model, &rules)
        .await
        .unwrap();
    // A NaN quantity is refused by the audit rules, so the whole batch must roll back.
    let rows = [measurement("ok", 1.0), measurement("bad", f64::NAN)];
    assert!(repo
        .insert_quantities("t1", &t.id, &rows, "u1")
        .await
        .is_err());
    assert!(repo.list_quantities("t1", &t.id).await.unwrap().is_empty());
    assert!(repo
        .list_measurements("t1", &t.id)
        .await
        .unwrap()
        .is_empty());
    assert!(repo.list_audit("t1", &t.id).await.unwrap().is_empty());
}

#[tokio::test]
async fn sqlite_data_survives_reopening_the_file() {
    let dir = std::env::temp_dir().join(format!(
        "tpt-sqlite-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("dir");
    let file = dir.join("edge.db");
    let project_id = {
        let repo = SqliteRepo::open(&file).expect("open");
        repo.create_project("t1", "Persisted").await.unwrap().id
    };
    let repo = SqliteRepo::open(&file).expect("reopen");
    let projects = repo.list_projects("t1").await.unwrap();
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0].id, project_id);
    drop(repo);
    let _ = std::fs::remove_dir_all(&dir);
}
