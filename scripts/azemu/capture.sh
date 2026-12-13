#!/bin/sh
set -eu
umask 077
root=$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)
tools="$root/output/azemu-tools"
mode=local
if [ "${1:-}" = --offline-container ]; then mode=container; shift; fi
renderer=$(realpath "${1:-$root/target/release/planorama}")
test -x "$renderer"
test -x "$tools/terraform"
work=$(mktemp -d)
if [ "$mode" = container ]; then trap 'rm -rf -- "$work"' EXIT; fi
cp "$root/tests/fixtures/azemu/main.tf" "$root/tests/fixtures/azemu/.terraform.lock.hcl" "$work/"
ln -s "$tools/.terraform" "$work/.terraform"
cd "$work"
if [ "$mode" = container ]; then
    if ! env -i PATH=/usr/sbin:/usr/bin:/bin HOME="$work" sh "$root/scripts/azemu/run-isolated.sh" "$tools" "$renderer" "$root/tests/emulator" > lifecycle.log 2>&1; then
        printf 'Offline lifecycle failed during %s\n' "$(cat phase 2>/dev/null || echo setup)" >&2
        exit 1
    fi
else
    printf 'Private capture directory: %s\n' "$work"
    env -i PATH=/usr/sbin:/usr/bin:/bin HOME="$work" unshare --user --map-root-user --net sh -ec 'ip link set lo up; exec sh "$@"' sh "$root/scripts/azemu/run-isolated.sh" "$tools" "$renderer" "$root/tests/emulator"
fi
node "$root/scripts/azemu/create-snapshot.cjs" create.json create-public.json > projection.log 2>&1 || { echo "Create projection failed" >&2; exit 1; }
cmp "$root/tests/fixtures/azemu/create.json" create-public.json
printf 'Verified create, refresh, update and destroy in SVG and HTML.\n'
