# Offline pipeline benchmarks

## CLI stage timings

Add `--timings` to a normal SVG or HTML invocation to report timings on stderr.
It works with stdin, named states, filtering, provider evidence and existing
diagnostics. Diagram bytes are unchanged. No timing report is collected unless
enabled: disabled spans perform only the collector check, without clock reads,
report allocations or additional graph traversal. There is no JSON destination.
Successful generation emits the report after output I/O; failed runs keep their
existing error and exit status without emitting a partial timing report. A timing
report write failure is returned as an I/O error.

Each row has a sequential `id`, a `parent` row ID (`0` means top level), a stage,
`inclusive_ms`, `exclusive_ms` and numeric workload counters. Rows follow start
order. Repeated input, parse, semantic and layout rows give per-state costs in
sorted state-ID order; projection may remove states before layout. Report rows
never include state names, resource addresses, input paths or plan values.
Provider evidence may invoke parsing internally; these rows belong to the
provider row rather than representing additional states.

| Stage | Measured work and counters |
| --- | --- |
| `input_io` | Reading each JSON input, including waiting for stdin |
| `provider_evidence` | Optional saved-plan loading, Terraform subprocess and evidence validation; an absent evidence source is a cheap no-op |
| `terraform_parse_resolve` | JSON decoding and Terraform reference resolution; input bytes |
| `cross_state_resolution` | Named-state relationship resolution; states |
| `semantic_transform` | Architecture lowering for each state; input resources and reference edges |
| `selection_projection` | Filtering and view projection; input nodes/edges or states |
| `layout_routing` | Placement, routing and spacing refinement for each retained state; selected nodes/edges |
| `placement`, `routing`, `routing_spacing` | Initial containment/placement, route search (including any replacement placement), and final spacing/refinement inside layout |
| `cross_state_routing` | Each cross-state endpoint-to-margin route; obstacles |
| `composition_serialization` | SVG composition and optional HTML metadata/viewer serialization; named-state count |
| `output_io` | Diagram and optional layout-report writes, including their status messages; diagram bytes |

Layout includes its child stages.
Named-state layout and cross-state routing occur inside composition: subtract
their durations to obtain composition's exclusive time. Inclusive rows must not
be summed. Exclusive rows are disjoint, but their sum is not the wall-clock total:
`total_ms` starts after argument parsing and generation-config resolution and ends after output I/O, includes
validation, diagnostic work, intermediate destruction and instrumentation, and
excludes timing-report formatting/writing and subsequent cleanup. Diagnostic
scene construction is charged to composition. Output I/O measures writes, not
durable storage synchronization. No extra routing passes or benchmark loops run.

Build once, then measure representative committed inputs directly:

```sh
docker compose exec -T dev cargo build --release --locked --bin planorama
docker compose exec -T dev target/release/planorama examples/plan.json --timings -o /tmp/small.svg
docker compose exec -T dev target/release/planorama examples/terraform-large/plan.json --timings --format html -o /tmp/large.html
docker compose exec -T dev target/release/planorama \
  --state application-a=examples/multi-account/application-a.json \
  --state application-b=examples/multi-account/application-b.json \
  --state shared-services=examples/multi-account/shared-services.json \
  --remote-state application-a:module.application.data.terraform_remote_state.shared=shared-services \
  --remote-state application-b:module.application.data.terraform_remote_state.shared=shared-services \
  --remote-state application-b:data.terraform_remote_state.peer=application-a \
  --timings -o /tmp/multi.svg
```

Use `--format html` to compare the named-state viewer. Keep input hashes, revision,
compiler, machine, output destination, diagnostic options and cache conditions
with results. Run on an otherwise idle machine; repeat manually if a distribution
is needed. These observations do not guarantee performance, and CI checks report
structure and byte equality rather than timing thresholds.

## Controlled routing memory comparisons

On Linux, build the two native release binaries first. Use the same synthetic
input and an even number of rounds. Each listed CPU runs one worker, pinned
with `taskset`. Choose CPUs allowed by the current affinity mask. Run without
unrelated builds. Use one CPU for the serial control.

```sh
input=examples/terraform-large/plan.json
node scripts/routing-memory.cjs "$input" "$before" "$after" 6 0,2
node scripts/routing-memory.cjs "$input" "$after" "$after" 6 0
node scripts/routing-memory.cjs "$input" "$after" "$after" 6 0,2
```

