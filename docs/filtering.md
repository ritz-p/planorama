# Focused diagrams

Selection settings can also come from an explicit [TOML config and preset](configuration.md).
CLI selections replace configured arrays. `--no-modules`, `--no-focus` and
`--no-changed-only` clear the corresponding configured selection; clearing focus
also removes inherited depth.

`--list-modules` lists original input modules without semantic projection, layout,
routing or diagram output. It writes deterministic tab-separated text to stdout;
`-o modules.txt` writes that text to a file. Inputs follow the normal positional,
stdin and named `--state` rules. Only input options, `-o` and `--timings` can be
combined with this mode; rendering, evidence, diagnostics and selection options
are rejected explicitly.

Each row gives a selector, evidence kind, direct resource-instance count and count
including descendants. Managed and data instances both count; current and each
deposed object count separately. An identity appearing in both planned values and
resource changes counts once; repeated address/deposed identities within
`resource_changes` are rejected. Group cards are never counted. Root rows are marked not selectable. Named
states show `STATE:` prefixes. Rows backed by resource identities or values-module
records are instances (including known empty instances); configuration rows are
marked aggregates and may cover several backed instances. Zero means no backed
resources in the input, not proof that a configuration-only call has no future
instances. Unknown count/for_each instances are never invented. Ancestor/subtree
and aggregate rows overlap, so their totals must not be added together.

```sh
planorama plan.json --list-modules
planorama --state app=app.json --state network=network.json --list-modules -o modules.txt
```

Pass a non-root row's selector to `--modules`, with the shell quoting described
below. The listing contains identities and counts, never resource attribute
values or provider configuration.

`--modules ADDRESS...` selects the union of Terraform module subtrees. Repeat the
option or pass several space-separated addresses; commas are part of keys, not
separators. Put the input before this variable-length option. Selection is based
on original Terraform identities, including logical rows, embedded Routes and
lowered relationships, rather than the module of a display group.

`module.app` includes its direct resources and descendants, across all count and
for_each instances, but never `module.application`. An index constrains only its
own path segment: `module.app.module.db[2]` selects db instance 2 under every app
instance; `module.app[0].module.db` selects all db instances under app instance 0.
String keys retain dots, commas, colons, quotes and escapes. Resource addresses,
malformed syntax and unknown modules are errors. Known empty/configuration-only
modules are valid empty selections; configuration does not prove any indexed
instance exists. Validation precedes other filters.

For named inputs use `STATE:MODULE_ADDRESS`. An unqualified selector matching
multiple states is an error. Overlapping or repeated selectors do not duplicate
resources, and argument order does not change the diagram. Root resources have
no module selector; omit `--modules` to include them normally.

Modules, focus and changed-only intersect before context closure. No general
dependency expansion is added: focus depth affects only focus. Containment parents,
verified Route Table owners and cross-state provenance can remain outside the
selected modules. A selected lowered relationship uses its existing endpoint
representation. Excluded logical targets remain unavailable without fragment
links. Module selection creates no new module containers in the generated diagram.
The [browser generator](browser.md) provides original-input module and resource
pickers that pass exact selectors to these same selection rules.

```sh
planorama plan.json --modules module.app module.database -o selected.svg
planorama plan.json --modules 'module.app["blue,west:1"]' --modules module.database --format html -o selected.html
planorama --state app=app.json --state network=network.json --modules app:module.api network:module.vpc -o selected.svg
```

The examples use POSIX shell quoting. Quote the entire selector and preserve its
literal double quotes using your shell's native argument rules; Windows PowerShell
versions can differ when forwarding quotes to native commands.

`--focus ADDRESS` selects an exact native Terraform resource address and its
undirected architecture neighbors, after semantic transformation. The default
depth is 1; `--focus-depth 0` selects only the resource. A lowered association's
address selects its two endpoints. Unknown or ambiguous addresses are errors;
for named states use `--focus STATE:ADDRESS` to disambiguate identical addresses.
An address shared by current and deposed objects is ambiguous.

SNS subscriptions, Lambda event-source mappings and EventBridge targets retain a logical row, so focusing one at depth zero
selects that row. Its verified endpoint links become unavailable if the endpoints
are excluded. Ordinary neighbor expansion includes its referenced endpoints;
messaging paths require both displayed endpoints.

`--changed-only` retains non-no-op actions and resources with move, import,
removal, drift or other change metadata, including endpoints of changed lowered
relationships and resolved cross-state relationships whose producer output has a
non-no-op action. Combined with focus it intersects these selections first.
Containment ancestors and verified owning Route Tables are then retained automatically. Cross-state relationships
retain both endpoints transitively, even at depth zero, to preserve provenance.
Context nodes can therefore be unchanged or outside the requested depth.

Use `--changed-only --context-depth 1` to include unchanged neighbors of all
matching changes. Depth counts undirected architecture hops, like focus.
Explicit module, scope and focus limits apply to traversal. Required parents and
cross-state provenance are added afterwards. Omit the option or use zero for
the original selection. Non-anonymous CLI output reports additional nodes and
distinct adjacent nodes outside the view on stderr. These are graph nodes,
not Terraform instance counts. Coverage selection details identify added
neighbors as “change neighborhood”. The HTML Generation information panel shows
the effective change context depth, including the default of zero. TOML accepts `context-depth`.

RDS cluster membership and EFS/KMS/S3 encryption/Secrets Manager presentation ownership do not
expand selection.
If the owner is excluded, selected children return to ordinary visible cards.
If a child is excluded, only the remaining selected children occupy the owner card.

