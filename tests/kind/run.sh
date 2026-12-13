#!/bin/sh
set -eu
umask 077
suite=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$suite/../.." && pwd)
case ${1:-} in
    ingress|selector|refresh) configuration=routing ;;
    configmap) configuration=configmap ;;
    *) echo 'Expected scenario: ingress, selector, refresh or configmap' >&2; exit 2 ;;
esac
scenario=$1
binary=$(realpath "${PLANORAMA:-${CARGO_TARGET_DIR:-target}/debug/planorama}")
test -x "$binary"
dir=$(mktemp -d -t planorama-kind-XXXXXXXX)
cluster=$(basename "$dir" | tr '[:upper:]' '[:lower:]')
cd "$dir"
export KUBECONFIG="$dir/kubeconfig"
cleanup() {
    kind delete cluster --name "$cluster" --kubeconfig "$KUBECONFIG" && rm -rf "$dir"
}
trap cleanup EXIT
trap 'exit 1' INT TERM HUP
cp "$suite/provider.tf" "$suite/$configuration.tf" "$root/tests/fixtures/kubernetes/3.5.0/.terraform.lock.hcl" .
kind create cluster --name "$cluster" --kubeconfig "$KUBECONFIG" --image kindest/node:v1.34.0@sha256:7416a61b42b1662ca6ca89f02028ac133a309a2a30ba309614e8ec94d976dc5a --wait 2m
terraform init -input=false -lockfile=readonly
capture() {
    name=$1
    shift
    terraform plan -input=false -out="$name.plan" "$@" > "$name.log" || { cat "$name.log" >&2; return 1; }
    terraform show -json "$name.plan" > "$name.json"
}
render() {
    for format in svg html; do
        "$binary" "$1.json" --format "$format" -o "$1.$format"
    done
}
. "$suite/$scenario.sh"