Set `before` and `after` to the executable paths. Each worker runs all
conditions once per round. Order rotates by worker and reverses on alternate
rounds. Identical resolved executable paths select a fresh-output control
and four single changes (copy the executable, prepopulate the output, extend
its name, or pad the environment). The driver excludes warmups and requires
byte-identical SVGs throughout. Use only trusted binaries and local synthetic
plans. Temporary diagrams are private to a run. Publish only the aggregate JSON.

GNU time reports peak RSS in KiB and wall and CPU times at centisecond
resolution. Routing and spacing durations come from `--timings`. Their peak
fields are process high-water marks at phase end, not phase-local usage.
At approximately 8 ms intervals the driver reads the renderer's Linux
`smaps_rollup`. The highest sampled RSS per process supplies a paired
anonymous and non-anonymous observation in KiB. Non-anonymous RSS can
include shared pages. These samples cannot measure live allocations or
allocator fragmentation. Sampling can miss short runs and spikes. Check
`n` on each metric and treat null as missing. Compare CPU time and
variability as well as medians before changing the search implementation.

## Native and Wasm profiles

Build the native binary without default features and the Wasm bindings to compare
service-name rendering using the same committed inputs. Run from the repository
root in the development environment:

```sh
cargo build --locked --release --no-default-features --bin planorama
PLANORAMA_WASM_PROFILE=1 sh scripts/build-wasm-bindings.sh output/wasm-profile
node scripts/profile-pipeline.cjs native target/release/planorama typical svg
node scripts/profile-pipeline.cjs wasm output/wasm-profile typical svg
```

Choose `typical`, `dense`, `multi-state` or `multi-account` and `svg` or `html`.
Run each sample in a fresh process. JSON includes input hashes, engine, format,
Node version and architecture. Record the repository revision, compiler and machine
with comparisons. Both engines discard the diagram after measurement.

On Linux, native timing rows also report inclusive CPU milliseconds for the
calling thread from `/proc/thread-self/schedstat` and process peak resident KiB
through the end of each span from `VmHWM`, when available. The scheduler counter
can be coarse for short spans. The opt-in Wasm profile build records nested
spans for the same parser, semantic transform, placement and routing operations.
Load it with the profiling driver, which supplies the span callback. Standard
distributions omit that instrumentation. Both builds measure elapsed and Node process CPU between
existing progress callbacks. Selection includes semantic transformation, and
output includes final transfer/serialization and any named-state gutter routing.
Linear memory bytes are allocated Wasm capacity. Peak resident KiB includes
the Node runtime and compilation. Both memory measures are cumulative high-water
marks, so do not sum them or attribute a previous peak to a later stage.
Native totals include input and output I/O. Wasm totals start after bindings
initialization and file reads. Use repeated samples for performance decisions.

## Synthetic benchmark harness

Run `docker compose exec -T dev cargo test --release --locked benchmarks::pipeline -- --ignored --nocapture`
from the repository root. No Terraform, credentials, network or benchmark library
is required after dependencies have been fetched. Normal tests skip measurements.

The deterministic v1 generator creates 100, 500 and 1000 resources, in VPC/subnet
groups of 20. Sparse cases contain containment references. Dense cases also
reference up to four preceding instances within each group, exercising routing
without introducing random inputs. These are bounded-degree architecture graphs,
not an all-to-all worst case. Groups do not communicate across VPCs.

Pass `-e PLANORAMA_BENCH_SIZES=100,500 -e PLANORAMA_BENCH_REPEATS=3` to
`docker compose exec` to select scales and repeats. Run in release mode on an idle machine and
compare medians with identical compiler, hardware, power settings and input hashes.

Output includes generator version, revision/dirty state, compiler, OS, architecture,
available parallelism, graph/input/SVG sizes and a deterministic input fingerprint.
CSV rows separate parsing, semantics, layout/routing, SVG rendering and total
wall-clock milliseconds. Total excludes generation, warmup, reporting and object
destruction. A small untimed warmup precedes measurements. There are no timing
assertions in CI; machine-dependent thresholds would be flaky.

The separate [combined multi-account example](../examples/multi-account/README.md)
measures 250 inputs across three states, with cross-region/state paths and
large annotation indexes. Run its opt-in `benchmarks::multi_account::baseline`
test in release mode for per-state layout time, dimensions, crossings, shared
path lengths, bends and visible-border overlap. It complements the bounded-degree
scale generator above; ordinary CI does not run its expensive measurements.

