# Generation configuration

## CLI output and addresses

`-o PATH` chooses the destination; `--format svg|html|json|mermaid` chooses the format.
The default is SVG with `diagram.svg`; HTML defaults to `diagram.html`, JSON to `architecture.json` and Mermaid Markdown to `diagram.md`.
`--address-format qualified` (default) displays Planorama-qualified labels;
`--address-format terraform` uses native Terraform addresses. Both preserve full
identities and wrap long addresses rather than truncating them.

The selected format applies to resource/container cards, embedded members and
routes, Logical Resources, Logical Component members and source-backed headings,
Relationship Resources sources/endpoints, and Uses/parent/reference rows in SVG
and offline HTML. Named-state prefixes, data/managed identity, instance keys and
deposed identity remain distinct. Measurements reserve space for either format.
Known provenance/reference identities use the same module-aware formatter even
when their resource is lowered or absent from the selected view; this does not
create a new navigation target. Unresolved identifiers and unavailable component
members without unique identity context remain verbatim and unlinked. Historical
`Moved from:` addresses retain the reported spelling because a previous object's
full context may be unavailable. Free-form labels and check-object names are not
interpreted as resource identities. DOM IDs, canonical metadata, search identities
and the viewer's Copy Terraform address behavior are unchanged.

`-` selects stdin or stdout. For example, in a POSIX shell:

```sh
planorama - -o - < plan.json > diagram.svg
```

## Configuration files

`--config PATH` reads one UTF-8 TOML file. `--preset NAME` selects one of its
named presets and requires `--config`. Paths are relative to the process working
directory. No file is discovered automatically, including `planorama.toml` in the
current or parent directories. There is no user-wide configuration, environment
variable expansion, include, or preset inheritance.

```sh
planorama examples/plan.json --config examples/planorama.toml --preset review -o review.html
planorama examples/plan.json --config examples/planorama.toml --preset review --format svg --no-changed-only -o review.svg
```

Priority is **built-in defaults → `[generation]` → `[presets.NAME]` → explicit
CLI options**, regardless of where `--config` and `--preset` appear on the command
line. Omitting a key preserves the lower layer. Explicit `false` overrides `true`.
Without `--preset`, only the common settings apply. Without `--config`, existing
CLI defaults and generation behavior apply.

Both tables accept exactly these keys, using the same spelling as CLI options:

| Key | TOML value | Built-in default |
| --- | --- | --- |
| `cloudflare-value-matches` | boolean; typed Cloudflare value matches distinct from verified provenance | `false` |
| `cloudflare-accounts`, `cloudflare-zones` | Arrays of Cloudflare IDs or `unknown` | `[]` |
| `cloudflare-groups` | Boolean | `false` |
| `anonymize` | boolean; [full identifier anonymization](anonymization.md), incompatible with reports/diagnostics | `false` |
| `format` | `"svg"`, `"html"`, `"json"` or `"mermaid"` | `"svg"` |
| `icon-mode` | `"service-name"` (`"icon"` is rejected) | `"service-name"` |
| `address-format` | `"qualified"` or `"terraform"` | `"qualified"` |
| `hide-relationship-legend` | boolean | `false` |
| `omit-relationship-legend` | boolean; entire card, overriding partial hide | `true` when neither legend key is set |
| `changed-only` | boolean | `false` |
| `modules` | array of module selector strings | `[]` |
| `spatial-types` | array of allowed AWS type strings (see below) | `[]` |
| `focus` | array containing zero or one resource address | `[]` |
| `focus-depth` | nonnegative integer, requires focus | `1` when focused |
| `diagnostics` | boolean | `false` |
| `timings` | boolean | `false` |
| `html-diagnostics` | boolean, requires HTML | `false` |
| `html-semantic-diagnostics` | boolean, requires HTML | `false` |
| `layout-diagnostics` | boolean | `false` |

All builds exclude icon artwork and reject explicit `icon` mode from CLI flags
or configuration. Use `service-name` or omit the option.

Every boolean can be disabled on the CLI with `--no-` followed by its key, for
example `--no-changed-only`, `--no-hide-relationship-legend` or
`--no-html-semantic-diagnostics`. Repeated scalar/boolean CLI options use the last
value. Booleans use flags on the CLI, not `--key=false` syntax.

