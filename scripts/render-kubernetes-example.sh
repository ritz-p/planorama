#!/bin/sh
set -eu
binary=${1:-planorama}
name=${2:-ingress}
input=tests/fixtures/kubernetes/$name.json
output=examples/kubernetes
mkdir -p "$output"
"$binary" "$input" --format svg -o "$output/$name.svg"
"$binary" "$input" --format html -o "$output/$name.html"
sed -i -E '/^<script id="viewer-generation" type="application\/json">/s/"revision":"[0-9a-f]+(-dirty)?"/"revision":null/' "$output/$name.html"
