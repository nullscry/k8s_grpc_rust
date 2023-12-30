FROM rust:slim-buster AS builder

WORKDIR /app

COPY Cargo.toml Cargo.lock build.rs diesel.toml setupdb_server.sh ./
COPY src src
COPY proto proto
COPY migrations migrations

RUN apt-get update && apt-get install -y libprotoc17 libprotobuf-dev protobuf-compiler libpq-dev

RUN cargo install diesel_cli --no-default-features --features postgres

RUN cargo test

RUN cargo build --release

FROM debian:bullseye-slim AS runtime

WORKDIR /app
COPY --from=builder /app/target/release/db_api /usr/local/bin
COPY --from=builder /usr/local/cargo/bin/diesel /usr/local/bin
COPY --from=builder /app/setupdb_server.sh /usr/local/bin
COPY migrations migrations

RUN apt-get update && apt-get install -y libpq-dev

ENV DATABASE_URL=postgres://postgres:dev@postgres/dbapi

RUN chmod +x /usr/local/bin/setupdb_server.sh

EXPOSE 8888

CMD ["/usr/local/bin/setupdb_server.sh"]