After merging config, preset and CLI settings, an explicit `omit-relationship-legend` controls whether the card is present. If only `hide-relationship-legend` is set, `true` shows action colors only and `false` shows the full card. Use `--no-omit-relationship-legend` to restore a card omitted by a lower layer.

Arrays replace the lower layer completely; they never concatenate across layers.
`modules = []` or `--no-modules` clears module selection. Multiple CLI `--modules`
options still build a union within the CLI layer; `--no-modules` clears all earlier
CLI module selectors, and later `--modules` starts a new selection.
`focus = []` or `--no-focus` clears focus and the lower layer's depth. A depth
explicitly set in that same layer still requires a focus. `--focus ADDRESS`
replaces the configured focus; the existing single-resource selection contract
does not accept multiple focus addresses. Named-state selectors retain their
`STATE:ADDRESS` spelling. See [selection semantics](filtering.md).

```toml
[generation]
icon-mode = "service-name"
changed-only = true

[presets.review]
format = "html"
hide-relationship-legend = true

[presets.full]
changed-only = false
modules = []
focus = []
```

Inputs, named states, provider evidence, remote-state mappings, output paths,
coverage report options and layout JSON report paths remain explicit CLI arguments.
Configuration cannot invoke external commands. `--list-modules` rejects
`--config`/`--preset`, as it lists the original input rather than generating a view.
The resolved output format determines the usual default `diagram.svg`, `architecture.json`,
`diagram.md` or `diagram.html`; output and report destinations cannot overwrite the config file.

Unknown keys (including in unused presets), invalid types or enum values, malformed
TOML, missing files and missing preset names are errors. Config parsing errors
identify the supported key or syntax byte position without echoing configuration
contents or invalid values. Final option combinations and resource selectors are
validated by the existing CLI and selection pipeline after overrides. In
particular, an HTML-only setting must be disabled when overriding `format` to SVG.
An unused preset's combinations are not evaluated against the input.

The [sample file](../examples/planorama.toml) contains generation settings only.
File I/O and TOML decoding live in `cli::settings`; its typed `Generation` values
merge independently of file access, then populate the existing render, selection
and diagnostic options. SVG/HTML generation uses the shared pipeline.

## Explicit Spatial types

Repeat `--spatial-type TYPE` to display selected types as independent Spatial cards.
The exact allowlist is `aws_ssm_parameter`, `aws_cloudwatch_metric_alarm`,
`aws_iam_role`, `aws_iam_user`, `aws_iam_group`,
`aws_iam_openid_connect_provider` and `aws_iam_saml_provider`.
These types default to Logical; only HashiCorp AWS identities are eligible.
Unsupported type strings are errors. Foreign-provider lookalikes and unknown
resource types retain their existing fallback.

```sh
planorama plan.json --spatial-type aws_iam_role --spatial-type aws_iam_openid_connect_provider -o federation.svg
```

TOML uses `spatial-types = ["aws_iam_role"]` in either generation table, following
the existing kebab-case convention. Arrays replace lower layers. Repeated CLI
flags accumulate within the CLI layer; `--no-spatial-types` clears earlier and
configured types. Later flags start a new list. An empty TOML array clears the
lower layer. Rust `Options` and the Wasm JSON request use `spatial_types`.

The shared immutable projection applies presentation after selection and context
closure, before reference measurement/layout. Focus alone does not activate it.
Roles, scopes, identities, actions, relationships and coverage stay unchanged.
Service and ordinary configuration references retain their meaning and details,
including unresolved and unavailable endpoints. This adds no Embedded owner,
effective-permission, trust or monitoring-success claim and exposes no attribute
values. See the [comparison](purpose-placement.md) for the five scenarios.

## Terraform state

