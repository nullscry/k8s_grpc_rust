//! Code shared by all three services: the generated gRPC types and the
//! server setup (logging, health checks, reflection, graceful shutdown).

use std::{future::Future, net::SocketAddr};

use tokio::net::TcpListener;
use tokio_stream::wrappers::TcpListenerStream;
use tonic::{service::RoutesBuilder, transport::Server};

pub mod pb {
    pub mod clock {
        tonic::include_proto!("clock");
    }
    pub mod numbers {
        tonic::include_proto!("numbers");
    }
    pub mod dbapi {
        tonic::include_proto!("dbapi");
    }

    pub const FILE_DESCRIPTOR_SET: &[u8] = tonic::include_file_descriptor_set!("descriptor");
}

/// Logs to stderr. Set `RUST_LOG` (e.g. `RUST_LOG=debug`) to change the level.
pub fn init_tracing() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        // Plain text when logs go to a file or a cluster's log collector.
        .with_ansi(std::io::IsTerminal::is_terminal(&std::io::stdout()))
        .init();
}

/// The address to listen on, from `LISTEN_ADDR` (default `0.0.0.0:8888`).
pub fn listen_addr() -> anyhow::Result<SocketAddr> {
    let addr = std::env::var("LISTEN_ADDR").unwrap_or_else(|_| "0.0.0.0:8888".into());
    Ok(addr.parse()?)
}

/// Resolves on Ctrl+C or SIGTERM, which Kubernetes sends before killing a pod.
pub async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    tracing::info!("shutting down");
}

/// Serves `routes` on `listener`, together with the standard gRPC health
/// service (used by the Kubernetes probes) and server reflection (so clients
/// such as grpcurl need no .proto files). Returns once `shutdown` resolves
/// and in-flight requests have finished.
pub async fn serve(
    listener: TcpListener,
    mut routes: RoutesBuilder,
    shutdown: impl Future<Output = ()>,
) -> anyhow::Result<()> {
    let (_health_reporter, health_service) = tonic_health::server::health_reporter();
    let reflection = tonic_reflection::server::Builder::configure()
        .register_encoded_file_descriptor_set(pb::FILE_DESCRIPTOR_SET)
        .build_v1()?;
    routes.add_service(health_service);
    routes.add_service(reflection);

    tracing::info!(addr = %listener.local_addr()?, "listening");
    Server::builder()
        .add_routes(routes.routes())
        .serve_with_incoming_shutdown(TcpListenerStream::new(listener), shutdown)
        .await?;
    Ok(())
}

/// Helpers for integration tests.
pub mod testing {
    use tonic::{service::RoutesBuilder, transport::Channel};

    /// Starts `routes` (plus health and reflection) on a free local port and
    /// returns a channel connected to it. The server stops with the test's
    /// runtime.
    pub async fn spawn(routes: RoutesBuilder) -> Channel {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(super::serve(listener, routes, std::future::pending()));
        Channel::from_shared(url).unwrap().connect().await.unwrap()
    }
}
