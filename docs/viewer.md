# Local HTML viewer

Use `--format html` to generate one file containing the SVG, resource index,
styles and JavaScript. Open it directly in a browser with JavaScript enabled;
no server, network, remote assets or runtime installation is required.

```sh
planorama plan.json --format html -o diagram.html
planorama plan.json --changed-only --format html -o changes.html
planorama --state app=app.json --state network=network.json --format html -o architecture.html
planorama plan.json --format html -o - > diagram.html
```

The default remains SVG and `diagram.svg`. HTML defaults to `diagram.html`;
`-o` sets the destination, not the format. Existing address formatting, focus,
changed-only and module selection, remote-state mappings and diagnostics work in both modes.
Both formats omit the relationship legend and its reserved space by default.
Use `--no-omit-relationship-legend` to show the full card or
`--hide-relationship-legend` alone for action colors only. Fit and export use
the resulting diagram bounds. Relationship navigation remains available.
Logical Resources rows show the same per-resource deployment-scope labels in both
formats; see [scope evidence and limitations](aws.md#deployment-scopes).

Use `--coverage-report PATH` for a separate Markdown report of input/selected/
excluded resources and unknown scope counts. SVG and HTML share the same
[coverage accounting](coverage.md); the diagram reserves no summary space.

The action buttons above **Change review** count visible resources. Select a
count to outline matches on the diagram and open their list. Press it again
or use **Clear selection** to remove the outlines. Empty actions are omitted.
The counts respect collapsed groups and logical filters. The search facets
only narrow the search results.

The theme menu follows the system appearance by default. Choose **Light**
or **Dark** to override it for this page. The theme does not change exported
SVG files. In diagrams with at least 40 resources, the overview emphasizes
boundaries. Intermediate zoom shows service and instance labels, with full
addresses, references and placement details restored at higher zoom.
Selection, keyboard focus and action highlights reveal additional detail.

Select an
action or review category and choose a resource to reveal it. Review categories
overlap and highlight RDS instance or cluster replacements, S3 bucket deletions,
IAM policy actions and reported drift. These are prompts for inspection.
Unresolved references count distinct visible resources in the embedded sample
from `--html-semantic-diagnostics`. Missing diagnostics are shown as unavailable.
Boundary or module folding and logical action filtering refresh counts. Search terms do not.

**Browse groups** opens a compact card view for visible resources. Choose module,
account / region, service, resource type or resource instances. State boundaries
remain separate. Instance grouping removes only a final count or for_each key.
When a service label is unavailable its type is used. Unknown scopes are labeled.
Expand a group and select a member to return to the diagram. Escape closes the
group view. Opening it again reflects folded groups and logical action filters.
Search facets only affect the search list. The SVG layout and exports stay intact.

Select a **Boundary or module** and choose **Collapse VPC**, **Collapse group**
or **Collapse module**. Boundaries include descendants. Module groups use the
exact module instance in one state. Switching between the two kinds of folding
restores the previous kind. Links across a folded group show their relationship
kind and count. Expand a group or use **Expand all** to restore the original
resources, relationship numbers and routes.

The maintained [combined AWS viewer](../examples/multi-account/diagram.html)
exercises 250 input instances, repeated addresses in three states, region
backgrounds and remote logical/spatial references. Its [generation and review
commands](../examples/multi-account/README.md) use the same inputs as its SVG.

Search matches the complete native and qualified address, architecture identity,
module, state, resource type, provider source, managed/data mode and deposed key. Space-separated
terms must all match. Results retain full addresses and state/mode distinctions.
Action, State and Resource type / provider source each offer a single optional
filter. All filters and text terms combine with AND; defaults include everything
in the generated searchable index. Actions are Create, Update, Delete, Replace,
Read, Unchanged and Other; import, moved and drift are separate metadata, not
actions. Unknown provider sources are labeled explicitly. Search results have no
display-count limit: the count reports all matches against the generated index.
Search facets only narrow the result list, leaving diagram geometry, coverage counts
and existing selection intact. A missing result does not mean a resource was
removed from Terraform or the diagram. **Reset search and filters** clears all
text and facets and focuses search; Clear selection/Escape retains them. Facet
changes reset transient impact and diagnostic overlays like text search does.
Selecting a result or diagram resource reveals its individual stable target,
including nested logical-resource rows, embedded Route cards and generic member cards.
Lowered association resources use their visible Relationship Resources entry;
their selection identifies the original relationship endpoints and paths.

Click a relationship number in the diagram or index, or focus it with Tab and
press Enter or Space, to select that exact relationship. Its paths, both endpoint
resources, matching badges and index entry are emphasized together. The selection
panel provides buttons to navigate to each endpoint. Selection uses the indexed
relationship identity, preserving parallel relationships, deposed identities and equal numbers in different states.
Offscreen endpoints of a selected relationship have directional buttons at the diagram edges. Activate a button to select and reveal its resource.
Address search continues to select resources.

Selection details separate incoming and outgoing rendered edges, undirected
relationships, Uses/reference targets, inverse references and Logical Component
membership. Links navigate only to targets present in the generated diagram.
Unavailable and unresolved reference rows remain explanatory text. References
and membership never become routed edges. Selection outlines resources and
emphasizes existing paths without changing direction, action color, markers,
line patterns, bundles or routing. Clear selection restores their normal styling.

| Operation | Controls |
| --- | --- |
| Search | Type text and optionally select action/state/type filters; Enter in search selects the first result |
| Reset search | Reset search and filters clears text and all three facets |
| Logical action filters | Expand Logical Resources action filters; Tab to a card's checkbox and Space to toggle; Show all logical actions restores rows |
| Results | Arrow Down enters results; Up/Down and Home/End navigate; Enter selects |
| Resource links | Tab to a resource or link, then Enter; clicking also selects |
| Relationship numbers | Click, or Tab then Enter/Space; endpoint buttons navigate to resources |
| Copy address | Copy Terraform address in selection details; Tab then Enter also works |
| Selection history | Back/Forward buttons; Tab then Enter also works |
| Clear selection | Escape or Clear selection |
| Pan | Drag or scroll; arrow keys while the diagram has focus |
| Zoom | +/− buttons, +/− keys in the diagram, or Ctrl/Command+scroll |
| Fit entire view | Fit to view or F while the diagram has focus |
| Jump to section | Choose Diagram section, then Go to section; Tab and Enter also work |
| Overview map | Expand Overview map; click or drag to move; focus the map for arrow keys, +/− and F; Escape closes it and returns focus to its summary |
| Export visible area | Export viewport SVG; Tab then Enter also works |

Diagram section lists the nonempty Architecture, Logical Resources, Logical
Components and Relationship Resources areas actually present in the generated
view. Repeated sections include their state name. Go to section fits the measured
area using its final state translation and current viewport size, clears selection
and transient overlays, and retains selection history without adding an entry.
It focuses the diagram for keyboard pan/zoom. Excluded content is never restored.
The controls remain outside SVG exports and use no storage or network access.

The **Overview map** shows simplified scope/card outlines and a blue frame for
the current viewBox. It follows pan, zoom, Fit, resource/section navigation and
selection history, including translated named states. Clicking or dragging
centers the view at that location without changing zoom or selection. It starts
collapsed on screens at most 700 pixels wide and stays in the scrollable sidebar,
separate from the diagram. Opening it again uses the current view.

The map uses only existing SVG rectangles and their final transforms. At most
256 outlines are sampled evenly in document order; the caption reports omissions.
Labels, individual logical rows and relationship paths are omitted, so this is
an orientation aid, not an inventory or relationship diagram. HTML action filters
refresh the overview from the remaining geometry; search filters only affect
search results. CLI-excluded resources cannot appear. Pan/zoom updates only the
frame, without copying the detailed SVG or rebuilding outlines. Resize retains
the same diagram coordinates. The map adds no plan data, attributes, network or
stored preferences and is absent from both SVG export modes.

**Export viewport SVG** downloads a standalone `planorama-viewport.svg` using the
current viewBox. The file intentionally crops content outside that viewport;
it retains the generated layout, nested state offsets, definitions, service labels, action
colors and font fallback lists. Font availability can vary between computers.
Selection, impact and routing diagnostic overlays are omitted from the clone;
the live selection and viewport remain unchanged. Internal links remain active
only when their destination exists in the exported document. Unavailable links
become inert with an explanatory title. No HTML index, JavaScript, original plan
or additional attribute values are included. Download failures are announced beside
the control; if the browser silently blocks saving, check its download permissions.

Select a resource and choose **Export selected neighborhood SVG** for an extract.
Depth is 0–3 (default 1). Traversal follows generated relationships in either
direction, including directed/undirected associations, inferred connections and
other recorded line kinds. It preserves their original directions, styles and
structured provenance; this is not runtime impact exploration. A provenance
resource also seeds its represented endpoints. Containment does not consume hops:
required ancestors, embedded owners, relationship sources and complete numbered
entries are added as context. These can extend beyond the requested depth.

Only resources in the effective generated view are eligible. Missing neighbors
are counted but never recreated. Traversal examines at most 10,000 indexed
relationships and 2,000 adjacency entries, retaining at most 200 resources and
400 relationships. Truncation is explicit. If required context or faithful
presentation exceeds 200 resources, 400 paths/entries or 100,000 SVG elements,
export is cancelled visibly rather than saving an incomplete representation.

A linked list below the extract counts recorded relationships that continue to visible resources outside it. Counts use the completed selection including context. Truncated exports omit counts.

The extract preserves resource coordinates, path geometry, nested state offsets,
clipping and retained annotation frames. It removes unrelated resource rows,
cards, paths and mask occluders, without repacking. Empty space can remain inside
retained frames; the crop encloses retained content with 24px padding and a scope
caption. The caption and SVG metadata report unique retained resources, additional
context/provenance and rendered path counts. Logical action counts reflect retained
rows. Original whole-plan counts are omitted. Links to removed destinations become
inert explanations. The live diagram, selection and viewport remain unchanged.

Back/Forward restores earlier selections and their viewport positions. History
holds up to 100 selections in memory, distinguishing state-qualified resources,
current/deposed instances, relationship entries and provenance resources. Leaving
a selection saves its latest pan/zoom position; pan/zoom alone and repeated
selection of the same target do not add entries. A new selection after Back
discards the forward branch. Missing targets are skipped safely and never rebuilt.
Restoration resets impact and diagnostic overlays through normal selection and
focuses the restored target. Clear selection/Escape empties history; search edits,
facets, Reset search and Fit retain it. Reloading the file starts fresh. These
controls use no browser-history shortcuts, storage, URL state or network access.

Selection details offer the native Terraform address, independent of address-format
settings, with managed/data, current/deposed and state shown separately. Relationship
details distinguish verified provenance resources from endpoint resources. Copy runs
only on request and prefers the secure-context Clipboard API. If unavailable or
denied, the address is selected for manual Ctrl+C/Command+C copying; success is
announced only after the clipboard write completes. No attributes or plan body are
copied, and no clipboard reading, network access or storage is used.

The viewer consumes only selected view identities and rendered metadata. It does
not embed or reparse the input plan. The index explicitly lists identity fields;
arbitrary attribute values are not added to it or to scripts. SVG/HTML may show
allowlisted Organizations policy-type labels. HTML also omits Route
destination constants from diagram text, titles and metadata; standalone SVG
retains its existing destination display. Graph selection and routed geometry
remain unchanged.
JSON escapes HTML delimiters, and dynamic UI text uses DOM text nodes rather than
executable markup. CLI-filtered resources do not become searchable. Existing
unavailable-reference descriptions can still identify a target outside the view.
The viewer provides no editing or saved viewer-state persistence. Neighborhood
export filters a copy; the live diagram remains unchanged.

## Saved views

**Save view** stores the current viewport, folded groups, search selectors and
logical action filters in this browser. **Restore view** applies them explicitly.
**Reset view** expands the diagram, fits it, clears filters and removes that
diagram’s saved settings. Search text and selections are cleared on restore.
Storage is keyed by a SHA-256 fingerprint of the diagram and resource metadata.
Only coordinates, option indices and flags are saved. Browser privacy settings
or the origin of a local file can prevent persistence. Viewing works without it.

Independent resource bands use multiple columns from eight standard cards,
accounting for card height and column width. Connected diagrams retain their ranks.

## Changed attribute paths

Each selected resource's keyboard-operable **Changed attribute paths** disclosure
lists paths only. Shared parsing compares supplied `before` and `after` metadata;
values and raw expressions are discarded. CLI, native and Wasm HTML use the same
analysis. Only resources retained by generation-time selection receive metadata,
including embedded cards and relationship provenance resources. State, mode and
current/deposed identity remain separate; moves and imports keep current identity.

Paths use `$["attribute"][0]` notation. Scalar/type changes, added/removed members
and nested leaves are reported. Collections use positional indices, with no
semantic matching of set elements; insertions or reordering may report many paths.
Empty objects/arrays and whole-value type changes may report an enclosing path.
Unknown after values are listed separately as indeterminate, never definite changes.
Any child subtree containing a sensitive marker is omitted before its keys are
retained. The panel discloses these omissions. Missing before/after metadata is
unavailable, distinct from an explicit empty change list. This analysis is not a
complete explanation of provider behavior or a value comparison UI.

Replacement-trigger paths are shown separately and are not the full change list.
Per resource, all three lists share 128 paths and an 8 KiB serialized-byte ceiling
(conservative escaping allowance); traversal stops after 100,000 visited values.
HTML has a 256 KiB aggregate path-metadata budget; small omission flags remain
outside that budget. Limits are disclosed as truncation and never as no changes.
HTML-safe JSON and text-node insertion protect hostile path text. SVG, diagnostics
and SVG/PNG exports do not acquire this new metadata or before/after values.

## Generation information

The collapsed **Generation information** panel reports the producing Planorama
package version, engine source revision and effective generation settings.
Revision is a full Git commit SHA, suffixed with `-dirty` for modified or untracked
files; unavailable provenance is null. See [build acquisition rules](../CONTRIBUTING.md#build-provenance).
A selected view cannot establish that
omitted resources are absent from Terraform; a full view describes only the supplied inputs.

The shared version-1 `viewer-generation` JSON contract contains `generator`,
`selected_view`, `settings` and `setting_origins`. CLI, native shared generation,
resumable browser/Wasm generation and named inputs use the same allowlist:
changed-only, module selection, focus and effective depth (default 1 when focused),
spatial type overrides, address format, service-label mode, effective relationship
legend mode (omitted takes precedence), both HTML diagnostic flags, represented
state names and explicit remote-state mappings. Focus depth is null when disabled.
Options consumed through existing APIs do not retain explicit/default origin;
`setting_origins` is null. “Matches default” compares effective values and never
claims that an option was omitted. Lower-level rendering without generation
provenance emits null metadata and the panel explains that settings are unavailable.

The metadata excludes plan bodies, attributes, expressions, provider configuration,
input/output/config paths, raw commands, timestamps, timing/debug reports and
memory budgets. Provider-evidence acquisition details are not recorded; existing
resource scope and diagnostic evidence remain the source for those facts.
Selectors, state names and remote-state addresses can contain identifying text.
JSON escapes HTML delimiters; the panel inserts text nodes, stays outside diagram
SVG exports and uses no network, storage or telemetry. It does not restore inputs
or settings. Changing provenance does not change graph semantics or selection.

## Routing hotspots

Routing hotspots describe final geometry. They are independent of the semantic
findings described below and can be enabled alongside them.

Generate with `--format html --html-diagnostics` to include optional final-layout
diagnostics for the effective view. **Show routing hotspots** displays a compact
list and unfilled regions; selecting a finding reveals its region. Expand a path
identity to inspect its state, provenance and representative segment, or navigate
to an available endpoint. Clear/Escape and resource or relationship selection
reset the overlay. The overlay ignores pointer events and leaves paths and
numbered terminals clickable; static SVG output is unchanged.

Independent overlaps and below-minimum border clearance are violations;
crossings, sustained parallel proximity and preferred clearance are advisory.
Regions use the report's whole-diagram coordinates, including named-state offsets
and cross-state gutters. Region dimensions and available minimum visible gaps are
shown without running a second geometry analysis in JavaScript.

The version-1 HTML bridge retains at most 200 groups. Findings with the same kind,
severity and complete path/provenance identities whose origins share a 32px cell
are grouped, with counts, combined bounds and minimum visible gap preserved.
Segments are representative samples within grouped regions. Omitted findings and
incomplete analysis are reported explicitly; a zero count is not proof of perfect
routing. Without the flag, diagnostics are unavailable and the viewer still works.
See [diagnostic approximations and limits](layout-diagnostics.md).

## Semantic diagnostics

The [browser generator](browser.md) exposes **Semantic findings** and **Routing
hotspots** for HTML output. Its `html_semantic_diagnostics` and `html_diagnostics`
options use these same panels, limits and selected-resource navigation, with both
disabled by default.

Generate with `--format html --html-semantic-diagnostics` to embed selected-view
semantic findings. Without the flag, no semantic record payload is included.
`--diagnostics` continues to write its existing stderr output independently.

```sh
planorama plan.json --format html --html-semantic-diagnostics -o diagnostics.html
planorama --state app=app.json --state network=network.json --format html --html-semantic-diagnostics -o diagnostics.html
```

**Show semantic diagnostics** opens an offline search and reason-category filter.
Rows show the full state, address, managed/data mode, current/deposed identity,
stable reason code, explanation and attribute path when available. Buttons select
existing spatial cards, logical rows, embedded Routes or lowered relationship
provenance. Missing navigation targets remain explanatory text. Selection never
restores CLI-excluded resources or fabricates semantic relationships.

Embedding retains at most 1,000 complete records within a 256 KiB escaped JSON
budget, including envelope space. Oversized records are omitted whole, preserving
full identifiers on retained records. Ordering is state, source identity,
attribute and reason. The panel renders at most 100 matching embedded records;
search/filter can narrow the result. Embedded omissions and list-limit omissions
are reported separately. Counts refer to findings, not unique affected resources.

Analysis covers supported state-local rules only; cross-state mapping diagnostics
remain on stderr. Input completeness, unavailable collection, zero findings,
unassociated input findings and truncation remain distinct. Unknown scope is
informational. Only safe identifiers and explanations are embedded, never values,
provider settings, raw expressions or the plan. See [coverage accounting](coverage.md).

Controls support Tab, Enter and native select/search keyboard operation. Selecting
a finding focuses its resource; Clear selection, Escape and resource search close
the panel through the shared viewer lifecycle. Escaping the panel returns focus
to its toggle. Routing hotspots and semantic diagnostics use separate panels.

## Conservative impact exploration

Select a resource and use **Explore impact** to list *potentially related
resources* within 1, 2 or 3 hops (default 2). Ordinary one-hop selection remains
the default until that action is used. Resource rows and discovery paths show
change actions, state-qualified identities, recorded relationship direction and
provenance. Unchanged resources can be explored as context; changed resources
retain their existing action colors. Dashed outlines mark direct results and dotted outlines mark additional hops.
Purple marks upstream dependencies, teal marks downstream dependents and amber
marks resources reachable in both directions along dependency paths within the
chosen depth. Gray marks paths that require a direction change or an association.
The result list names each category. Labels reflect the traversed dependencies,
while the discovery path shows the first route found.

Verified dependency arrows run from dependencies to dependents. **Upstream
dependencies** follows incoming arrows; **Downstream dependents** follows outgoing
arrows; **Both** follows either. The optional association checkbox includes only
provenance-backed AWS associations. Directed associations follow their recorded
arrow in the selected direction; undirected associations can be followed in either
direction. These are labeled separately and never asserted to be deployment
dependencies. Inferred connections, containment, unknown semantics, component
membership and unresolved references do not propagate exploration. The panel gives
up to 50 examples of excluded associations or inferred/unknown relationships.

Traversal reads the selected view's structured relationship metadata, including
cross-state relationships; it does not infer relationships from visual proximity,
names, ARNs or attribute values. Equal addresses in different states and deposed
objects retain separate identities. A relationship provenance resource is not
silently converted into an endpoint: its selection details provide endpoint
navigation to start exploration there.

Deterministic breadth-first discovery preserves parallel relationship provenance,
stops revisiting cycles, and shows one discovery path per resource plus a list of
traversed relationships. The graph indexes at most 10,000 relationship records;
each exploration visits at most 200 nodes including its origin, 400 relationships
and 2,000 adjacency entries. Hitting a limit is disclosed. Missing targets are
labeled unavailable and cannot extend a path; CLI-filtered nodes are not restored.
The view cannot prove that an unlisted resource is absent from Terraform.

Search edits, resource/relationship navigation, Clear/Escape and changing exploration
controls reset the impact display. Pan and zoom retain it. All controls work with
the keyboard. This is neither an apply-order prediction nor a runtime blast-radius,
reachability or guaranteed-effect model; the static SVG is unchanged.

Logical-resource type cards show all nonempty action sections with colored borders
and explicit counts, equally in offline SVG and HTML. Identity, Policy and Controller have
visible explanations in the card heading. See the synthetic
[all-action example](../examples/logical-actions.svg).

**Logical Resources action filters** offers keyboard-operable checkboxes for each
provider/type/mode card in each state. Create, Update, Delete, Replace, Read,
Unchanged and Other start enabled; actions absent from a card are disabled.
Import, moved and drift remain separate metadata. Counts show visible rows and
the original generated total. Empty cards retain their heading and controls;
**Show all logical actions** restores generated rows, never CLI-excluded resources.

Filtering compacts action sections, cards, annotation sections and the canvas.
Search omits hidden rows; references to them become explanatory text marked
“hidden by HTML action filters”, distinct from unavailable targets outside the
generated view. Restoring rows restores their links and search availability.
Diagram-wide action totals remain generated totals; per-card and filter status
counts report visible resources. Changes clear selection, selection history and
transient overlays, then fit the updated view. Routing hotspots are unavailable while any rows are hidden because
their measurements describe the original generated layout. Static SVG remains
complete. Search facets independently narrow results within the visible diagram.

SVG and HTML share the [relationship legend](relationships.md#legend-and-meaning),
including conditional Subscription, Event source and Event target entries and
the compact `--hide-relationship-legend` presentation.

The [representative example](../examples/viewer.html) includes logical resources,
Uses references, unresolved references, managed/data resources and component
membership. Follow [HTML regeneration](../CONTRIBUTING.md#html-の更新), separately
from the SVG writeback manifest. CLI integration tests check this HTML snapshot.
Rust CLI tests check safe serialization, target IDs, selection and unchanged SVG
content. `docker compose exec -T dev node tests/browser/viewer.cjs` runs Chromium
against local files with networking disabled, checking search, keyboard controls,
navigation, references, membership and preservation of edge geometry and styles.
The Node-only WebDriver helper uses ChromeDriver's CDP commands and performance
logs to reject attempted external HTTP(S) requests even while offline, and fails
on severe browser console errors. Conditions and protocol requests have bounded
timeouts; browser, driver and temporary files are cleaned up on failure.
Run `docker compose exec -T dev node --test tests/browser/webdriver.test.cjs`
to verify the monitor's failure paths and cleanup.
Build the CLI with `cargo build --locked` in the same container first.

With 40 or more resources, the HTML viewer keeps scope and container names visible at overview scale. Zoom in to reveal resource addresses and relationship numbers, then type and module details. Selected and keyboard-focused cards retain their labels. SVG exports include all labels.

## Trace a relationship path

Select a resource and choose **Use selection as start**. Select a destination
and choose **Trace to selection**. The ordered list follows recorded directions.
Undirected connections can be followed both ways. A dashed outline marks resources
on the path. **Export traced path SVG** downloads the displayed steps and their context with start and end labels. **Clear path** restores the usual selection highlight.

The viewer shows one shortest verified path and indicates ties found during the
search. It uses visible endpoints and reference, resource or explicit remote-state
provenance. Search stops at 12 hops, 500 discovered resources or 4,000 adjacency
checks within the bounded relationship index. A limit message indicates incomplete
coverage. These relationships describe the Terraform model.

## Viewer source modules

`src/html/viewer.js` initializes the viewer and coordinates selection/reset.
`metadata.js` owns identity and DOM indexes; `selection.js` renders details and
relationship navigation; `searching.js` owns search/results; `navigation.js` owns
the view box and pan/zoom; `highlighting.js` owns selection highlighting cleanup.
`overview.js` subscribes to navigation updates for its frame and refreshes bounded
SVG outlines only when generated geometry changes, such as HTML action filtering.
`selection-history.js` stores bounded selection/viewport history and restores it
through selection and navigation, preserving the shared overlay reset lifecycle.
`action-filtering.js` owns the annotation reflow contract. Rust exports each
annotation area's measured height and each section's packing width. Existing card
rectangles and action-section rectangles supply measured widths, heights and
origins, including wrapped text and nested references. The viewer retains these
original measurements and uses the renderer's 16px card inset, 40px section heading,
16px card gap, 20px section gap, 12px action gap and 24px area bottom margin. It translates whole
action sections without remeasuring or modifying their rows. Empty cards retain
the measured heading and 16px bottom padding. All updates derive from the original
measurements, so repeated toggles do not accumulate offsets.

The area-height delta moves its architecture group and resizes its state SVG;
cumulative deltas move subsequent states and resize the outer canvas. Cross-state
paths export `data-source-points`, the boundary between their source-side and
target-side routes. Each side moves by its state's cumulative architecture delta;
the outside gutter joins them vertically. Source endpoint circles move with their
route. State-local paths, ports, masks and resource coordinates remain together
inside the architecture group. This contract preserves routed geometry without
running a second router. Shared target lookup rejects HTML-hidden descendants;
filter updates reset overlays through the lifecycle coordinator. Viewport export
removes hidden sections, and neighborhood traversal excludes hidden resources.

`export.js` clones, cleans and validates standalone SVG downloads without changing
the live viewer.
`neighborhood.js` performs bounded traversal using the structured graph index.
`export-presentation.js` maps retained identities to resource cards, relationship
entries, containment/scope frames, annotations and masks. The generated HTML index
provides containment/ownership and scope context; SVG occluders and junctions carry
explicit resource memberships. Projection preserves geometry and validates identities
before invoking shared standalone serialization.
`lifecycle.js` registers optional feature adapters with a `reset()` method. New
overlays register there so resource/relationship selection and Clear cannot leave
stale feature state. Modules receive their dependencies explicitly and return
small interfaces; their functions remain inside the viewer's private closure.
`diagnostics.rs` reduces the final report to the bounded HTML bridge;
`diagnostics.js` consumes it and registers its reset adapter.
`semantic_diagnostics.rs` bounds selected semantic records and escaped bytes;
`semantic-diagnostics.js` handles their search, categories and source navigation
through the same reset lifecycle.
`impact-graph.js` indexes verified graph metadata and performs bounded traversal;
`impact.js` owns exploration controls, summaries and transient highlighting.
`relationship-path.js` searches for verified paths between two visible selections.

`src/html.rs` concatenates the sources in a fixed order with `include_str!` and
`concat!` at compile time, inside one inline script. Edit the source modules and
rebuild Rust; no JavaScript package installation, bundler or runtime imports are
needed. Keep initialization in the coordinator and add new sources to that list.
Run `docker compose exec -T dev node --test tests/browser/modules.cjs` for module
contracts, plus the browser and Rust CLI tests above. Regenerate maintained HTML
examples after source changes: the viewer fixture, service fixtures documented in
[AWS support](aws.md), and `scripts/render-multi-account.sh` for the combined
example. The organization deployment snapshot uses its verification test through
`scripts/update-examples.sh`. HTML snapshot comparisons verify deterministic bundling.

Organizations member Accounts can navigate to verified AWS Account frames and
back without moving infrastructure into the organization hierarchy. The account
frame is a navigation target, not a searchable Terraform resource, so it does not
change resource counts or expose a copyable synthetic Terraform address. See
[the evidence and selection contract](aws-security.md#organizations-member-account-deployment-navigation).

When embedding standalone SVGs inline, pass a distinct literal prefix such as `--svg-id-prefix before-` for each diagram. A prefix starts with an ASCII letter and may contain ASCII letters, digits, underscores and hyphens. Invalid prefixes and non-SVG output produce a CLI error. Omitting the option preserves the original IDs.