Single files, stdin, named inputs and diff snapshots accept saved plan JSON,
[Terraform show state JSON](https://developer.hashicorp.com/terraform/internals/json-format)
(format 1.x with a root module or outputs), and raw Terraform state v4.
The standalone `{"format_version":"1.0"}` emitted for an empty state is also accepted.
The parser does not run Terraform or contact a backend.

```sh
planorama terraform.tfstate -o current.svg
terraform state pull | planorama - --format mermaid -o current.md
planorama diff dev.tfstate prod.tfstate --format markdown
```

State instances are unchanged. The reader keeps addresses, module and instance
keys, deposed identities, provider sources and explicit dependencies. It discards
attribute values, outputs and provider-private payloads. Dependencies from
`depends_on` or raw `dependencies` point from prerequisite to consumer. Missing
or ambiguous targets are skipped. Use `--diagnostics` on each input to distinguish
missing targets, unresolved instance keys, ambiguous targets and self references.
Diagnostics contain resource addresses. A snapshot lacks the configuration expressions
needed to infer many provider-specific roles or remote-state output references.
Use a saved plan for change review. Keep original state files private.

## Mermaid Markdown

`planorama plan.json --format mermaid -o diagram.md` writes one
[Mermaid code block for GitHub](https://docs.github.com/en/get-started/writing-on-github/working-with-advanced-formatting/creating-diagrams).
The left-to-right flowchart uses the same selected graph as architecture JSON,
including isolated resources, components and named states. Relationships have
kind labels and preserve direction. Subgraphs group named states, modules and recognized network and subnet
boundaries. Containment also remains a labeled edge. Green, amber, red and
purple indicate create, update, delete and replacement respectively. Node IDs
are generated locally. Labels use Terraform addresses, with Mermaid entities
or visible Unicode code points for special characters. Use `--anonymize`
before sharing sensitive identifiers. Layout diagnostics and the overview
view require SVG or HTML.

## Architecture JSON

`planorama plan.json --format json -o architecture.json` exports the selected
architecture before layout. Named states, selection and anonymization use the
same projection as the diagram. The default output path for JSON is
`architecture.json`. Schema version 1 has these fields:

- `schema_version` is an integer. Readers should ignore additional fields and reject unrecognized versions. Removing fields or changing their meaning requires a new version.
- `resources` contains resources and synthetic components. Each identity is a pair of nullable state name and opaque architecture ID. Resource records include the Terraform address, deposed key, mode, type, provider source and resolved scope. Components identify their type and members.
- `relationships` contains endpoint identities (`from`, `to`), kind (including parent-to-child `containment`), direction and sorted evidence categories. An empty evidence list indicates missing provenance. The opt-in `configured-value` category identifies a typed value match. Cross-state dependencies carry `remote-state` evidence.

Anonymized IDs are local to one export. The document contains no layout coordinates or raw change values.

Use `planorama diff before.json after.json --format mermaid -o changes.md`
for a change-only flowchart. Resource labels describe added, removed, changed
and uncertain identities. Added links are green and removed links are red.
`--anonymize`, named snapshots and `--detailed-exitcode` work as in JSON.
The multi-environment table supports JSON or Markdown only.

## Comparing architecture snapshots

Run `planorama diff before.json after.json` on two plans, two states or one of each.
Unresolved state references are excluded from confirmed link changes. A mixed
comparison uses the plan's surviving resources, omits synthetic components and
compares common identities and types. A standalone `forget` removes the state
binding without destroying the remote object. A combined create and forget
operation retains the newly managed resource. It does not infer link, scope, import or
role changes from evidence available only to the plan. Incomplete results
include a `limitations` array in JSON, a notice in Markdown and HTML, and
exit 1 with `--detailed-exitcode`. Confirmed additions and removals remain visible.
The version 1 JSON diff goes to stdout or the path given by `-o`. For named
states, repeat `--before-state ID=PATH` and `--after-state ID=PATH`; optional
`--remote-state CONSUMER:ADDRESS=PRODUCER` mappings apply to both snapshots.
Invalid mappings or unresolved remote-state output provenance stop the comparison.
Use `--anonymize` for report-local numeric identities.

Resource identity includes state, address and deposed key. A unique explicit
move can match across addresses when provider and mode agree. Overlapping
claims and incompatible or missing provider identities on potential matches
appear in `resources.unknown`; incident links are omitted. Changed records list
the names of changed architecture fields. An import contributes only its
metadata flags. Resource and relationship additions/removals describe the
two snapshots independently of Terraform's proposed actions. Relationships
compare their endpoints, kind and direction after resolving moves.

To compare diagrams at the same scale, run
`planorama diff before.json after.json --svg-dir comparison`.
The command creates a new directory containing `before.svg` and `after.svg`.
The two diagrams reserve space for the union of the snapshots. Matched resources
with the same containment path share a position. A resource that changes parent
appears under its respective parent in each diagram. Each side shows its own
relationships. The same named-state arguments and `--anonymize` apply to both.

For a pull request or a GitHub Actions job summary, use
`planorama diff before.json after.json --format markdown -o changes.md`.
Append the report in Actions with `cat changes.md >> "$GITHUB_STEP_SUMMARY"`.
The report groups resource, containment and relationship changes. It pairs a
parent or endpoint change when exactly one removal and one addition of the
same kind and direction have a uniquely matched endpoint in common. Ambiguous
resource matches and unavailable remote-state comparisons have separate
messages. Use `--anonymize` to replace identifiers throughout the report.

Compare any number of single-file environments against the first one.

```sh
planorama diff --environment dev=dev.json --environment staging=staging.json \
  --environment prod=prod.json --format markdown -o environments.md
```

Use distinct state-style IDs. Markdown includes a count table and each
pair's full diff. JSON (default) contains `baseline` and ordered
`comparisons` with an `environment` and a standard `diff` per entry.
`--anonymize` numbers environments by input order. Resource pseudonyms
are local to each pair. A failed read aborts the report. The detailed
exit code covers all pairs, with incomplete matches taking precedence.

With `--detailed-exitcode`, exit 0 means the snapshots match, 2 means there is
a confirmed change, and 1 means the comparison is incomplete or execution
failed. Unknown identities take precedence over confirmed changes. Unresolved
remote-state evidence also returns 1, including when Markdown can describe the
problem. Without this option, a successfully written report returns 0.

A GitHub Actions step can append the Markdown report only for confirmed changes:

```yaml
- shell: bash
  run: |
    code=0
    planorama diff before.json after.json --detailed-exitcode --format markdown -o changes.md || code=$?
    case "$code" in
      0) ;;
      2) cat changes.md >> "$GITHUB_STEP_SUMMARY" ;;
      *) exit "$code" ;;
    esac
```

## Named-state dependency overview

Generate a compact SVG with one node per loaded state, including isolated states:

```sh
planorama --state-overview \
  --state app=tests/fixtures/multi/consumer.json \
  --state network=tests/fixtures/multi/producer.json \
  --state dns=tests/fixtures/multi/single-region.json \
  --remote-state app:data.terraform_remote_state.network=network -o overview.svg
```

The arrow points from the consumer to the provider. Its count is the number of
distinct (consumer resource, remote-state data source, output name) references
for that pair. Repeated expressions and multiple resources backing one output
count once. In the example, app → network has count 2 and dns is isolated.

Missing mappings and outputs without verified source evidence appear below the
graph, grouped by consumer state and reason. See the [generated example](../examples/state-overview.svg). Omitting the mapping above shows
two unresolved references. State or output names alone do not establish a link.
Use `--anonymize` for numbered state labels. The default file is
`state-overview.svg`; `-o -` writes SVG to stdout.

## Offline comparison page

Run `planorama diff before.json after.json --format html -o comparison.html`.
Use the display menu to switch between synchronized panes or show either side.
Scroll either diagram to pan, zoom with the toolbar and choose a difference to
reveal its first endpoint. A changed parent can put the second endpoint at a
different position. Nested containment has no separate path. Unknown matches
remain separate. Add `--anonymize` to use comparison-local labels.
This uses the CLI diff options for named states and detailed exit codes too.

### Script with separate Markdown and SVG files

For a single pair of trusted, local plan files and a release CLI, use a new
output directory. Keep both inputs unchanged until the command finishes.

```sh
node scripts/compare-plans.cjs target/release/planorama before.json after.json review
```

Open `review/index.html` locally. The page packages the paired diff SVGs at
the same scale, lists changed resources and link endpoints, and shows
delete/create and create/delete actions from the second plan separately.
An address change needs an unambiguous move to count as a move. The lists
are authoritative when a visual outline is absent or multiple changes overlap.
`review/changes.md` contains the CLI summary for review.
These outputs contain unredacted identifiers. Keep the directory private.
For anonymized comparisons use the CLI options above.
