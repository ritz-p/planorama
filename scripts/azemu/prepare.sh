#!/bin/sh
set -eu
umask 077
root=$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)
tools="$root/output/azemu-tools"
mkdir -p "$tools"
cd "$tools"
curl -fLsS --retry 3 -o terraform.zip https://releases.hashicorp.com/terraform/1.17.3/terraform_1.17.3_linux_amd64.zip
curl -fLsS --retry 3 -o azemu.tgz https://github.com/ZeroDeth/azemu/releases/download/v0.3.0/azemu_0.3.0_linux_amd64.tar.gz
sha256sum -c <<'SUMS'
c020da3e2b9e6ab1484119034bfe4233aa2b1669fc10e2455edded020ccd0510  terraform.zip
914411dabff45986395948d8f554c03e6f86e4bf06228b530c0631794c6e0769  azemu.tgz
SUMS
unzip -oq terraform.zip terraform
tar xzf azemu.tgz azemu
cp "$root/tests/fixtures/azemu/main.tf" "$root/tests/fixtures/azemu/.terraform.lock.hcl" .
env -i PATH=/usr/bin:/bin HOME="$tools" CHECKPOINT_DISABLE=1 ./terraform init -backend=false -input=false -lockfile=readonly
