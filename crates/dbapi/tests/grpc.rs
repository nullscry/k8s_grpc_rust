//! Tests marked `#[ignore]` need Postgres. Run them with
//! `DATABASE_URL=postgres://... cargo test -- --include-ignored`.

use std::{
    sync::atomic::{AtomicU32, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use common::pb::dbapi::{
    InsertFeatureRequest, InsertModelRequest, SelectFeatureRequest, SelectModelRequest,
    database_client::DatabaseClient,
};
use dbapi::{DatabaseService, DbPool};
use tonic::{Code, service::RoutesBuilder, transport::Channel};

async fn client(pool: DbPool) -> DatabaseClient<Channel> {
    let mut routes = RoutesBuilder::default();
    routes.add_service(DatabaseService::server(pool));
    DatabaseClient::new(common::testing::spawn(routes).await)
}

async fn migrated_pool() -> DbPool {
    let url = std::env::var("DATABASE_URL").expect("set DATABASE_URL to run database tests");
    let pool = dbapi::pool(&url).unwrap();
    dbapi::run_migrations(&pool).await.unwrap();
    pool
}

/// A value no other test (or earlier run) uses, so tests can share one
/// database and run in parallel.
fn unique(prefix: &str) -> String {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    format!(
        "{prefix}-{nanos}-{}",
        COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

fn model(name: &str, category: &str) -> InsertModelRequest {
    InsertModelRequest {
        name: name.into(),
        category: category.into(),
    }
}

fn feature(name: &str, category: &str, model: &str) -> InsertFeatureRequest {
    InsertFeatureRequest {
        name: name.into(),
        category: category.into(),
        model: model.into(),
    }
}

#[tokio::test]
async fn rejects_empty_fields_before_touching_the_database() {
    // Nothing listens here: validation must fail first.
    let mut client = client(dbapi::pool("postgres://nobody@127.0.0.1:1/none").unwrap()).await;

    let status = client.insert_model(model("", "tools")).await.unwrap_err();
    assert_eq!(status.code(), Code::InvalidArgument);
    assert!(status.message().contains("name"), "{}", status.message());
    let status = client.insert_model(model("clock", " ")).await.unwrap_err();
    assert_eq!(status.code(), Code::InvalidArgument);
    let status = client
        .insert_feature(feature("hello", "greeter", ""))
        .await
        .unwrap_err();
    assert_eq!(status.code(), Code::InvalidArgument);
}

#[tokio::test]
async fn unreachable_database_is_unavailable_not_a_crash() {
    let mut client = client(dbapi::pool("postgres://nobody@127.0.0.1:1/none").unwrap()).await;

    let status = client
        .insert_model(model("clock", "tools"))
        .await
        .unwrap_err();
    assert_eq!(status.code(), Code::Unavailable);
    let status = client
        .select_model(SelectModelRequest::default())
        .await
        .unwrap_err();
    assert_eq!(status.code(), Code::Unavailable);
    // The server is still up after the failures.
    let status = client
        .select_model(SelectModelRequest::default())
        .await
        .unwrap_err();
    assert_eq!(status.code(), Code::Unavailable);
}

#[tokio::test]
#[ignore = "needs Postgres (DATABASE_URL)"]
async fn inserts_and_selects_models() {
    let mut client = client(migrated_pool().await).await;
    let category = unique("cat");

    for name in ["clock", "numbers"] {
        let reply = client
            .insert_model(model(name, &category))
            .await
            .unwrap()
            .into_inner();
        assert!(
            reply.status.contains(&format!("name: {name}")),
            "{}",
            reply.status
        );
    }

    let by_category = client
        .select_model(SelectModelRequest {
            category: category.clone(),
            ..Default::default()
        })
        .await
        .unwrap()
        .into_inner()
        .models;
    let names: Vec<_> = by_category.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["clock", "numbers"]);

    let clock = &by_category[0];
    let by_id = client
        .select_model(SelectModelRequest {
            id: clock.id,
            ..Default::default()
        })
        .await
        .unwrap()
        .into_inner()
        .models;
    assert_eq!(by_id, std::slice::from_ref(clock));

    let none = client
        .select_model(SelectModelRequest {
            name: "clock".into(),
            category: unique("other"),
            ..Default::default()
        })
        .await
        .unwrap()
        .into_inner()
        .models;
    assert!(none.is_empty());
}

#[tokio::test]
#[ignore = "needs Postgres (DATABASE_URL)"]
async fn inserts_and_selects_features() {
    let mut client = client(migrated_pool().await).await;
    let model_name = unique("model");

    for (name, category) in [
        ("add", "calculator"),
        ("mult", "calculator"),
        ("hello", "greeter"),
    ] {
        client
            .insert_feature(feature(name, category, &model_name))
            .await
            .unwrap();
    }

    let select = |name: &str, category: &str| SelectFeatureRequest {
        name: name.into(),
        category: category.into(),
        model: model_name.clone(),
        ..Default::default()
    };
    let all = client
        .select_feature(select("", ""))
        .await
        .unwrap()
        .into_inner()
        .features;
    assert_eq!(all.len(), 3);
    let calculators = client
        .select_feature(select("", "calculator"))
        .await
        .unwrap()
        .into_inner()
        .features;
    let names: Vec<_> = calculators.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["add", "mult"]);
    let one = client
        .select_feature(select("mult", "calculator"))
        .await
        .unwrap()
        .into_inner()
        .features;
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].model, model_name);
}

#[tokio::test]
#[ignore = "needs Postgres (DATABASE_URL)"]
async fn concurrent_migrations_are_safe() {
    let pool = migrated_pool().await;
    let runs = (0..4).map(|_| dbapi::run_migrations(&pool));
    for result in futures_util::future::join_all(runs).await {
        result.unwrap();
    }
}
