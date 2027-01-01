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

### Google Cloud

The [catalog](../src/provider/google/resources.tsv) is keyed by provider source, mode and Terraform type. [Terraform 1.12.2 and the two pinned 6.50.0 providers](../tests/fixtures/google/main.tf) generated the [offline inventory](../tests/fixtures/google/types.json). The two providers share 1,096 managed types and 373 data types. Google Beta adds 119 managed types and 33 data types. This gives 1,215 managed and 406 data types after deduplication within each mode, or 3,090 keys when each provider is counted separately.

| Synthetic input | SVG | Offline HTML |
| --- | --- | --- |
| [One project, VPC and subnet](../examples/google/simple.json) | [Network](../examples/google/simple.svg) | [Explore the project](../examples/google/simple.html) |
| [Shared VPC and service project](../examples/google/shared.json) | [Cross-project diagram](../examples/google/shared.svg) | [Trace references](../examples/google/shared.html) |

No Google account or Terraform credentials are required to reproduce the drawings. Run the following from the repository root.

```sh
cargo build --release --locked --bin planorama
for name in simple shared; do
  for format in svg html; do
    target/release/planorama "examples/google/$name.json" --format "$format" -o "examples/google/$name.$format"
  done
done
node scripts/check-google-schema.cjs check
LAYOUT_QUALITY_BINARY=target/release/planorama node --test tests/ci/google-*.test.cjs
```

Search the shared viewer for `google_compute_instance.worker`. Its owner is the service project. Its NIC refers to the host subnet in us-central1. A subnet in europe-west1 has the same name. Dependency arrows point from a referenced object to its consumer. Neither IAM permissions in effect nor reachable network paths can be inferred from these arrows.

