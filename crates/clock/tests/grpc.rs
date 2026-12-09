use clock::ClockService;
use common::pb::clock::{HelloRequest, clock_client::ClockClient};
use tonic::{Code, service::RoutesBuilder, transport::Channel};
use tonic_health::pb::{
    HealthCheckRequest, health_check_response::ServingStatus, health_client::HealthClient,
};

async fn channel() -> Channel {
    let mut routes = RoutesBuilder::default();
    routes.add_service(ClockService::server());
    common::testing::spawn(routes).await
}

fn hello(name: &str) -> HelloRequest {
    HelloRequest { name: name.into() }
}

#[tokio::test]
async fn says_hello_with_the_time() {
    let mut client = ClockClient::new(channel().await);

    let message = client
        .say_hello(hello("Ada"))
        .await
        .unwrap()
        .into_inner()
        .message;
    assert!(
        message.starts_with("Hello Ada from Clock! Time is "),
        "{message}"
    );
    let time = message.rsplit(' ').next().unwrap();
    chrono::DateTime::parse_from_rfc3339(time).expect("an RFC 3339 timestamp");

    let again = client
        .say_hello_again(hello("Ada"))
        .await
        .unwrap()
        .into_inner()
        .message;
    assert!(again.starts_with("Hello AGAIN Ada from Clock!"), "{again}");
}

#[tokio::test]
async fn rejects_an_empty_name() {
    let mut client = ClockClient::new(channel().await);

    let status = client.say_hello(hello("  ")).await.unwrap_err();
    assert_eq!(status.code(), Code::InvalidArgument);
}

#[tokio::test]
async fn reports_serving_to_health_checks() {
    let mut health = HealthClient::new(channel().await);

    let response = health
        .check(HealthCheckRequest {
            service: String::new(),
        })
        .await
        .unwrap()
        .into_inner();
    assert_eq!(response.status(), ServingStatus::Serving);
}
