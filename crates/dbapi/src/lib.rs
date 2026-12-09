//! `dbapi.Database`: stores models and their features in Postgres.

use common::pb::dbapi::{
    InsertFeatureRequest, InsertModelRequest, InsertReply, SelectFeatureReply,
    SelectFeatureRequest, SelectModelReply, SelectModelRequest,
    database_server::{Database, DatabaseServer},
    select_feature_reply::FeatureRow,
    select_model_reply::ModelRow,
};
use diesel::prelude::*;
use diesel_async::{
    AsyncPgConnection, RunQueryDsl,
    async_connection_wrapper::AsyncConnectionWrapper,
    pooled_connection::{
        AsyncDieselConnectionManager,
        deadpool::{Object, Pool},
    },
};
use diesel_migrations::{EmbeddedMigrations, MigrationHarness, embed_migrations};
use tonic::{Request, Response, Status};

pub mod models;
pub mod schema;

use models::{Feature, Model, NewFeature, NewModel};

pub type DbPool = Pool<AsyncPgConnection>;

const MIGRATIONS: EmbeddedMigrations = embed_migrations!();
/// Arbitrary key for the advisory lock that keeps replicas from migrating
/// at the same time.
const MIGRATION_LOCK: i64 = 0x6462_6170_6900;

pub fn pool(database_url: &str) -> anyhow::Result<DbPool> {
    let manager = AsyncDieselConnectionManager::<AsyncPgConnection>::new(database_url);
    Ok(Pool::builder(manager).max_size(8).build()?)
}

/// Brings the schema up to date. Safe to run from several replicas at once.
pub async fn run_migrations(pool: &DbPool) -> anyhow::Result<()> {
    let mut conn = pool.get().await?;
    diesel::sql_query(format!("SELECT pg_advisory_lock({MIGRATION_LOCK})"))
        .execute(&mut conn)
        .await?;
    // Diesel's migration runner is synchronous; run it on a blocking thread
    // (this works on any Tokio runtime flavor, unlike `block_in_place`).
    let (conn, result) = tokio::task::spawn_blocking(move || {
        let mut wrapper = AsyncConnectionWrapper::<Object<AsyncPgConnection>>::from(conn);
        let result = wrapper
            .run_pending_migrations(MIGRATIONS)
            .map(|applied| applied.len())
            .map_err(|e| anyhow::anyhow!(e));
        (wrapper.into_inner(), result)
    })
    .await?;
    let mut conn = conn;
    diesel::sql_query(format!("SELECT pg_advisory_unlock({MIGRATION_LOCK})"))
        .execute(&mut conn)
        .await?;
    tracing::info!(applied = result?, "migrations up to date");
    Ok(())
}

pub struct DatabaseService {
    pool: DbPool,
}

impl DatabaseService {
    pub fn server(pool: DbPool) -> DatabaseServer<Self> {
        DatabaseServer::new(Self { pool })
    }

    async fn conn(&self) -> Result<Object<AsyncPgConnection>, Status> {
        self.pool.get().await.map_err(|e| {
            tracing::error!(error = %e, "no database connection");
            Status::unavailable("database unavailable")
        })
    }
}

/// Logs the real error and returns a generic one, so internals don't leak to clients.
fn db_error(e: diesel::result::Error) -> Status {
    tracing::error!(error = %e, "query failed");
    Status::internal("database error")
}

fn required(field: &str, value: String) -> Result<String, Status> {
    let value = value.trim();
    if value.is_empty() {
        Err(Status::invalid_argument(format!(
            "{field} must not be empty"
        )))
    } else {
        Ok(value.to_owned())
    }
}

#[tonic::async_trait]
impl Database for DatabaseService {
    #[tracing::instrument(skip_all)]
    async fn insert_model(
        &self,
        request: Request<InsertModelRequest>,
    ) -> Result<Response<InsertReply>, Status> {
        let request = request.into_inner();
        let new = NewModel {
            name: required("name", request.name)?,
            category: required("category", request.category)?,
        };
        let model: Model = diesel::insert_into(schema::models::table)
            .values(&new)
            .returning(Model::as_returning())
            .get_result(&mut self.conn().await?)
            .await
            .map_err(db_error)?;
        tracing::info!(id = model.id, "inserted model");
        Ok(Response::new(InsertReply {
            status: format!(
                "Model inserted successfully: id: {}, name: {}, category: {}",
                model.id, model.name, model.category
            ),
        }))
    }

    #[tracing::instrument(skip_all)]
    async fn insert_feature(
        &self,
        request: Request<InsertFeatureRequest>,
    ) -> Result<Response<InsertReply>, Status> {
        let request = request.into_inner();
        let new = NewFeature {
            name: required("name", request.name)?,
            category: required("category", request.category)?,
            model: required("model", request.model)?,
        };
        let feature: Feature = diesel::insert_into(schema::features::table)
            .values(&new)
            .returning(Feature::as_returning())
            .get_result(&mut self.conn().await?)
            .await
            .map_err(db_error)?;
        tracing::info!(id = feature.id, "inserted feature");
        Ok(Response::new(InsertReply {
            status: format!(
                "Feature inserted successfully: id: {}, name: {}, category: {}, model: {}",
                feature.id, feature.name, feature.category, feature.model
            ),
        }))
    }

    /// Returns the models matching every filter that is set; an id of 0 or
    /// an empty string means "any".
    #[tracing::instrument(skip_all)]
    async fn select_model(
        &self,
        request: Request<SelectModelRequest>,
    ) -> Result<Response<SelectModelReply>, Status> {
        use schema::models::dsl;
        let request = request.into_inner();

        let mut query = dsl::models.order(dsl::id).into_boxed();
        if request.id != 0 {
            query = query.filter(dsl::id.eq(request.id));
        }
        if !request.name.is_empty() {
            query = query.filter(dsl::name.eq(request.name));
        }
        if !request.category.is_empty() {
            query = query.filter(dsl::category.eq(request.category));
        }
        let rows: Vec<Model> = query
            .select(Model::as_select())
            .load(&mut self.conn().await?)
            .await
            .map_err(db_error)?;

        let models = rows
            .into_iter()
            .map(|m| ModelRow {
                id: m.id,
                name: m.name,
                category: m.category,
            })
            .collect();
        Ok(Response::new(SelectModelReply { models }))
    }

    /// Returns the features matching every filter that is set; an id of 0 or
    /// an empty string means "any".
    #[tracing::instrument(skip_all)]
    async fn select_feature(
        &self,
        request: Request<SelectFeatureRequest>,
    ) -> Result<Response<SelectFeatureReply>, Status> {
        use schema::features::dsl;
        let request = request.into_inner();

        let mut query = dsl::features.order(dsl::id).into_boxed();
        if request.id != 0 {
            query = query.filter(dsl::id.eq(request.id));
        }
        if !request.name.is_empty() {
            query = query.filter(dsl::name.eq(request.name));
        }
        if !request.category.is_empty() {
            query = query.filter(dsl::category.eq(request.category));
        }
        if !request.model.is_empty() {
            query = query.filter(dsl::model.eq(request.model));
        }
        let rows: Vec<Feature> = query
            .select(Feature::as_select())
            .load(&mut self.conn().await?)
            .await
            .map_err(db_error)?;

        let features = rows
            .into_iter()
            .map(|f| FeatureRow {
                id: f.id,
                name: f.name,
                category: f.category,
                model: f.model,
            })
            .collect();
        Ok(Response::new(SelectFeatureReply { features }))
    }
}
