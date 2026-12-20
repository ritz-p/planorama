# Browser generation

The browser API accepts [plan or state JSON](configuration.md#terraform-state) as a string or explicit named inputs and
returns SVG, self-contained HTML or Mermaid Markdown in memory. It uses the native CLI's parser,
semantic rules, selection, layout and rendering. JSON-only AWS accounts remain
unknown; no verified saved-plan provider evidence or account inference is added.

Generated HTML includes the shared [generation information contract](viewer.md#generation-information),
including effective selection settings, generator version and the revision compiled
into the Wasm engine. It never substitutes the hosting site's revision. Setting
origins remain unavailable. [Build provenance](../CONTRIBUTING.md#build-provenance)
uses the same acquisition and fallback rules for native and Wasm builds.

## 読者別の入口

- 利用者: [起動](browser-development.md#build-and-run)、[設定](#sample-ui-settings)、[named inputs](#named-state-inputs)、[privacy](#privacy-and-lifecycle)、[制限](#limits-and-verification)。
- API 利用者: [共通 API・options](#api-and-supported-options)、[remote-state mapping](#explicit-remote-state-mappings)、[engine・分割実行・memory](browser-engine.md)。
- 開発者: [build・検証](browser-development.md)、[CI 運用](ci.md#browser-wasm-432)。生成後の HTML 操作は [viewer](viewer.md) が正本です。

## API and supported options

| API | Result |
| --- | --- |
| Rust `planorama::generate(json, &planorama::Options::default())` | `Result<Generated, Error>`; `Generated` has `content` and `diagnostics` |
| Wasm `wasm_bindgen.generate(jsonString, optionsJsonString)` after `initSync` | JSON string with the same fields; errors throw a JSON string with `code` and `message` |
| Rust `planorama::inspect_modules(json)` | `Result<Vec<ModuleInventoryEntry>, Error>` |
| Rust `planorama::inspect_resources(json)` | `Result<Vec<ResourceInventoryEntry>, Error>` |
| `inspect_input(json)` | Both inventories from one parse; used by the sample Worker |
| Rust `planorama::inspect_input_summary(json)` | `Result<InputSummary, Error>`; bounded action/provider summary |
| Rust `planorama::inspect_named_input_summaries(&[NamedInput])` | `Result<NamedInputSummary, InspectionError>`; input rows and aggregate |

Wasm `wasm_bindgen.inspect_modules(jsonString)` and
`wasm_bindgen.inspect_resources(jsonString)` serialize the corresponding arrays;
`inspect_input(json)` serializes both in an object. Inspection
uses the original input and CLI collectors without projection, selection, layout
or routing; it shares generation's input limit and safe errors. Parser, graph and
layout types are private. Public diagnostics are deduplicated static descriptions
without addresses, paths, excerpts or values; CLI diagnostics remain detailed.
Generation codes are `input_too_large`, `invalid_json`, `unsupported_input`,
`invalid_options`, `selection_failed`, `generation_failed` and `resource_limit`.
The Worker reports runtime traps as generic generation failures. For
[`resource_limit`](browser-engine.md#resource-limit-reasons), the sample displays
fixed guidance in Japanese when the browser language is Japanese and English
otherwise. The synchronous sample retains its existing generation limits.

Module rows contain `selector` (null for root), `instance` (false for
configuration aggregates), `direct` and `subtree` counts. Counts distinguish
managed/data and current/deposed objects; subtree includes direct resources,
so overlapping rows must not be summed. Empty/configuration-only modules count
zero and do not prove indexed instances exist.

Resource rows contain only `state`, `selector`, original `address`,
`resource_type`, `module`, `mode` (`managed`/`data`) and `current`/`deposed`
counts. Each exact focus address groups its objects; historical objects are not
individually selectable and ambiguous generation focus still fails. Attributes
and deposed keys are excluded. Single-plan `state` is null; named inventories
group by state/address and return `STATE:ADDRESS`. Pass selectors unchanged.

| Option | Values / default |
| --- | --- |
| `format` | `svg` (default), `html`, `mermaid` (except overview) |
| `address_format` | `qualified` (default), `terraform` |
| `icon_mode` | `service-name` (default and only supported mode; renders resource/service labels) |
| `hide_relationship_legend` | Boolean, false |
| `omit_relationship_legend` | Boolean; defaults to true when neither legend key is supplied. Explicit true omits the entire card. With only `hide_relationship_legend` supplied, true shows action colors only and false shows the full card |
| `html_semantic_diagnostics` | Boolean, false; requires `format: "html"` |
| `cloudflare_value_matches` | Boolean, false; opt-in typed Cloudflare value matches, distinct from verified Terraform provenance |
| `cloudflare_accounts`, `cloudflare_zones` | Arrays of exact Cloudflare scope IDs or `unknown`; OR within a dimension, AND across dimensions |
| `cloudflare_groups` | Boolean; show administrative membership index (default false) |
| `anonymize` | Boolean, false; [full identifier anonymization](anonymization.md), incompatible with either HTML diagnostics option |
| `html_diagnostics` | Boolean, false; requires `format: "html"` |
| `view` | `full` (default), `overview`, `network`, `security`, `dependency` or `changes`. See [purpose views](filtering.md). Overview omits edges and does not support diagnostics. |
| `changed_only` | Boolean, false. Changes always enables it. |
| `context_depth` | Nonnegative integer through 4294967295. Requires Changed only or Changes. Empty uses one hop in Changes and zero otherwise. Independent of focus depth. |
| `focus` | Resource address or null |
| `focus_depth` | Nonnegative integer; requires focus; default neighbor depth 1 |
| `modules` | Array of module addresses, default empty |
| `spatial_types` | Array of the seven [allowed AWS types](configuration.md#explicit-spatial-types), default empty |
| `remote_state_mappings` | Array of explicit named-state mappings, default empty; [schema below](#explicit-remote-state-mappings) |

Unknown keys, invalid enum values and invalid combinations fail explicitly.
In a Rust `Options` struct, set `omit_relationship_legend: false` to show the card.
Also set `hide_relationship_legend: true` for action colors only.

### Mermaid preview

Choose **Mermaid Markdown** to render the diagram in an isolated preview,
copy the fenced source or download `diagram.md`. When clipboard access is
blocked, the copy button selects the text for manual copying. The preview
is local and generation does not send input to an external renderer.
The browser build verifies the pinned Mermaid 11.12.0 npm archive and
includes its license. For offline builds, set `PLANORAMA_MERMAID_TGZ`
to the same verified archive. The standalone engine only generates text.

### Sample UI settings

Choose SVG, HTML or Mermaid Markdown and configure the API options above. Remote-state mappings are API-only.
Diagnostic panels require HTML; see [viewer diagnostics](viewer.md#semantic-diagnostics).
Module/focus pickers inspect the original inputs, not filtered output. Pass selectors
verbatim; selection never bypasses generation validation. Clearing focus disables
depth; blank depth uses 1, zero includes no neighbors. Spatial options preserve the
same seven-type allowlist as the CLI.

Reset restores defaults and clears selectors while keeping files and completed
inventories. Replacing inputs clears inventories/selectors; other settings remain.
Settings edits cancel pending work; search/pagination do not. Retry reloads both
inventories, and stale results cannot replace newer ones. Unsupported input forms
include event streams, binary plans and provider evidence; use the CLI
for Terraform execution and configuration/preset files.

### Export and import settings

**Export settings** downloads `planorama-settings.json`; **Import settings**
reads it explicitly. Choose the plan files and state names first, then import:
changing inputs afterwards follows the existing rule of clearing module/focus
selectors. Import retains selectors absent from completed inventories; generation
still validates them against the selected inputs.

The version 1 envelope is `{"schema_version":1,"settings":{...}}`. `settings`
uses the sample UI option names above, excluding API-only remote-state mappings
and memory budgets. Omitted fields use defaults. False values, empty arrays,
duplicate module selectors, exact quoted/indexed selectors and explicit zero
depth survive export/import. Spatial types use the shared generated allowlist.
This browser JSON format is not a CLI TOML preset.

Files are limited to 64 KiB of UTF-8 JSON. Unknown versions/keys, invalid types,
unsupported values and incompatible options are rejected before updating any
settings. Successful import uses the same update path as Reset: it cancels
pending reads/Workers and clears stale output. Invalid files leave settings and
active generation intact. Editing settings, replacing inputs, Reset, Cancel or
starting generation supersedes an in-flight settings read.

Only generation settings are saved, never plan contents, file paths, generated
diagrams, diagnostics or inventories. Module/focus selectors can contain
identifiers. Export/import does not use persistent browser storage or external
communication.

## Input summaries

Wasm `inspect_input_summary(jsonString)` and
`inspect_named_input_summaries(inputsJson)` return JSON strings with the same
schema as their Rust counterparts. They use the shared parser without selection,
semantic projection, layout or routing. The sample UI does not consume these APIs.

```js
const summary = JSON.parse(wasm_bindgen.inspect_input_summary(planJson));
const named = JSON.parse(wasm_bindgen.inspect_named_input_summaries(
  JSON.stringify([{state: 'network', json: planJson}])));
```

Each summary has `counts`, `providers` and `omitted_provider_objects`:

- `counts.resources` counts distinct parsed resource addresses, including data
  resources. `counts.objects` counts current and deposed objects separately;
  `current + deposed` and `managed + data` each equal `objects`.
- `counts.actions` contains exclusive object counts: `unchanged`, `create`,
  `update`, `delete`, `replacement`, `read`, `other`. Their sum equals `objects`.
  A create/delete replacement in either order counts once as `replacement`.
  Data mode and read action are independent dimensions. A planned object with
  no change record is `unchanged`; a change record with missing/unrecognized
  actions is `other`. Deposed objects contribute their own actions. As in the
  parser, repeated records for the same address/deposed key describe one object.
- `providers` groups objects by normalized `source` and `evidence` (`explicit`,
  `inferred`, `unknown`). Explicit means a declaration selected by the shared
  parser, not verification: resource-change provider names take precedence over
  planned-value/configuration declarations, including conflicts. Distinct sources
  on different objects remain separate. AWS and Terraform built-in type inference
  stays `inferred` even when another object explicitly declares that source.
  Unknown identities have `source: null` and `source_unavailable: true`.
  Explicit sources outside the bounded display syntax also return null/unavailable:
  at most 256 bytes, three nonempty slash-separated components of ASCII lowercase
  letters, digits, periods, underscores or hyphens, after parser normalization.
  Each row includes `objects`; this is resource evidence, not a list of unused
  provider configurations. No versions, workspace, account, environment, attributes,
  resource addresses or deposed keys are returned.

Provider rows are sorted by source (null first), then evidence, and capped at 64.
`omitted_provider_objects` counts objects in omitted groups; adding it to returned
provider object counts equals `counts.objects`. Counts are never truncated.
An empty supported plan returns zero counts and no provider rows.

Named output is `{inputs: [{state, summary}], aggregate}` in caller input order.
The aggregate sums counts across states without deduplicating equal addresses;
provider grouping uses all input evidence before truncation. Each input and the
aggregate have their own provider cap. Failures return no partial summary. Rust
`InspectionError` contains `code: Error` and optional zero-based `input_index`;
Wasm errors contain the safe `code`, static `message`, and `input_index` when row
validation/parsing identifies a row. Envelope errors have no index, and errors
about the input count have a null index. No raw parser errors are returned.

Summary limits apply to both Rust and Wasm: 32 MiB decoded UTF-8 input in total,
1–64 named inputs, 32,768 JSON values/map keys across all inputs, nesting below
64 levels, 4,096 parsed objects in total and 65,536 parsed edges per input.
The existing named-envelope bound also applies. Limit failures use
`input_too_large` or `resource_limit`; ordinary malformed/unsupported input and
state-name errors retain their existing codes.

Wasm requires the [configured imported-memory budget](browser-engine.md#per-generation-memory-selection).
It checks memory headroom before envelope decoding and each shared parse,
returning `memory_limit` when insufficient (`memory_budget_mismatch` if not
configured). Conservative parse reservation is 64 times decoded input bytes plus
16 MiB; the configured budget may reject input below the byte limit. The imported
memory maximum is the hard ceiling, and allocation traps must still be sanitized
by the caller. These synchronous APIs belong in a fresh dedicated Worker: cancel
by terminating it, and reject stale request IDs before accepting results. They do
not offer cooperative steps or cancellation callbacks. The host must bound file
and envelope sizes before passing strings into Wasm; the Wasm budget does not
cover JavaScript memory.

## Named state inputs

Enable **Use named states**, then **Add state input** for each file. Enter each
state name explicitly; filenames never supply state identity or AWS accounts.
Names follow the [native multi-plan contract](multi-plan.md): case-sensitive,
unique, 1–64 ASCII letters, digits, periods, underscores or hyphens. A single
named input also keeps its state-qualified identity. Disable named mode to return
to the existing unnamed file input; files in the inactive mode are excluded.

Rust exposes `NamedInput { state: String, json: String }`,
`generate_named(&[NamedInput], &Options)` and `inspect_named_inputs(&[NamedInput])`.
Wasm exposes `generate_named(inputsJson, optionsJson)`,
`generate_named_with_progress(inputsJson, optionsJson, callback)` and
`inspect_named_inputs(inputsJson)`. `inputsJson` is a JSON array of objects with
exactly `state` and `json` string fields. These are synchronous APIs intended for
a fresh Worker. For bounded cooperative execution, use
`Generation.named(inputsJson, optionsJson)` as described under
[resumable generation](browser-engine.md#resumable-generation); its aggregate limits are smaller.

```js
const inputs = [{state: 'network', json: networkJson},
                {state: 'application', json: applicationJson}];
const result = JSON.parse(wasm_bindgen.generate_named(JSON.stringify(inputs),
  JSON.stringify({format: 'svg', modules: ['application:module.app']})));
```

All names and the combined input size are validated before parsing any plan.
For synchronous generation and inspection, there must be 1–64 inputs; each file and the sum of decoded JSON UTF-8 bytes are
limited to 32 MiB. The UI checks file sizes before reading. Named-input envelope
bytes have an additional Wasm pre-deserialization bound of 192 MiB + 16 KiB to
allow JSON escaping; this does not increase the decoded input allowance.
`invalid_state_name`, `duplicate_state_name` and `empty_inputs` supplement the
existing safe error codes. The UI identifies missing/invalid/duplicate input rows
and failed file reads by position without exposing file contents or runtime errors.

Inspection includes a `state` on each module and resource row. Module roots stay
unselectable and show per-state direct/subtree counts; other module and focus
selectors are `STATE:ADDRESS`. Identical addresses and current/deposed objects in
different states stay independent. Counts refer to original inputs, before filters.
Generation shares native state-local parsing, semantic transformation, selection
and SVG/HTML rendering. Explicit remote-state mappings use the shared CLI resolver
as described below. Verified saved-plan provider evidence remains CLI-only. Equal names or ARNs do
not automatically create cross-state connections.

Named requests follow the [shared lifecycle](#privacy-and-lifecycle), snapshotting
active files, names and settings before reading. Adding/removing/replacing files,
renaming states or switching mode clears inventories, focus, module selectors and
searches while retaining other settings; reload either list when ready. Reset
retains chosen files/names. No partial input set is generated.

### Explicit remote-state mappings

Rust `Options.remote_state_mappings` is a `Vec<RemoteStateMapping>`, where the
public type has three required `String` fields: `consumer`, `remote`, `producer`.
The same option works with synchronous/progress generation and resumable named
jobs in Rust and both Wasm distributions. The JSON schema is:

```json
{
  "remote_state_mappings": [
    {
      "consumer": "application",
      "remote": "module.app.data.terraform_remote_state.network",
      "producer": "network"
    }
  ]
}
```

`consumer` and `producer` are exact loaded state names; `remote` is the exact
consumer-local data-source address, without a state prefix or `.outputs` suffix.
Indexed module/resource selectors are preserved verbatim. This is equivalent to
CLI `--remote-state application:module.app.data.terraform_remote_state.network=network`.
No mapping is inferred from names, filenames, literal IDs, ARNs or backend values.
An omitted/empty array preserves existing callers; nonempty mappings on a
single unnamed input return `invalid_options`. Inspection does not take mappings.

Validation runs against original inputs before filtering. Unknown fields, missing
fields, nulls and non-string fields return `invalid_options` during JSON decoding.
Invalid names, empty/control-bearing addresses, missing or non-unique current
data sources, wrong types/modes and non-Terraform providers return
`invalid_remote_state_mapping`. Missing consumer/producer states return
`unknown_remote_state_mapping`. Conflicting producers for the same consumer and
remote address return `ambiguous_remote_state_mapping`; identical duplicates
are idempotent. Errors contain fixed explanations and never echo supplied values.

Valid mappings reuse native output-provenance resolution, state-qualified identity,
provider checks, current/deposed handling and selection/context closure. Missing
or incomplete producer outputs emit no guessed edges. When mappings are supplied,
`Generated.diagnostics` includes the resolver's deduplicated fixed failure
descriptions, including unmapped references; it excludes expressions, output
values, credentials and input excerpts. Filtered targets follow native selection
rules; mappings never bypass filters. SVG/HTML bytes match the CLI for identical
inputs, mappings and options.

There are at most 256 mappings, each remote address is at most 4,096 UTF-8 bytes,
and all mapping fields share the 64 KiB decoded option-string allowance with
module, spatial-type and focus selections. Every Wasm generation entry point
also bounds the serialized options envelope to 64 KiB before JSON decoding.
Limit violations return `resource_limit`; input/envelope and aggregate resumable
budgets remain independent. The host must bound strings before transferring them
into Wasm, because binding argument copies precede Rust validation.

## Privacy and lifecycle

The UI reports real `parsing`, `selection`, `placement`, `routing` and `output`
boundaries; routing includes refinement. Stages are neither percentages nor time
estimates, and only a successful result means completion. Monotonic elapsed time
starts before file reads and stops on completion/failure/cancel. Screen readers
announce only stage changes; inspection shares a status without generation progress.

`generate_with_progress(json, options, callback)` shares synchronous `generate`
limits/pipeline and sends only those fixed names; callback exceptions do not alter
generation. The sample Worker suppresses repeats and binds notifications to the
current request. Progress/time contains no plan data and is not persisted.

Startup fetches static assets without credentials. After Ready, the compiled
module and Worker source stay in memory: inspection, generation, preview, download
and retry work offline while the page stays open. Reload fetches assets again;
the sample has no service worker or persistent offline cache.

Input/output/diagnostics are never uploaded or automatically stored in localStorage,
sessionStorage or IndexedDB; downloads are explicit. Each request snapshots settings
before reading and uses a fresh Worker, terminated on completion, failure or cancel.
Settings/file edits, Reset, Cancel and retry invalidate pending reads, callbacks,
notifications and timer; prior Blob URLs are revoked. Edits remain visible for
the next Generate, and failures retain settings for correction. Inventory retention
and selector reset rules are in [UI settings](#sample-ui-settings).

Preview is an opaque-origin sandboxed iframe allowing viewer scripts but no
same-origin access, forms, popups or top navigation. Its CSP blocks connections
and external content without changing downloads. The renderer escapes inputs,
status uses `textContent`, and generated diagrams never enter the host DOM.
Host CSP allows inline scripts for inherited Blob/viewer JavaScript; preview CSP
and the opaque sandbox still restrict their capabilities.

Plan JSON may contain secrets. By default, the generated diagram still contains resource
identifiers, and SVG may show validated route destination constants; HTML omits
those constants. See [route display](routes.md) and [provider evidence privacy](provider-evidence.md#privacy-and-validation).
Keeping generation local does not make the explicit download anonymous.
Use the shared API option `anonymize: true` for pseudonymized SVG/HTML, including
named and resumable requests. It withholds free text and original selection settings;
source JSON is unchanged and topology remains visible. See the [export contract](anonymization.md).

## Limits and verification

The library/file picker limits input to 32 MiB UTF-8, not total memory or duration.
Trees, graph expansion, search, strings/copies and preview need additional memory;
dense plans can exhaust Wasm/browser memory before a recoverable error. Cancel long
work, reduce input or use CLI selection. A fresh Worker drops prior high-water
memory, without guaranteeing immediate OS reclamation. Measurements report linear
memory capacity, not browser RSS or JavaScript heap.

検証コマンド・coverage・計測条件は [開発者向け検証](browser-development.md#verification) を参照してください。

## Architecture comparison

In the sample UI, choose one plan or state as Before and open **Compare two plans**
to choose After. The comparison starts anonymized and ignores diagram settings.
**Compare plans** previews and downloads an offline HTML comparison with
synchronized scrolling and zoom. The Worker calls `compare_html` with the same
arguments and limits as `compare_plans` and returns HTML instead of JSON.

`wasm_bindgen.compare_plans(beforeJson, afterJson, anonymize)` returns the same
schema-version-1 JSON report as `planorama diff BEFORE AFTER`. Each side is one
Plan. Rust callers use `planorama::compare_plans` and receive a JSON value.
Resources distinguish added, removed, changed and unknown identity matches;
relationships include containment. Remote-state evidence that cannot be resolved
makes comparison unavailable rather than reporting no changes.

Anonymization runs after matching and assigns comparison-local numeric identities
across both snapshots, including relationship endpoints. Attributes are omitted;
errors use static messages. Browser comparison accepts at most 2 MiB per input,
32,768 JSON values/keys across both inputs, depth 64, 256 nodes and 1,024
references per side, and 4 MiB of output. Limits throw `resource_limit`; imported
memory checks use the existing memory error codes. Run synchronous comparisons
in a disposable Worker; terminate that Worker to cancel.
