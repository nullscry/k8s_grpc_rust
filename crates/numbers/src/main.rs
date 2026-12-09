use numbers::CalculateService;
use tonic::service::RoutesBuilder;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    common::init_tracing();
    let listener = tokio::net::TcpListener::bind(common::listen_addr()?).await?;
    let mut routes = RoutesBuilder::default();
    routes.add_service(CalculateService::server());
    common::serve(listener, routes, common::shutdown_signal()).await
}
