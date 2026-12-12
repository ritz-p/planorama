#!/bin/sh
set -eu
binary=$1
name=$2
case "$name" in
    captured) input=tests/fixtures/azemu/create.json ;;
    network|mixed|workload-identity) input=examples/azurerm/$name.json ;;
    *) exit 1 ;;
esac
output=examples/azurerm/$name
"$binary" "$input" -o "$output.svg"
"$binary" "$input" --format html -o "$output.html"
sed -i -E '/^<script id="viewer-generation" type="application\/json">/s/"revision":"[0-9a-f]+(-dirty)?"/"revision":null/' "$output.html"
