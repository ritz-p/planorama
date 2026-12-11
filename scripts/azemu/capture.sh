#!/bin/sh
set -eu
umask 077
root=$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)
tools="$root/output/azemu-tools"
renderer=$(realpath "${1:-$root/target/release/planorama}")
test -x "$renderer"
test -x "$tools/terraform"
work=$(mktemp -d)
cp "$root/tests/fixtures/azemu/main.tf" "$root/tests/fixtures/azemu/.terraform.lock.hcl" "$work/"
ln -s "$tools/.terraform" "$work/.terraform"
cd "$work"
printf 'Private capture directory: %s\n' "$work"
env -i PATH=/usr/sbin:/usr/bin:/bin HOME="$work" unshare --user --map-root-user --net sh "$root/scripts/azemu/run-isolated.sh" "$tools" "$renderer" "$root/tests/emulator"
node "$root/scripts/azemu/create-snapshot.cjs" create.json create-public.json
cmp "$root/tests/fixtures/azemu/create.json" create-public.json
