use common::pb::numbers::{NumbersRequest, calculate_client::CalculateClient};
use numbers::CalculateService;
use tonic::{Code, service::RoutesBuilder, transport::Channel};

async fn client() -> CalculateClient<Channel> {
    let mut routes = RoutesBuilder::default();
    routes.add_service(CalculateService::server());
    CalculateClient::new(common::testing::spawn(routes).await)
}

fn pair(lhs: f32, rhs: f32) -> NumbersRequest {
    NumbersRequest { lhs, rhs }
}

#[tokio::test]
async fn adds_and_multiplies() {
    let mut client = client().await;

    let sum = client
        .add_numbers(pair(5.0, 25.0))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(sum.result, 30.0);
    let product = client
        .mult_numbers(pair(5.0, 25.0))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(product.result, 125.0);
    let negative = client
        .mult_numbers(pair(-1.5, 4.0))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(negative.result, -6.0);
}

#[tokio::test]
async fn overflow_is_an_error_not_infinity() {
    let mut client = client().await;

    let status = client.mult_numbers(pair(f32::MAX, 2.0)).await.unwrap_err();
    assert_eq!(status.code(), Code::OutOfRange);
    let status = client
        .add_numbers(pair(f32::MAX, f32::MAX))
        .await
        .unwrap_err();
    assert_eq!(status.code(), Code::OutOfRange);
}