The offline test renders every registered key in both formats and checks anonymization. It uses synthetic plans, including minimal cards, and selected positive and negative relationship contracts. Service and lookup categories are classifications. A matching type alone does not establish a relationship. Explicit Terraform references take priority over literal matching. The latter covers selected top-level fields and unique, qualified IDs in resource changes in the same state. Partial names, unsupported paths and ambiguous targets are left unresolved. Project numbers are not converted to project IDs. See the [schema refresh procedure](../CONTRIBUTING.md#google-provider-inventory) and [tested examples](../tests/ci/google-render.test.cjs).

### AzureRM

The [catalog](../src/provider/azurerm/resources.tsv) assigns each managed type to a service and issue. Scope describes the typical ARM or data-plane context. The drawing class and reference fields describe the implementation. A name field requires a scoped identity or an explicit Terraform reference. Run `sh scripts/update-resource-support.sh azurerm_` to render each managed type in both SVG and HTML against independently maintained container and endpoint expectations. The ownership cases use explicit references from the pinned provider examples with unknown resource IDs and verify the visible parent in both formats. The resulting `output/resource-support/azurerm.tsv` lists schema versions, owning issue, implementation, checked relationships and azemu lifecycle coverage per type. The offline synthetic checks cover all 1,153 managed types. The captured lifecycle covers resource groups, virtual networks and subnets.

Terraform 1.17.3 produced the pinned [5.16.0 schema inventory](../tests/fixtures/azurerm/5.16.0-types.json) (1,115 managed types) and [4.81.0 inventory](../tests/fixtures/azurerm/4.81.0-types.json) (1,141). Version 5.16.0 was the stable release checked on 2026-12-11. The second pin covers the v4 line used by azemu. Each inventory includes 399 data source types in a separate list. The union contains 1,153 managed types.

| Example | Input | SVG | Self-contained HTML |
| --- | --- | --- | --- |
| Resource Group → VNet → Subnet, captured with azemu | [Allowlisted create plan](../tests/fixtures/azemu/create.json) | [SVG](../examples/azurerm/captured.svg) | [HTML](../examples/azurerm/captured.html) |
| VM and NIC in one of two subscriptions, synthetic | [Plan](../examples/azurerm/network.json) | [SVG](../examples/azurerm/network.svg) | [HTML](../examples/azurerm/network.html) |

In the synthetic example both VNets are named `shared` and both subnets are named `apps`. The VM attaches to `azurerm_network_interface.web` and that interface connects only to `azurerm_subnet.workload`. Search for the NIC's Terraform address in the downloaded HTML to select it offline. Rebuild the published examples with `sh scripts/update-examples.sh` from the repository root. To reproduce the capture, see the [azemu lifecycle instructions](../CONTRIBUTING.md#terraform-samples-with-azemu).

Azure management groups, subscriptions and resource groups are containers.
Resource group location describes the group itself, including when members run
elsewhere. Full ARM IDs resolve in one state and lifecycle phase. An explicit
group-name reference requires the same provider configuration; a management
group ID reference can cross provider aliases. Ambiguous ID matches leave
the relationship unresolved.

Run the offline inventory check with `node scripts/check-azurerm-schema.cjs`. To compare with the signed provider binaries, run the following from the repository root with Terraform 1.17.3:

```sh
set -eu
for version in 4.81.0 5.16.0; do
    dir=$(mktemp -d)
    cat > "$dir/main.tf" <<HCL
terraform {
  required_version = "= 1.17.3"
  required_providers {
    azurerm = { source = "hashicorp/azurerm", version = "= $version" }
  }
}
HCL
    terraform -chdir="$dir" init -backend=false
    terraform -chdir="$dir" providers schema -json > "$dir/schema.json"
    node scripts/check-azurerm-schema.cjs "$version" "$dir/schema.json"
done
```

### Kubernetes

The [managed-type inventory](../src/provider/kubernetes/resources.tsv) covers
the union of the verified HashiCorp Kubernetes schemas. Each row specifies
the Terraform type, object kind, scope, diagram role and responsible issue.
Namespace membership uses a known namespace and matching provider
configuration within one input state.

| Provider schema | Managed types | Version-specific coverage |
| --- | ---: | --- |
| [2.38.0](../tests/fixtures/kubernetes/2.38.0-types.json) | 82 | Includes `kubernetes_pod_security_policy` and `kubernetes_pod_security_policy_v1beta1`. |
| [3.5.0](../tests/fixtures/kubernetes/3.5.0-types.json) | 81 | Drops both PodSecurityPolicy types and adds `kubernetes_validating_admission_policy_v1` as a cluster-scoped individual node. |

To verify a snapshot and its inventory coverage, select the pinned provider
directory and version. For 2.38.0 use `tests/fixtures/kubernetes`.

```sh
dir=tests/fixtures/kubernetes/3.5.0
terraform -chdir="$dir" init -backend=false
terraform -chdir="$dir" providers schema -json > /tmp/kubernetes-schema.json
node scripts/check-kubernetes-schema.cjs /tmp/kubernetes-schema.json 3.5.0
```

Open the [Ingress SVG](../examples/kubernetes/ingress.svg) or download the
[offline HTML viewer](../examples/kubernetes/ingress.html). Both use the
[canonical plan](../tests/fixtures/kubernetes/ingress.json). Site integrations
can read this same fixture from their pinned engine checkout. Run
`sh scripts/render-kubernetes-example.sh /path/to/planorama` at the repository
root to regenerate both outputs with the default CLI settings. The full
`sh scripts/update-examples.sh` run includes this pair. The maintained HTML
omits the build revision so checkout changes alone do not change the sample.
The Ingress card shows `api.example.test /api → api-service port http` and links the TLS Secret in `app`. The Service card shows
the complete selector and connects to the matching api Deployment template. The worker and partial label match stay unlinked, as do the empty and partly unknown selectors.

Compare the Service selector [before (blue)](../examples/kubernetes/selector/before.svg)
and [after (green)](../examples/kubernetes/selector/after.svg). Both Deployments
keep their positions as the Service association switches targets. The public
[before](../tests/fixtures/kubernetes/selector-before.json) and
[after](../tests/fixtures/kubernetes/selector-after.json) inputs reproduce the
selector change from the kind scenario with synthetic values. Regenerate the
shared layout with `sh scripts/render-kubernetes-selector.sh target/release/planorama`.

Open the RBAC [SVG](../examples/kubernetes/rbac.svg) or [HTML viewer](../examples/kubernetes/rbac.html). Select the RoleBinding in `app` to follow its roleRef to the cluster-wide ClusterRole and its subject to the ServiceAccount in `system`. Regenerate the [input](../tests/fixtures/kubernetes/rbac.json) with `sh scripts/render-kubernetes-example.sh target/release/planorama rbac`.

In the Pod storage [SVG](../examples/kubernetes/pod-storage.svg) and [HTML viewer](../examples/kubernetes/pod-storage.html), follow the Pod to its envFrom ConfigMap, image pull Secret and mounted claim. The claim points to the cluster-wide StorageClass. Regenerate the [synthetic input](../tests/fixtures/kubernetes/pod-storage.json) with `sh scripts/render-kubernetes-example.sh target/release/planorama pod-storage`.

In the workload [SVG](../examples/kubernetes/workload.svg) and [HTML viewer](../examples/kubernetes/workload.html), the HPA names the api Deployment in its scaleTargetRef. The PDB selects the same Deployment by its Pod template labels. The worker matches neither. Regenerate the [input](../tests/fixtures/kubernetes/workload.json) with `sh scripts/render-kubernetes-example.sh target/release/planorama workload`.

The two-cluster [SVG](../examples/kubernetes/provider-aliases.svg) and [offline HTML](../examples/kubernetes/provider-aliases.html) show two copies of the `apps` Namespace. Both Services are named `api` and use `app=api`. Select `kubernetes_service_v1.east` or `kubernetes_service_v1.west` to follow its edge to the Deployment with the same provider alias. The [plan](../tests/fixtures/kubernetes/provider-aliases.json) binds each address to its cluster.

In the selectorless Service [SVG](../examples/kubernetes/endpoint-slice.svg) and [offline HTML](../examples/kubernetes/endpoint-slice.html), `kubernetes.io/service-name=catalog` on the manually managed EndpointSlice identifies the Service it belongs to. The Service has no selector, so the catalog Deployment has no Service association. Compare the [input](../tests/fixtures/kubernetes/endpoint-slice.json) with the [blue](../examples/kubernetes/selector/before.svg) and [green](../examples/kubernetes/selector/after.svg) selector diagrams.

In the partial management [SVG](../examples/kubernetes/manifest-labels.svg) and [offline HTML](../examples/kubernetes/manifest-labels.html), `kubernetes_manifest.api` defines the `apps/v1` Deployment named `api` in Namespace `apps`. Its card includes `kubernetes_labels.ownership`, which manages the additional `team=platform` label on that Deployment. See the two Terraform addresses in the [input](../tests/fixtures/kubernetes/manifest-labels.json).

The admission webhook [SVG](../examples/kubernetes/admission-webhook.svg) and [offline HTML](../examples/kubernetes/admission-webhook.html) show two lookups. The cluster-scoped ValidatingWebhookConfiguration names the `validator` Service in Namespace `admission`; that Service selects the Deployment labeled `app=validator`. A second Service named `validator` in `other` shows the namespace boundary. Inspect the [plan](../tests/fixtures/kubernetes/admission-webhook.json) for the webhook client configuration and selector.

Compare the same NetworkPolicy with two Pod selectors. In the backend-only [SVG](../examples/kubernetes/network-policy-backend.svg), [offline HTML](../examples/kubernetes/network-policy-backend.html) and [plan](../tests/fixtures/kubernetes/network-policy-backend.json), `app=backend` matches the backend Pod template. With an empty `podSelector: {}`, the [SVG](../examples/kubernetes/network-policy-all.svg), [offline HTML](../examples/kubernetes/network-policy-all.html) and [plan](../tests/fixtures/kubernetes/network-policy-all.json) show both workloads in `apps`. Each line identifies a workload whose Pods the policy applies to. Determining traffic permissions requires evaluating the applicable policies and rules.

Typed resources and native Ingress, Service and Deployment manifests use the
same routing lookup. Each Ingress backend note identifies a rule or the default
backend and includes the known host, path, Service name and port. Rules that
resolve to the same Service share one directed relationship.
TLS entries reference a uniquely identified managed Secret in the same state,
provider configuration and namespace. Repeated entries share one edge.

#### Helm releases and Namespace membership

The CLI and Wasm viewer keep a `helm_release` as a separate Terraform resource.
An explicit reference from `namespace` to a Kubernetes Namespace creates a
dependency from the Namespace to the release. A matching literal creates no
edge. The Helm badge follows the [managed provider rules](#additional-managed-providers).
A chart name never implies network traffic or the set of deployed objects.

To establish membership, both managed objects must be current, in the same
state and explicitly bound to HashiCorp Helm and Kubernetes. The release must
select exactly one Namespace's `metadata[0].name` with matching known values.
The two specific provider configurations must also independently resolve to
the same cluster identity. For example, if a deployment inventory binds
`helm.deploy` and `kubernetes.east` to cluster A, a release referencing
`kubernetes_namespace_v1.east.metadata[0].name` there satisfies both conditions.
A second Namespace named `team` on cluster B, an unmapped provider alias,
an unknown target or a lookalike resource from another provider cannot qualify.

Planorama has no verified cross-provider cluster mapping for Helm. The shared
plan input does not carry the deployment inventory in that example. Matching
alias text or endpoint strings alone cannot establish that mapping. Even in
that example the diagram therefore retains the reference and leaves the release
outside the Namespace. Native Kubernetes objects can still be grouped within
one Kubernetes provider configuration.

#### Kubernetes data sources

The versioned [2.38.0](../tests/fixtures/kubernetes/data-sources/2.38.0.json)
and [3.5.0](../tests/fixtures/kubernetes/data-sources/3.5.0.json) inventories
contain all 26 and 27 data-source types respectively. Version 3.5.0 adds
`kubernetes_endpoint_slice_v1`. In an initialized Terraform directory pinned
to either version, check the keys against its snapshot (shown for 3.5.0).

```sh
terraform -chdir="$provider_dir" providers schema -json > /tmp/kubernetes-schema.json
node scripts/kubernetes-data-source-types.cjs < /tmp/kubernetes-schema.json | diff -u tests/fixtures/kubernetes/data-sources/3.5.0.json -
```

Each Terraform read has its own `data.<type>.<name>` address in SVG and HTML.
The graph retains its data mode and provider source. An explicit expression
reference connects a read to its consumer. This applies both to an individual
Namespace and to list queries such as `kubernetes_all_namespaces`,
`kubernetes_nodes` and `kubernetes_resources`. A list produces one Terraform
read card. Its returned objects do not become managed resource cards.

A directed association from a single read to a managed resource identifies the
Kubernetes object it reads. This applies to typed single-object queries and
`data.kubernetes_resource`, including queries for namespaced custom manifests.
The lookup uses the input state's provider configuration, API group, kind,
namespace and object name. A known cluster-scoped kind uses its cluster scope.
A unique match is required; unknown or sensitive identity fields and custom
kinds with unverified cluster scope leave the read unlinked. The association
uses query fields only. Returned object bodies and Secret payloads do not
appear on the link. The read keeps its Terraform address and expression edges.

For a live routing check, install kind v0.30.0, Docker, kubectl, Terraform
1.9.8 and Node.js. From the repository root run `cargo build --locked` then
`sh tests/kind/run.sh ingress`. The runner creates a dedicated Kubernetes
v1.34.0 cluster, uses the locked 3.5.0 provider, renders the saved plan in
both formats and removes the cluster, kubeconfig, plans and state on exit.
If interrupted before cleanup, use `kind get clusters` and delete the run
with `kind delete cluster --name <planorama-kind-name>`, then remove its
corresponding temporary directory.

The [type evidence table](../tests/fixtures/kubernetes/evidence.tsv) indexes
the pinned schemas above by Terraform mode, type and provider version. A named
live scenario uses provider 3.5.0 and can be replayed with
`sh tests/kind/run.sh <scenario>`. A dash in the live column marks a pending
capture. Current API types remain candidates for live coverage. A named
removed API explains why its type uses the pinned synthetic card fixture only.
Run `pinned_schema_types_have_individual_svg_and_html_identities` for managed
card coverage and `pinned_data_sources_preserve_mode_and_explicit_references`
for data cards. The last column names a focused Kubernetes integration test or a `kind:` scenario,
or records an unverified relationship. For list and server information reads,
single-object matching is inapplicable. Check the table against both schema
snapshots with `node --test tests/ci/kubernetes-evidence.test.cjs`.

### Azure Provider schema inventory

The [Azure catalog](../src/provider/azure/types.tsv) keys each type by full provider source and Terraform mode. AzureRM managed types remain in the existing AzureRM catalog. AzureRM 4.81.0 and 5.16.0 contribute 399 data sources each, with 393 shared and six unique to each version. AzAPI 2.14.0 contributes four managed types and six data sources. AzureAD 3.10.0 contributes 58 managed types and 21 data sources. A schema entry alone does not certify any particular ARM resource kind or relationship.

To reproduce the AzAPI, AzureAD and Microsoft Graph inventory, run the following from the repository root with Terraform 1.17.3:

```sh
terraform -chdir=tests/fixtures/azure/providers init -backend=false -lockfile=readonly
terraform -chdir=tests/fixtures/azure/providers providers schema -json > /tmp/azure-schema.json
node scripts/check-azure-types.cjs /tmp/azure-schema.json
```

Use the extra argument `--extract` to refresh these two snapshots after reviewing a provider upgrade. Running the checker without arguments compares the checked-in snapshots and catalog offline.

The [mixed synthetic plan](../examples/azurerm/mixed.json) uses two subscriptions with identically named subnets. In the [SVG](../examples/azurerm/mixed.svg) and [offline HTML viewer](../examples/azurerm/mixed.html), follow `azapi_resource.apps` to `azurerm_network_interface.web`. Select `azurerm_role_assignment.subnet_reader` to inspect the grant at that subnet and its principal, `data.azuread_group.operators`. Rebuild with `sh scripts/update-examples.sh`. The earlier azemu example is a provider capture. The mixed plan uses fictional inputs and identifiers.

The [ARM type map](../src/provider/azure/arm-types.tsv) lists the specific resource kinds shared with AzureRM. Other known type strings retain their name and API version. Unresolved identities keep their Terraform address. A lookup matches a managed resource only with sufficient identity evidence. List reads keep their own card. Directory UUID matches use an explicit tenant ID from provider configuration or a verified Terraform reference. Data-plane endpoints and response payloads do not establish ARM containment.

Run `node scripts/azure-render-inventory.cjs target/release/planorama` after building the CLI to produce `output/resource-support/azure.tsv`. Each row records schema versions, synthetic SVG and HTML checks, dedicated relationship scenarios and capture coverage separately. The extended catalog has 500 synthetic drawing contracts and no live capture claims. The existing 1,153 AzureRM managed contracts remain independently verified.

The [AKS workload identity example](../examples/azurerm/workload-identity.svg) and its [offline viewer](../examples/azurerm/workload-identity.html) follow the Deployment's pod label and namespaced ServiceAccount through an AKS issuer, federated credential and user-assigned identity to the Storage Blob Data Reader assignment. The Kubernetes provider host identifies the cluster through its AKS host reference or a matching HTTPS FQDN. The token audience, subject and annotated client ID establish federation. The assignment uses the identity's principal ID and the storage account's ARM scope. The synthetic plan can be rendered without Azure credentials.

Compare the Blob Private Endpoint [before](../examples/azurerm/private-dns/before.svg) and [after](../examples/azurerm/private-dns/after.svg) adding `azurerm_private_dns_zone_virtual_network_link.apps_blob`. The endpoint stays in the services VNet and targets the storage account's Blob subresource. Its AzAPI-managed DNS zone group points to `privatelink.blob.core.windows.net` in both snapshots. The new link joins that zone to the apps VNet. These diagrams show Terraform configuration. Client lookups also depend on which DNS server the client uses and whether custom resolvers forward the storage namespace to a resolver that can see the linked zone.

The [Microsoft Graph example](../examples/azurerm/graph-directory.svg) and [offline HTML](../examples/azurerm/graph-directory.html) use synthetic request and response values. The pinned `microsoft/msgraph` 0.6.0 schema contains four managed types and two data sources. The six Terraform types have individual rendering contracts. A managed `msgraph_resource` with collection URL `groups` or `applications` also identifies its Entra kind. Other single-segment collections retain their collection name. Update, action, reference and membership operations keep their Terraform identities.

An AzureAD group or application read can follow the corresponding Graph object's exported `id` directly or match a unique object ID of the same kind in the same known tenant. Application client IDs and display names do not establish that relationship. Request bodies and response payloads are excluded from the Graph labels.

## Managed change counts

Run `node scripts/inventory-coverage.cjs plan.json` to count managed entries in
`resource_changes` by full provider source and type. More input files add to
the totals. Repeated entries count repeatedly. Other modes are separate.
Output includes provider and type names, so treat it as local data.

`managed` includes all managed entries. `inventoryDenominator` covers only the
pinned provider sources. AzureRM and Kubernetes use the union of the two
checked-in versions. Google and Google Beta have separate inventories.
`nonHelperDenominator` removes only the three explicit HashiCorp provider
addresses for random, local and null on registry.terraform.io. Missing or
foreign sources stay in the totals. This grouping says nothing about whether
a specific resource is needed in a diagram. It leaves addresses, references
and the CLI coverage report unchanged. Inventory membership alone cannot
establish placement, icon support or correct relationships.

## Additional managed providers

Planorama shows a named service badge for the following managed resources when
the plan explicitly supplies a matching provider source. The source and
resource type must both match. Other sources, unlisted types and data sources
keep their existing fallback behavior. The vSphere entries also accept the
legacy `hashicorp/vsphere` source. Both endpoints must use the same source.

### Provider-specific reference rows

Run `node scripts/provider-catalog.cjs --write` after changing the catalog or
[pinned samples](../tests/fixtures/provider-plans.json). The table counts
registered managed types, typed expression rules and boundary rules.
The weekly **Provider updates** workflow uses Terraform 1.17.3 and real plugin
schemas with mock providers. It renders a plan per provider in SVG and HTML
without applying it. For DigitalOcean the verifier restores the fixture’s VPC
expression because the mock test stream omits configuration. Separate synthetic
pairs exercise every registered reference in both formats, checking endpoints,
role, containment and provenance. After building the release CLI, run
`node scripts/verify-provider-plans.cjs digitalocean/digitalocean --compare`
or replace the source with `all`. Schema additions, removals, deprecations,
type, nesting mode and flag changes (including required and sensitive),
and missing paths fail the check. Review the JSON Lines artifact before
updating a pin. No versions are changed automatically.

[Boundary rules](../src/provider/additional/containment.rs) require one
matching managed parent and an identifier reference without contradictory
known values, such as
`vpc_uuid = digitalocean_vpc.main.id` or a Proxmox node name reference with matching provider configuration.
Cross-provider references identify explicit dependencies between recognized
providers. Neither representation proves network reachability.
[Mixed example](../examples/mixed-platforms.svg).

The [platform](../src/provider/additional/platforms.rs) and [infrastructure](../src/provider/additional/infrastructure.rs) catalogs list the exact
managed types and reference rules. Each rule matches a consuming resource type,
an expression path and a referenced type. For example, a DigitalOcean load
balancer can show separate VPC and LB target rows. Terraform still supplies
the dependency edges. A row describes an expression reference and does not
prove attachment, traffic flow or effective access. Literal names and IDs,
`depends_on`, incomplete expressions, mixed target types and foreign sources
do not produce these rows. The same provider source can span multiple aliases.

Only explicitly identified managed consumers receive these rows. Tailscale
device settings can point at a `data.tailscale_device` lookup. vSphere rules
also cover compute cluster, datastore, network, VM template and datacenter
lookups. These retain data mode and do not gain managed badges. Provider APIs and
credentials are unnecessary. The linked versions identify the documentation
used to select types, not a runtime version requirement.

| Provider and version | Badge | Managed types | Reference rules | Boundary rules | Display level |
| --- | --- | ---: | ---: | ---: | --- |
| [digitalocean/digitalocean 2.113.0](https://registry.terraform.io/providers/digitalocean/digitalocean/2.113.0/docs) | DigitalOcean | 34 | 11 | 5 | Containment |
| [hetznercloud/hcloud 1.72.0](https://registry.terraform.io/providers/hetznercloud/hcloud/1.72.0/docs) | Hetzner Cloud | 24 | 10 | 1 | Containment |
| [bpg/proxmox 0.127.0](https://registry.terraform.io/providers/bpg/proxmox/0.127.0/docs) | Proxmox | 34 | 15 | 3 | Containment |
| [cloudstack/cloudstack 0.7.0](https://registry.terraform.io/providers/cloudstack/cloudstack/0.7.0/docs) | CloudStack | 28 | 9 | 2 | Containment |
| [vultr/vultr 2.34.1](https://registry.terraform.io/providers/vultr/vultr/2.34.1/docs) | Vultr | 20 | 7 | 1 | Containment |
| [linode/linode 4.11.0](https://registry.terraform.io/providers/linode/linode/4.11.0/docs) | Linode | 23 | 9 | 1 | Containment |
| [tailscale/tailscale 0.30.0](https://registry.terraform.io/providers/tailscale/tailscale/0.30.0/docs) | Tailscale | 20 | 5 | 0 | Typed references |
| [hashicorp/vault 5.14.0](https://registry.terraform.io/providers/hashicorp/vault/5.14.0/docs) | Vault | 24 | 9 | 0 | Typed references |
| [gitlabhq/gitlab 19.7.0](https://registry.terraform.io/providers/gitlabhq/gitlab/19.7.0/docs) | GitLab | 23 | 9 | 1 | Containment |
| [grafana/grafana 5.3.0](https://registry.terraform.io/providers/grafana/grafana/5.3.0/docs) | Grafana | 18 | 7 | 0 | Typed references |
| [mongodb/mongodbatlas 2.23.0](https://registry.terraform.io/providers/mongodb/mongodbatlas/2.23.0/docs) | MongoDB Atlas | 16 | 8 | 4 | Containment |
| [confluentinc/confluent 2.97.0](https://registry.terraform.io/providers/confluentinc/confluent/2.97.0/docs) | Confluent | 17 | 9 | 2 | Containment |
| [oracle/oci 10.0.0](https://registry.terraform.io/providers/oracle/oci/10.0.0/docs) | OCI | 32 | 14 | 3 | Containment |
| [kreuzwerker/docker 4.7.0](https://registry.terraform.io/providers/kreuzwerker/docker/4.7.0/docs) | Docker | 12 | 9 | 0 | Typed references |
| [terraform-provider-openstack/openstack 3.6.0](https://registry.terraform.io/providers/terraform-provider-openstack/openstack/3.6.0/docs) | OpenStack | 23 | 12 | 1 | Containment |
| [vmware/vsphere 2.18.0](https://registry.terraform.io/providers/vmware/vsphere/2.18.0/docs) | vSphere | 21 | 15 | 0 | Typed references |
| [aliyun/alicloud 2.7.0](https://registry.terraform.io/providers/aliyun/alicloud/2.7.0/docs) | Alibaba Cloud | 27 | 11 | 3 | Containment |
| [integrations/github 6.13.0](https://registry.terraform.io/providers/integrations/github/6.13.0/docs) | GitHub | 25 | 10 | 0 | Typed references |
| [datadog/datadog 4.34.0](https://registry.terraform.io/providers/datadog/datadog/4.34.0/docs) | Datadog | 23 | 7 | 0 | Typed references |
| [snowflakedb/snowflake 2.25.0](https://registry.terraform.io/providers/snowflakedb/snowflake/2.25.0/docs) | Snowflake | 23 | 16 | 0 | Typed references |

The [DigitalOcean network](../examples/digitalocean-network.svg) uses a [synthetic plan](../tests/fixtures/digitalocean-network-plan.json).

The [Docker container](../examples/docker-network.svg) uses a [synthetic plan](../tests/fixtures/docker-network-plan.json).

Run `cargo test --locked --lib provider::additional::tests` to check catalog
ordering, source and mode isolation, the registered expression paths and
their SVG and HTML output, including anonymized output.

### Other service badges

| Source | Service | Managed types |
| --- | --- | --- |
| [hashicorp/helm](https://github.com/hashicorp/terraform-provider-helm/tree/0e0a60f31821ab5d2948daecb882a1ac27a98405/docs/resources) | Helm | `helm_release` |
| [sacloud/sakura](https://github.com/sacloud/terraform-provider-sakura/tree/d0f0657845a1ff2470e259817d4f810888573b80/docs/resources) | Sakura Cloud | [122 managed types in v3](../src/provider/additional/sakura-v3.txt) |
| [sacloud/sakuracloud](https://github.com/sacloud/terraform-provider-sakuracloud/tree/355a7d2be22dc6fc066a1e2ee732738907417106/website/docs/r) | Sakura Cloud | [45 managed types in v2](../src/provider/additional/sakura-v2.txt) |
| [okta/okta](https://github.com/okta/terraform-provider-okta/tree/d3c78c135538e1e9f57e0d30de33ffd702049eb8/docs/resources) | Okta | `okta_group`, `okta_user`, `okta_app_oauth`, `okta_auth_server` |

These are spatial cards with standard Terraform reference edges. A label does
not establish that two resources share an account, cluster or namespace.
In particular a Helm release and a Kubernetes namespace with matching names
can belong to different clusters. A Terraform reference records a dependency
without inferring ownership. No provider API, credentials or logo files are required.

The [Sakura Cloud example](../examples/sakura-cloud.svg) shows a server with
references to a switch, a packet filter and a disk created from an archive.
The [sample plan](../tests/fixtures/sakura-cloud-plan.json) uses the v3 provider.
The two provider sources have separate type lists. For example, the v3 VPN
router uses `sakura_vpn_router`, while v2 uses `sakuracloud_vpc_router`.
