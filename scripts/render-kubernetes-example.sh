#!/bin/sh
set -eu
binary=${1:-planorama}
input=tests/fixtures/kubernetes/ingress.json
output=examples/kubernetes
mkdir -p "$output"
"$binary" "$input" --format svg -o "$output/ingress.svg"
"$binary" "$input" --format html -o "$output/ingress.html"
sed -i -E '/^<script id="viewer-generation" type="application\/json">/s/"revision":"[0-9a-f]+(-dirty)?"/"revision":null/' "$output/ingress.html"
