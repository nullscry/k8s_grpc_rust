#!/usr/bin/env bash
# Builds the three service images and loads them into minikube.
# Uses podman if it is installed, otherwise docker (override with ENGINE=...).
set -euo pipefail
cd "$(dirname "$0")/.."

engine=${ENGINE:-$(command -v podman >/dev/null && echo podman || echo docker)}
tag=${TAG:-dev}

for bin in clock numbers dbapi; do
    image="localhost/k8s-grpc/$bin:$tag"
    echo "==> $image"
    "$engine" build --build-arg "BIN=$bin" -t "$image" .
    if command -v minikube >/dev/null && minikube status >/dev/null 2>&1; then
        "$engine" save "$image" | minikube image load -
    fi
done
