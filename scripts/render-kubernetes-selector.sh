#!/bin/sh
set -eu
binary=${1:-planorama}
input=tests/fixtures/kubernetes
output=examples/kubernetes/selector
temp=$(mktemp -d)
trap 'rm -rf "$temp"' EXIT
"$binary" diff "$input/selector-before.json" "$input/selector-after.json" --svg-dir "$temp/pair" > /dev/null
mkdir -p "$output"
cp "$temp/pair/before.svg" "$temp/pair/after.svg" "$output/"
