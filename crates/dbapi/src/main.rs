use std::time::Duration;

use anyhow::Context;
use dbapi::DatabaseService;
use tonic::service::RoutesBuilder;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    common::init_tracing();
    let database_url = std::env::var("DATABASE_URL").context("DATABASE_URL must be set")?;
    let pool = dbapi::pool(&database_url)?;

    // Postgres may still be starting (e.g. right after a deploy), so retry
    // for a while before giving up.
    let mut attempt = 1;
    while let Err(e) = dbapi::run_migrations(&pool).await {
        if attempt == 30 {
            return Err(e.context("could not migrate the database"));
        }
        tracing::warn!(attempt, error = %e, "database not ready, retrying");
        tokio::time::sleep(Duration::from_secs(2)).await;
        attempt += 1;
    }

    let listener = tokio::net::TcpListener::bind(common::listen_addr()?).await?;
    let mut routes = RoutesBuilder::default();
    routes.add_service(DatabaseService::server(pool));
    common::serve(listener, routes, common::shutdown_signal()).await
}
