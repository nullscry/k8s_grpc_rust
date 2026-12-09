//! `numbers.Calculate`: adds and multiplies two numbers.

use common::pb::numbers::{
    NumbersReply, NumbersRequest,
    calculate_server::{Calculate, CalculateServer},
};
use tonic::{Request, Response, Status};

#[derive(Debug, Default)]
pub struct CalculateService;

impl CalculateService {
    pub fn server() -> CalculateServer<Self> {
        CalculateServer::new(Self)
    }
}

fn finite(result: f32) -> Result<Response<NumbersReply>, Status> {
    if result.is_finite() {
        Ok(Response::new(NumbersReply { result }))
    } else {
        Err(Status::out_of_range(
            "result does not fit in a 32-bit float",
        ))
    }
}

#[tonic::async_trait]
impl Calculate for CalculateService {
    #[tracing::instrument(skip_all, fields(lhs = request.get_ref().lhs, rhs = request.get_ref().rhs))]
    async fn add_numbers(
        &self,
        request: Request<NumbersRequest>,
    ) -> Result<Response<NumbersReply>, Status> {
        tracing::info!("add_numbers");
        let NumbersRequest { lhs, rhs } = request.into_inner();
        finite(lhs + rhs)
    }

    #[tracing::instrument(skip_all, fields(lhs = request.get_ref().lhs, rhs = request.get_ref().rhs))]
    async fn mult_numbers(
        &self,
        request: Request<NumbersRequest>,
    ) -> Result<Response<NumbersReply>, Status> {
        tracing::info!("mult_numbers");
        let NumbersRequest { lhs, rhs } = request.into_inner();
        finite(lhs * rhs)
    }
}
