#!/bin/sh
set -eu
umask 077
tools=$1
renderer=$2
fixture=$3
test "$(ip -o link show | cut -d: -f2 | tr -d ' ')" = lo
test -z "$(ip route show default)"
ip link show up dev lo | grep -q LOOPBACK
export CHECKPOINT_DISABLE=1
export AZEMU_CERT_PATH="$PWD/azemu.pem"
export AZEMU_METADATA_HOST=127.0.0.1:4567
export SSL_CERT_FILE="$AZEMU_CERT_PATH"
"$tools/azemu" serve > azemu.log 2>&1 &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
for attempt in $(seq 1 80); do
    if test -s "$SSL_CERT_FILE" && curl -fsS http://127.0.0.1:4568/health >/dev/null 2>&1; then break; fi
    sleep 0.25
done
curl -fsS http://127.0.0.1:4568/health >/dev/null
capture() {
    phase=$1
    echo "$phase" > phase
    shift
    "$tools/terraform" plan -no-color -input=false -lock-timeout=20s -out="$phase.plan" "$@" > "$phase.log"
    "$tools/terraform" show -json "$phase.plan" > "$phase.json"
    "$renderer" "$phase.json" -o "$phase.svg"
    "$renderer" "$phase.json" --format html -o "$phase.html"
}
apply() {
    echo "$1-apply" > phase
    "$tools/terraform" apply -no-color -input=false "$1.plan" > "$1-apply.log"
}
capture create
apply create
capture refreshed
export TF_VAR_subnet_prefix=10.0.2.0/24
capture update
apply update
capture destroy -destroy
apply destroy
test -z "$("$tools/terraform" state list)"
echo verify > phase
node "$fixture/azemu.cjs" "$PWD"
