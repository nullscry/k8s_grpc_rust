#!/usr/bin/env bash
# Creates the cluster secrets the manifests expect:
#   tls-grpc-local   self-signed certificate for the ingress host
#   postgres         a random database password
# Nothing secret is stored in the repository. Safe to re-run: existing
# secrets are kept, so the database password never changes under Postgres.
set -euo pipefail
host=${HOST:-grpc.local}
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT

if ! kubectl get secret tls-grpc-local >/dev/null 2>&1; then
    openssl req -x509 -sha256 -nodes -days 365 -newkey rsa:2048 \
        -keyout "$dir/tls.key" -out "$dir/tls.crt" \
        -subj "/CN=$host" -addext "subjectAltName=DNS:$host"
    kubectl create secret tls tls-grpc-local --key "$dir/tls.key" --cert "$dir/tls.crt"
fi

if ! kubectl get secret postgres >/dev/null 2>&1; then
    kubectl create secret generic postgres --from-literal="password=$(openssl rand -hex 24)"
fi
