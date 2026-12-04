// SPDX-License-Identifier: MIT OR Apache-2.0
//! Postgres adapter against a real database. Skipped unless `TPT_TEST_DATABASE_URL` is set.
//!
//! Each test builds the schema in its own namespace (`t_projects`, `t_rule_sets`,
//! `t_takeoffs`), so the tests can run in parallel against one database. The namespace is
//! dropped and re-created on every run. Point the tests only at a disposable database.
//! The role must not be a superuser, because superusers bypass RLS, and the test checks for
//! that.

use tpt_app_bim_qto_api::repo::{Repo, RepoError};
use tpt_app_bim_qto_persist::postgres::PgRepo;
use tpt_app_bim_qto_rules::takeoff::{Measurement, UNCLASSIFIED};

const TENANT_A: &str = "11111111-1111-4111-8111-111111111111";
const TENANT_B: &str = "22222222-2222-4222-8222-222222222222";

const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/001_projects.sql"),
    include_str!("../migrations/002_models.sql"),
    include_str!("../migrations/003_rule_sets.sql"),
    include_str!("../migrations/004_takeoffs.sql"),
    include_str!("../migrations/005_quantities.sql"),
    include_str!("../migrations/006_quantity_audit.sql"),
    include_str!("../migrations/007_takeoffs_2d.sql"),
    include_str!("../migrations/008_measurements_2d.sql"),
    include_str!("../migrations/009_quantity_audit_actor.sql"),
    include_str!("../migrations/010_measurements.sql"),
];

const RULES: &str =
    r#"{"standard":"NRM2","rules":[{"target":"concrete","category":"wall","waste":0.12}]}"#;

/// The base URL with `search_path` set to `schema` for every connection in the pool.
fn scoped(base: &str, schema: &str) -> String {
    format!("{base}?options=-csearch_path%3D{schema}")
}

/// Drops and re-creates `schema`, then applies every migration into it.
async fn reset(url: &str, schema: &str) {
    let (client, connection) = tokio_postgres::connect(url, tokio_postgres::NoTls)
        .await
        .expect("connect to TPT_TEST_DATABASE_URL");
    tokio::spawn(connection);

    let superuser: bool = client
        .query_one(
            "SELECT rolsuper FROM pg_roles WHERE rolname = current_user",
            &[],
        )
        .await
        .expect("role lookup")
        .get(0);
    assert!(
        !superuser,
        "test role must not be a superuser (RLS would not apply)"
    );

    client
        .batch_execute(&format!(
            "DROP SCHEMA IF EXISTS {schema} CASCADE; CREATE SCHEMA {schema};"
        ))
        .await
        .expect("reset schema");
    for (i, sql) in MIGRATIONS.iter().enumerate() {
        client
            .batch_execute(sql)
            .await
            .unwrap_or_else(|e| panic!("apply migration {}: {e}", i + 1));
    }
}

/// Returns the URL to use for a test, or `None` when the database is not configured.
fn test_url(schema: &str) -> Option<String> {
    let Ok(base) = std::env::var("TPT_TEST_DATABASE_URL") else {
        eprintln!("skipped: TPT_TEST_DATABASE_URL is not set");
        return None;
    };
    Some(scoped(&base, schema))
}

