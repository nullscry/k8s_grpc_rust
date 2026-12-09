//! `clock.Clock`: greets the caller and tells them the time.

use chrono::{SecondsFormat, Utc};
use common::pb::clock::{
    HelloReply, HelloRequest,
    clock_server::{Clock, ClockServer},
};
use tonic::{Request, Response, Status};

#[derive(Debug, Default)]
pub struct ClockService;

impl ClockService {
    pub fn server() -> ClockServer<Self> {
        ClockServer::new(Self)
    }
}

fn greeting(prefix: &str, name: &str) -> Result<HelloReply, Status> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Status::invalid_argument("name must not be empty"));
    }
    let now = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
    Ok(HelloReply {
        message: format!("{prefix} {name} from Clock! Time is {now}"),
    })
}

#[tonic::async_trait]
impl Clock for ClockService {
    #[tracing::instrument(skip_all, fields(name = %request.get_ref().name))]
    async fn say_hello(
        &self,
        request: Request<HelloRequest>,
    ) -> Result<Response<HelloReply>, Status> {
        tracing::info!("say_hello");
        greeting("Hello", &request.into_inner().name).map(Response::new)
    }

    #[tracing::instrument(skip_all, fields(name = %request.get_ref().name))]
    async fn say_hello_again(
        &self,
        request: Request<HelloRequest>,
    ) -> Result<Response<HelloReply>, Status> {
        tracing::info!("say_hello_again");
        greeting("Hello AGAIN", &request.into_inner().name).map(Response::new)
    }
}