The separate [spacing calibration](ci.md#on-demand-spacing-calibration)
runs through the manual CI workflow and compares old/default/doubled refinement budgets.
It records bounded-pass work and per-edge shape without shortest-route searches.

### Semantic input reference grouping

Run `cargo test --release --locked benchmarks::semantic_input -- --ignored --nocapture`
in the prepared Docker/WSL environment to measure base-graph construction separately
from parsing and layout. The benchmark uses the same sparse/dense generator at
40, 1,000 and 5,000 resources and the Terraform large fixture. Set
`PLANORAMA_BENCH_CASE=dense-1000` to select a case and
`PLANORAMA_BENCH_REPEATS=20` to control repetitions. An untimed warmup precedes each
case. Graph fingerprints include order, labels, completeness and provenance;
compare with the same compiler/build options. Formatting fingerprints and dropping
graphs happen outside the timed interval. There are no timing assertions.

## Offline corpus replay

Use a local JSON Lines manifest of synthetic cases, one object per line with a
unique nonempty string `id` and a `plan` object. Order it once with a representative
fast sample first. The nested tiers `pr`, `main`, `nightly` and `full` take up to
75, 500, 3,000 and all rows. Run in Linux with GNU time, coreutils, util-linux
and the project Node version. No Terraform execution or network is needed.

```sh
cargo build --locked --release --bin planorama
export REPLAY_JOBS=2
node scripts/corpus-replay.cjs target/release/planorama cases.jsonl pr base.json
node scripts/corpus-replay.cjs target/release/planorama cases.jsonl pr candidate.json base.json
```

Keep the manifest private. Results include case IDs, digests, counts, viewports,
wall milliseconds and peak KiB per command, including wrapper overhead. They
exclude raw plan values. Use fresh output names. Compare the same ordered
inputs and build settings on the same host. A changed input invalidates the
comparison. Collection also writes a report if cases fail. Exit 1 means review
a failure, timeout or output change. Exit 2 means the harness failed. The
8-second timeout and 1,500,000,000-byte address-space limit apply per format.
An SVG byte change may be intentional. Check resource and edge digests, visible
address metadata and viewports first. Recovery is a separate event. Retain
reports per revision outside the checkout. Choose tiers explicitly in a trusted
runner with a local manifest and measured time budget.

The [synthetic workflow](../.github/workflows/corpus_replay.yml) runs on
manual dispatch. To enable recurring checks set the repository variable
`PLANORAMA_CORPUS_REPLAY` to `enabled`. It selects the PR tier for relevant
changes, main on pushes to main, nightly on Monday through Saturday and full
on Sunday at 17:17 UTC. Leave the variable unset to avoid automatic runner
costs. The workflow generates seven-node directed acyclic graphs using distinct
reference masks. It checks expected resource, edge and SVG metadata counts and
retains the report for 14 days. It never downloads public configurations.
Use the separate manifest and baseline comparison above for other providers
or changes to individual edges and drawings.

### Reducing a slow routing case

Select all SVG timeouts from an existing replay report for a repeatable
comparison. The selector checks ordered IDs and input digests for the same
tier. It creates a private directory with a replay manifest and one numbered
plan per timeout in the same order. Keep these raw synthetic inputs local.

```sh
node scripts/corpus-replay.cjs --svg-timeouts cases.jsonl base.json slow
node scripts/corpus-replay.cjs target/release/planorama slow/cases.jsonl full retry.json
node scripts/reduce-routing.cjs target/release/planorama slow/1.json smaller.json 1000 24
```

Alternatively, extract the plan object from one local corpus row. Use a flat synthetic plan
with matching managed creates and reference lists only. For example, to
retain at least one second of combined routing and spacing time, run

```sh
node scripts/reduce-routing.cjs target/release/planorama plan.json reduced.json 1000 24
```

The reducer deletes groups of resources and references to those addresses.
It checks successful SVG renders with `--timings` and repeats the final
measurement before creating a new file. A timeout cannot qualify as a
successful render. Each invocation has a 35-second deadline. The trial
budget (1 to 128) excludes the initial and final runs. The smaller input
retains original values and may have different edges. Compare multiple
runs under the same load before attributing a speedup to a code change.
