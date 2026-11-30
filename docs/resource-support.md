# Resource support

Current defaults come from provider code; service labels and Spatial cards do not
prove dedicated relationships. Unknown types remain visible with unresolved
placement. Foreign providers do not acquire AWS rules from lookalike type names.

Generate only the needed type prefix inside the prepared Docker or WSL environment:

```sh
sh scripts/update-resource-support.sh aws_lambda_
```

The disposable report is output/resource-support.md. Omit the prefix only when a
full runtime catalog is needed, such as an inventory baseline comparison. Do not
commit it. The exporter evaluates classification, display, scope and service names;
source references identify conditional rules, not guaranteed edges. Extend its
literal collector in tests/unit/resource_support.rs when adding a new source form.

Use `sh scripts/update-resource-support.sh cloudflare_` for the pinned Cloudflare
inventory. Its section lists each managed/data mode separately, runtime role,
placement, service label, capability level, conditional attributes and verified
endpoint contracts. Basic, Partial and Dedicated describe the listed contracts;
they do not certify the entire provider API. Unknown types or unproven provider
identities receive no Cloudflare semantics. See [Cloudflare evidence and limits](cloudflare.md).

The [pinned inventory](aws-inventory.md) defines registered managed types; it does
not establish data-source support. [AWS contracts](aws.md) define evidence limits;
[semantic queries](aws-semantic-audit.md) expose type-specific review decisions.

### Kubernetes

The managed-type inventory for HashiCorp Kubernetes 2.38.0 is in
`src/provider/kubernetes/resources.tsv`. Each row specifies the Terraform type,
object kind, scope, diagram role and responsible issue. Namespace membership
uses a known namespace and matching provider configuration within one input
state. To check another schema, run Terraform in an initialized provider
directory and compare the captured keys.

```sh
terraform -chdir=tests/fixtures/kubernetes init -backend=false
terraform -chdir=tests/fixtures/kubernetes providers schema -json > /tmp/kubernetes-schema.json
node scripts/check-kubernetes-schema.cjs /tmp/kubernetes-schema.json
```

Generate the Kubernetes routing sample with
`planorama tests/fixtures/kubernetes/ingress.json --format html -o ingress.html`.
The Ingress card shows the Service backend for `/api`. The Service card shows
the complete selector and connects to the matching Deployment template.

Typed resources and native Ingress, Service and Deployment manifests use the
same routing lookup. Each Ingress backend note identifies a rule or the default
backend and includes the known host, path, Service name and port. Rules that
resolve to the same Service share one directed relationship.
TLS entries reference a uniquely identified managed Secret in the same state,
provider configuration and namespace. Repeated entries share one edge.
