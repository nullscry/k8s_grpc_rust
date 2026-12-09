# gRPC services in Rust on Kubernetes

[![CI](https://github.com/nullscry/k8s_grpc_rust/actions/workflows/ci.yml/badge.svg)](https://github.com/nullscry/k8s_grpc_rust/actions/workflows/ci.yml)

Three small gRPC services written in Rust with [tonic](https://github.com/hyperium/tonic),
deployed to Kubernetes behind an NGINX ingress that terminates TLS and routes
each request by its gRPC service name.

> Originally written as a take-home assignment (December 2023), modernized in 2026.

## Architecture

```
                    grpc.local:443 (TLS)
                            │
                  ┌─────────▼─────────┐
                  │   ingress-nginx   │  routes by path prefix
                  └──┬──────┬──────┬──┘
     /clock.Clock/   │      │      │   /dbapi.Database/
          ┌──────────┘      │      └───────────┐
          ▼                 ▼                  ▼
     ┌─────────┐   ┌────────────────┐   ┌───────────┐     ┌────────────┐
     │  clock  │   │    numbers     │   │   dbapi   ├────►│  Postgres  │
     │ ×2 pods │   │    ×2 pods     │   │  ×2 pods  │     │ StatefulSet│
     └─────────┘   └────────────────┘   └───────────┘     └────────────┘
                 /numbers.Calculate/
```

| Service   | gRPC API             | What it does                                              |
|-----------|----------------------|-----------------------------------------------------------|
| `clock`   | `clock.Clock`        | Greets you with the current UTC time                      |
| `numbers` | `numbers.Calculate`  | Adds or multiplies two numbers (overflow is an error)     |
| `dbapi`   | `dbapi.Database`     | Stores and queries *models* and their *features* in Postgres |

The API definitions are in [`proto/`](proto). Every service also serves the
standard gRPC [health](https://grpc.io/docs/guides/health-checking/) and
[reflection](https://grpc.io/docs/guides/reflection/) APIs; Kubernetes uses
the health API for its readiness and liveness probes.

### Layout

```
crates/
  common/   generated protobuf code, server setup, logging, graceful shutdown
  clock/    clock service
  numbers/  numbers service
  dbapi/    database service (diesel-async, connection pool, embedded migrations)
k8s/        Deployments, StatefulSet, Services, Ingress (kustomization)
scripts/    build images, create cluster secrets
```

Some details worth pointing out:

- **No system dependencies to build.** `protoc` is vendored and the Postgres
  driver is pure Rust, so `cargo build` is all you need.
- **Errors are gRPC statuses, never panics.** Bad input gets
  `INVALID_ARGUMENT`, a missing database `UNAVAILABLE`, and database errors
  `INTERNAL` with the details logged on the server, not sent to the client.
- **dbapi migrates its own schema on startup**, retrying until Postgres is up,
  with an advisory lock so that replicas starting together don't collide.
- **No secrets in the repository.** `scripts/create-secrets.sh` generates the
  TLS certificate and a random database password inside the cluster.
- **Small, locked-down images.** One multi-stage [`Dockerfile`](Dockerfile)
  builds any of the services into a distroless image of about 35 MB that runs
  as a non-root user with a read-only filesystem.

## Run locally

Needs a Rust toolchain. The database service also needs a Postgres server;
podman or docker can start one:

```sh
podman run -d --rm --name pg -e POSTGRES_PASSWORD=dev -e POSTGRES_DB=dbapi \
    -p 5432:5432 docker.io/library/postgres:19-trixie

cargo run -p clock                                    # listens on 0.0.0.0:8888
LISTEN_ADDR=127.0.0.1:8889 cargo run -p numbers
DATABASE_URL=postgres://postgres:dev@localhost/dbapi \
    LISTEN_ADDR=127.0.0.1:8890 cargo run -p dbapi
```

Thanks to reflection, [grpcurl](https://github.com/fullstorydev/grpcurl)
(`brew install grpcurl`, or `go install github.com/fullstorydev/grpcurl/cmd/grpcurl@latest`)
can explore a service without the proto files:

```sh
grpcurl -plaintext localhost:8888 list
grpcurl -plaintext localhost:8888 describe clock.Clock
grpcurl -plaintext -d '{"name": "Ada"}' localhost:8888 clock.Clock/SayHello
```

Set `RUST_LOG` (for example `RUST_LOG=debug`) to change the log level.

## Test

```sh
cargo test                                    # everything except the database tests
DATABASE_URL=postgres://postgres:dev@localhost/dbapi \
    cargo test -- --include-ignored           # with the database tests
```

The tests start each server on a free local port and call it through a
generated gRPC client, so they cover the whole request path. CI runs all of
them against a real Postgres, along with `rustfmt`, `clippy`, validation of the
Kubernetes manifests, and a build of every image.

## Deploy to minikube

You need [minikube](https://minikube.sigs.k8s.io/), `kubectl`, `openssl`, and
podman or docker.

```sh
minikube start
minikube addons enable ingress

./scripts/build-images.sh      # builds the images and loads them into minikube
./scripts/create-secrets.sh    # TLS certificate for grpc.local + database password
kubectl apply -k k8s
kubectl rollout status deployment/dbapi
```

Point `grpc.local` at the ingress:

```sh
echo "$(minikube ip) grpc.local" | sudo tee -a /etc/hosts
```

If the minikube IP isn't reachable from your machine (on WSL2 or macOS, for
example), run `minikube tunnel` in another terminal and use `127.0.0.1`
instead.

## Call the services through the ingress

The ingress only forwards the three application APIs, not reflection, so give
grpcurl the proto files. The certificate is self-signed, hence `-insecure`.

```sh
alias call='grpcurl -insecure -import-path proto'
```

**clock**

```sh
call -proto clock.proto -d '{"name": "Ada"}' grpc.local:443 clock.Clock/SayHello
call -proto clock.proto -d '{"name": "Ada"}' grpc.local:443 clock.Clock/SayHelloAgain
```

**numbers**

```sh
call -proto numbers.proto -d '{"lhs": 5, "rhs": 25}' grpc.local:443 numbers.Calculate/AddNumbers
call -proto numbers.proto -d '{"lhs": 5, "rhs": 25}' grpc.local:443 numbers.Calculate/MultNumbers
```

**dbapi**: insert models and features, then query them. Every field of a
select request is an optional filter; leave it out to match anything.

```sh
call -proto dbapi.proto -d '{"name": "clock", "category": "service"}' grpc.local:443 dbapi.Database/InsertModel
call -proto dbapi.proto -d '{"name": "numbers", "category": "service"}' grpc.local:443 dbapi.Database/InsertModel
call -proto dbapi.proto -d '{"category": "service"}' grpc.local:443 dbapi.Database/SelectModel

call -proto dbapi.proto -d '{"name": "say_hello", "category": "greeter", "model": "clock"}' grpc.local:443 dbapi.Database/InsertFeature
call -proto dbapi.proto -d '{"name": "add_numbers", "category": "calculator", "model": "numbers"}' grpc.local:443 dbapi.Database/InsertFeature
call -proto dbapi.proto -d '{"name": "mult_numbers", "category": "calculator", "model": "numbers"}' grpc.local:443 dbapi.Database/InsertFeature
call -proto dbapi.proto -d '{"model": "numbers"}' grpc.local:443 dbapi.Database/SelectFeature
```

## License

[MIT](LICENSE)