If an ElastiCache Replication Group's referenced Subnet Group is excluded, its
inferred VPC placement is removed and the replication group remains visible.
That removed placement does not retain an otherwise unselected VPC as context.

Plan checks/status remain visible. Logical components are shown only when all
their members remain. Empty state panels remain identifiable. Filters create a
new architecture graph without changing parsed plans or the original graph.

The optional `--coverage-report PATH` Markdown report preserves input counts and reports selected/excluded instances.
Excluded includes metadata suppressed during projection and resources outside CLI
selection; it does not mean those resources are absent from Terraform. Required
context is included in selected counts. See [coverage accounting](coverage.md).

The report records direct-selection and additional-context counts plus overlapping
retention reasons. Add `--coverage-selection-details 100` for a bounded list of
selected identities and reasons, including context outside the requested modules
or focus depth. No excluded identity list is included.

Logical Terraform resources participate in the same selection and neighbor rules.
Their references retain stable source identities even if a target is filtered out;
rendering must check target availability before emitting a fragment link.
Logical-resource grouping runs after selection and does not expand it: only
selected rows appear, and groups with no remaining resources are omitted. Links
still identify an individual resource within its group.

These filters also apply to `--format html`. Viewer search and per-card logical
action filters operate within the generated view; they cannot restore resources
excluded by CLI selection. See [the local viewer](viewer.md).
Its neighborhood SVG export extracts a copy of that effective view with the original
layout and required context; it cannot recover CLI-excluded resources or repack cards.

```sh
planorama plan.json --changed-only -o changes.svg
planorama plan.json --focus module.app.aws_instance.web --focus-depth 2
planorama --state app=app.json --state network=network.json --focus app:aws_instance.web
```

### Cloudflare administrative scope

Repeat `--cloudflare-account ID|unknown` / `--cloudflare-zone ID|unknown` to select
known Account/Zone scope, or its unknown bucket. Values in a dimension are OR;
Account, Zone, modules, focus and changed-only are AND, followed by required-context
retention. Only canonical Cloudflare resources match. Account/Zone owners may be
absent. See [scope evidence and management index](cloudflare.md#account--zone-selection-and-administrative-index).

## Purpose views

Pass `--view NAME` or set `view` in TOML. Use `full` to restore the usual diagram.

- `overview` groups projected nodes by state, account, region and service (type when unavailable). Both outputs report omitted graph edges. HTML adapts the number of columns to the window width. Select a group with a click, Enter or Space to list addresses, deposed instances and planned actions within that group. Escape or Back to overview returns focus to the group. Anonymized reports use the same pseudonyms throughout. SVG keeps a fixed layout. It skips routing and interactive diagnostics. A dash means unavailable scope. Counts exclude lowered relationship resources.
- `network` starts from network-related type tokens such as subnet, gateway and ingress. `security` starts from identity and policy roles and tokens such as iam, security, kms and firewall. Both include one hop of neighbors. These are discovery heuristics, not exhaustive classifications or evidence of reachability or permissions.
- `dependency` retains endpoints of recorded dependency and cross-state edges. Detailed views retain context and other relationships between included nodes. Combine with `--focus` and `--focus-depth` to explore one area.
- `changes` enables changed-only with one hop by default. Override with `--context-depth`.

Example: `planorama examples/plan.json --view network --format html -o network.html`.

## Compare purpose views locally

From the repository root, build the release CLI and generate a standalone
comparison of the maintained synthetic samples. Use the normal development
environment with Chromium and ChromeDriver for browser measurements.

```sh
cargo build --release --locked --bin planorama
node scripts/compare-views.cjs --measure
```

Open `output/view-comparison/index.html` in a browser with gzip
`DecompressionStream` support. Omit `--measure` to skip Chromium or set
`PLANORAMA_BIN` to another native CLI. Generated files are replaced on rerun.
The interactive report embeds both SVG and HTML. The adjacent files retain
each command's output for inspection. Its independent gallery uses the same
ten synthetic resources as the [site sample](https://github.com/ritz-p/planorama-site/blob/e32be81a7ceed92a0c0122e72e85dd9d582bf306/samples/provider-gallery.json).

Use overview for counts, network for connectivity context, dependency with
a focused neighborhood for upstream and downstream references, and changes
for reviewing edits in context. Changed-only selection can remove unrelated
resources. Presets can combine settings. The independent-card placement
trials only rearrange the sample and do not change the CLI defaults.

Each row compares with the first diagram for that input. The Azure pair
compares separate before and after plans. Movement counts changed top-left
positions among matched state, address, mode and deposed identities.
Relationship totals include cross-state paths. Overview omits all lines.
Fit and minimum font estimates assume a 1280 × 720 viewport. Browser
findings use the [presentation checks](presentation-quality.md) on individual
SVG outputs. Missing or incomplete measurements are shown as a dash.
Rendering time is a single observation per format.

Select a diagram on each side and start a timed question for A or B.
The other diagram is hidden during that trial. Switching views cancels an
unfinished trial. Export the session as JSON before closing the page.
The report sends no responses to a server. For comparisons across readers,
alternate the first view and use one attempt per question per reader.
Score the fraction of correct answers including unidentified responses
in the denominator. Compare elapsed time for correct responses separately.
The preset questions measure retrieval from the original plan, so an
omission can prevent an answer. Terraform references do not prove reachability.