#[tokio::test]
async fn projects_and_models_round_trip_with_tenant_isolation() {
    let Some(url) = test_url("t_projects") else {
        return;
    };
    reset(&url, "t_projects").await;
    let repo = PgRepo::connect(&url, 4).expect("pool");

    let project = repo
        .create_project(TENANT_A, "Site A")
        .await
        .expect("create project");
    assert_eq!(project.name, "Site A");
    assert!(repo.project_exists(TENANT_A, &project.id).await.unwrap());
    assert!(!repo.project_exists(TENANT_B, &project.id).await.unwrap());

    let m1 = repo
        .create_model(TENANT_A, &project.id, "m.json", "s3://models/p/m.json")
        .await
        .expect("first model");
    let m2 = repo
        .create_model(TENANT_A, &project.id, "m.json", "s3://models/p/m2.json")
        .await
        .expect("second model");
    assert_eq!((m1.version, m2.version), (1, 2));

    let listed = repo.list_models(TENANT_A, &project.id).await.unwrap();
    assert_eq!(
        listed.iter().map(|m| m.version).collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert!(repo
        .list_models(TENANT_B, &project.id)
        .await
        .unwrap()
        .is_empty());

    assert_eq!(
        repo.get_model(TENANT_B, &project.id, &m1.id).await.unwrap(),
        None
    );
    assert_eq!(
        repo.get_model(TENANT_A, &project.id, &m1.id)
            .await
            .unwrap()
            .map(|m| m.id),
        Some(m1.id.clone())
    );

    // Writing into another tenant's project is refused, not silently created.
    assert!(matches!(
        repo.create_model(TENANT_B, &project.id, "x", "s3://b/x")
            .await,
        Err(RepoError::Rejected(_))
    ));
    // Ids that are not UUIDs never reach SQL.
    assert!(matches!(
        repo.create_project("not-a-uuid", "x").await,
        Err(RepoError::Rejected(_))
    ));
    assert!(!repo.project_exists(TENANT_A, "p-1").await.unwrap());
}

#[tokio::test]
async fn rule_sets_are_tenant_scoped_and_update_in_place() {
    let Some(url) = test_url("t_rule_sets") else {
        return;
    };
    reset(&url, "t_rule_sets").await;
    let repo = PgRepo::connect(&url, 4).expect("pool");
    let project = repo
        .create_project(TENANT_A, "Site A")
        .await
        .expect("create project");

    let rs = repo
        .create_rule_set(TENANT_A, &project.id, "Draft", "NRM2", RULES)
        .await
        .expect("create rule set");
    assert_eq!(rs.name, "Draft");
    assert!(
        rs.rules_json.contains("\"waste\""),
        "stored: {}",
        rs.rules_json
    );

    assert!(repo
        .list_rule_sets(TENANT_B, &project.id)
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        repo.get_rule_set(TENANT_B, &project.id, &rs.id)
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        repo.update_rule_set(TENANT_B, &project.id, &rs.id, "x", "NRM2", RULES)
            .await
            .unwrap(),
        None
    );
    assert!(matches!(
        repo.create_rule_set(TENANT_B, &project.id, "x", "NRM2", RULES)
            .await,
        Err(RepoError::Rejected(_))
    ));

    let updated = repo
        .update_rule_set(
            TENANT_A,
            &project.id,
            &rs.id,
            "Final",
            "Custom",
            "{\"standard\":\"Custom\",\"rules\":[]}",
        )
        .await
        .unwrap()
        .expect("owner can update");
    assert_eq!(
        (updated.name.as_str(), updated.standard.as_str()),
        ("Final", "Custom")
    );
    assert!(updated.updated_at >= rs.updated_at);
    assert_eq!(
        repo.list_rule_sets(TENANT_A, &project.id)
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn takeoffs_and_quantities_are_tenant_scoped() {
    let Some(url) = test_url("t_takeoffs") else {
        return;
    };
    reset(&url, "t_takeoffs").await;
    let repo = PgRepo::connect(&url, 4).expect("pool");
    let project = repo
        .create_project(TENANT_A, "Site A")
        .await
        .expect("create project");
    let model = repo
        .create_model(TENANT_A, &project.id, "m.json", "s3://models/p/m.json")
        .await
        .expect("create model");
    let rs = repo
        .create_rule_set(TENANT_A, &project.id, "Draft", "NRM2", RULES)
        .await
        .expect("create rule set");

    let takeoff = repo
        .create_takeoff(TENANT_A, &project.id, &model.id, &rs.id)
        .await
        .expect("create takeoff");
    assert_eq!(takeoff.status, "pending");
    assert!(takeoff.completed_at.is_none());

    // Another tenant cannot start a takeoff in this project.
    assert!(repo
        .create_takeoff(TENANT_B, &project.id, &model.id, &rs.id)
        .await
        .is_err());

    let running = repo
        .set_takeoff_status(TENANT_A, &project.id, &takeoff.id, "running", None)
        .await
        .expect("set running")
        .expect("owner sees takeoff");
    assert_eq!(running.status, "running");
    // The recovery sweep is tenant-scoped and only touches jobs started before its cut-off.
    assert_eq!(
        repo.fail_stale_takeoffs(TENANT_B, &project.id, i64::MAX, "interrupted")
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        repo.fail_stale_takeoffs(TENANT_A, &project.id, 0, "interrupted")
            .await
            .unwrap(),
        0
    );
    assert!(repo
        .set_takeoff_status(TENANT_B, &project.id, &takeoff.id, "completed", None)
        .await
        .unwrap()
        .is_none());

    let row = Measurement {
        element_id: "e1".into(),
        classification: UNCLASSIFIED.into(),
        quantity: 2.5,
        unit: "m3",
        rule_id: rs.id.clone(),
        rule_index: None,
    };
    assert!(matches!(
        repo.insert_quantities(TENANT_B, &takeoff.id, std::slice::from_ref(&row), "u2")
            .await,
        Err(RepoError::Rejected(_))
    ));
    let stored = repo
        .insert_quantities(TENANT_A, &takeoff.id, std::slice::from_ref(&row), "u1")
        .await
        .expect("owner inserts quantities");
    assert_eq!(stored.len(), 1);

    let measurements = repo
        .list_measurements(TENANT_A, &takeoff.id)
        .await
        .expect("list measurements");
    assert_eq!(measurements.len(), 1);
    assert_eq!(stored[0].measurement_id, measurements[0].id);
    assert_eq!(measurements[0].rule_id, rs.id);
    assert!((measurements[0].value - 2.5).abs() < f64::EPSILON);
    assert!(repo
        .list_measurements(TENANT_B, &takeoff.id)
        .await
        .unwrap()
        .is_empty());

    let done = repo
        .set_takeoff_status(TENANT_A, &project.id, &takeoff.id, "completed", None)
        .await
        .unwrap()
        .expect("owner completes takeoff");
    assert_eq!(done.status, "completed");
    assert!(done.completed_at.is_some());

    let quantities = repo
        .list_quantities(TENANT_A, &takeoff.id)
        .await
        .expect("list quantities");
    assert_eq!(quantities.len(), 1);
    assert_eq!(quantities[0].element_id, "e1");
    assert_eq!(quantities[0].unit, "m3");
    assert!((quantities[0].quantity - 2.5).abs() < f64::EPSILON);

    let audit = repo
        .list_audit(TENANT_A, &takeoff.id)
        .await
        .expect("list audit");
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0].kind, "created");
    assert_eq!(audit[0].quantity_id, stored[0].id);
    assert_eq!(audit[0].changed_by, "u1");
    assert_eq!(audit[0].new_value, Some(2.5));
    assert!(repo
        .list_audit(TENANT_B, &takeoff.id)
        .await
        .unwrap()
        .is_empty());

    assert!(repo
        .list_quantities(TENANT_B, &takeoff.id)
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        repo.get_takeoff(TENANT_B, &project.id, &takeoff.id)
            .await
            .unwrap(),
        None
    );
    assert!(repo
        .list_takeoffs(TENANT_B, &project.id)
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        repo.list_takeoffs(TENANT_A, &project.id)
            .await
            .unwrap()
            .len(),
        1
    );
}

/// Row-level security alone must hide other tenants' rows. These queries carry no
/// `tenant_id` filter, so the only thing that can stop them is the policy.
#[tokio::test]
async fn rls_hides_other_tenants_rows_without_application_filters() {
    let Some(url) = test_url("t_rls") else {
        return;
    };
    reset(&url, "t_rls").await;
    let repo = PgRepo::connect(&url, 2).expect("pool");
    repo.create_project(TENANT_A, "Site A")
        .await
        .expect("create project");

    let (mut client, connection) = tokio_postgres::connect(&url, tokio_postgres::NoTls)
        .await
        .expect("connect");
    tokio::spawn(connection);

    // No tenant set at all: the policy's NULLIF makes the predicate false.
    let count: i64 = client
        .query_one("SELECT count(*) FROM projects", &[])
        .await
        .expect("count without tenant")
        .get(0);
    assert_eq!(count, 0, "rows visible with no tenant set");

    for (tenant, expected) in [(TENANT_B, 0_i64), (TENANT_A, 1_i64)] {
        let tx = client.transaction().await.expect("begin");
        tx.execute("SELECT set_config('app.tenant_id', $1, true)", &[&tenant])
            .await
            .expect("set tenant");
        let count: i64 = tx
            .query_one("SELECT count(*) FROM projects", &[])
            .await
            .expect("count")
            .get(0);
        assert_eq!(count, expected, "tenant {tenant} sees {count} projects");
        tx.commit().await.expect("commit");
    }

    // A write claiming another tenant's id must fail the WITH CHECK clause.
    let tx = client.transaction().await.expect("begin");
    tx.execute("SELECT set_config('app.tenant_id', $1, true)", &[&TENANT_B])
        .await
        .expect("set tenant");
    let forged = tx
        .execute(
            "INSERT INTO projects (id, name, tenant_id) VALUES (gen_random_uuid(), 'forged', $1::text::uuid)",
            &[&TENANT_A],
        )
        .await;
    assert!(forged.is_err(), "cross-tenant insert was accepted");
}
