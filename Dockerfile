# syntax=docker/dockerfile:1
# One image definition for every service: pick it with --build-arg BIN=clock|numbers|dbapi.

FROM docker.io/library/rust:1-slim-trixie AS build
ARG BIN
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    test -n "$BIN" \
    && cargo build --release --locked -p "$BIN" \
    && cp "target/release/$BIN" /service

# Distroless: no shell or package manager, runs as an unprivileged user.
FROM gcr.io/distroless/cc-debian13:nonroot
COPY --from=build /service /service
ENV LISTEN_ADDR=0.0.0.0:8888
EXPOSE 8888
ENTRYPOINT ["/service"]
