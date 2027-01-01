const element = id => document.getElementById(id);
let assets;
let worker;
let resultUrl;
let previewUrl;
let serial = 0;
let elapsedTimer;
let settingsRead = 0;
const stages = Object.freeze({parsing: 'Parsing plan', selection: 'Interpreting and selecting resources', placement: 'Placing resources', routing: 'Routing connections', output: 'Composing output'});

const limitMessages = {
  input: ['Input is too large. Use smaller plan files.', '入力サイズが上限を超えました。より小さいプランを使ってください。'],
  options: ['Too many or oversized settings. Shorten selectors or select fewer items.', '設定の件数またはサイズが上限を超えました。指定を短くするか、選択数を減らしてください。'],
  structure: ['The JSON structure is too large or deeply nested. Simplify the input.', 'JSON の要素数または階層の深さが上限を超えました。入力を簡素化してください。'],
  nodes: ['Too many nodes. Use a plan with fewer resources.', 'ノード数が上限を超えました。リソースの少ないプランを使ってください。'],
  edges: ['Too many connections. Use a plan with fewer dependencies.', '接続数が上限を超えました。依存関係の少ないプランを使ってください。'],
  routing: ['Routing exceeded the search limit. Select fewer modules or narrow the focus.', '経路探索が上限を超えました。モジュール数を減らすか、表示範囲を絞ってください。'],
  output: ['The diagram is too large. Narrow the selection or try SVG output.', '出力サイズが上限を超えました。表示範囲を絞るか、SVG 出力を試してください。'],
};

function generationMessage(error, language = navigator.language) {
  if (error.code !== 'resource_limit') return error.message;
  const japanese = /^ja(?:-|$)/i.test(language);
  if (typeof error.reason === 'string' && Object.hasOwn(limitMessages, error.reason)) {
    return limitMessages[error.reason][japanese ? 1 : 0];
  }
  return japanese
    ? 'ブラウザの生成上限を超えました。入力を小さくするか、表示範囲を絞ってください。'
    : 'The browser generation budget was exceeded. Reduce the input or select fewer modules or a narrower focus.';
}

function startElapsed() {
  const started = performance.now();
  const update = () => { element('elapsed').textContent = `Elapsed: ${Math.floor((performance.now() - started) / 1000)} s`; };
  element('elapsed').hidden = false;
  update();
  elapsedTimer = setInterval(update, 1000);
}
const maxBytes = 32 * 1024 * 1024;
let moduleId = 0;
let inventory = [];
let resources = [];
let resourcePage = 0;
let inventoryPage = 0;
let inspecting = false;
const pageSize = 50;
class InputReadError extends Error {}

function inputsChanged() {
  Array.from(element('named-inputs').children).forEach((row, index) => {
    row.children[0].firstChild.textContent = `State name for input ${index + 1} `;
    row.children[1].firstChild.textContent = `Plan or state JSON for input ${index + 1} `;
    row.children[2].textContent = `Remove input ${index + 1}`;
  });
  inventory = [];
  resources = [];
  inventoryPage = resourcePage = 0;
  element('focus').value = '';
  element('module-search').value = element('resource-search').value = '';
  element('modules').replaceChildren();
  settingsChanged();
  element('inventory-status').textContent = 'Inputs changed. Reload either list after choosing files and state names.';
}

element('named-mode').onchange = () => {
  const named = element('named-mode').checked;
  element('file').disabled = named;
  element('file').required = !named;
  element('add-input').disabled = !named;
  element('named-inputs').hidden = !named;
  inputsChanged();
};
element('add-input').onclick = () => {
  const row = document.createElement('div');
  row.className = 'named-input';
  const id = element('named-inputs').children.length + 1;
  const label = document.createElement('label');
  const name = document.createElement('input');
  name.type = 'text';
  name.className = 'state-name';
  name.autocomplete = 'off';
  name.spellcheck = false;
  label.append(`State name for input ${id} `, name);
  const fileLabel = document.createElement('label');
  const file = document.createElement('input');
  file.type = 'file';
  file.accept = '.json,.tfstate,application/json';
  fileLabel.append(`Plan or state JSON for input ${id} `, file);
  const remove = document.createElement('button');
  remove.type = 'button';
  remove.textContent = `Remove input ${id}`;
  remove.onclick = () => { row.remove(); inputsChanged(); element('add-input').focus(); };
  name.oninput = inputsChanged;
  file.onchange = inputsChanged;
  row.append(label, fileLabel, remove);
  element('named-inputs').append(row);
  inputsChanged();
  name.focus();
};

function snapshotInputs(target) {
  const named = element('named-mode').checked;
  const entries = named ? Array.from(element('named-inputs').children, row => ({
    state: row.querySelector('.state-name').value,
    file: row.querySelector('input[type=file]').files[0],
  })) : [{file: element('file').files[0]}];
  const fail = message => { element(target).textContent = message; };
  if (!entries.length || entries.length > 64) return fail('Select between 1 and 64 inputs.');
  const names = new Set();
  let total = 0;
  for (const [index, entry] of entries.entries()) {
    if (named && !/^[A-Za-z0-9._-]{1,64}$/.test(entry.state)) return fail(`Input ${index + 1}: enter a state name with 1–64 ASCII letters, digits, periods, underscores or hyphens.`);
    if (named && names.has(entry.state)) return fail(`Input ${index + 1}: duplicate state name. Each name must be unique.`);
    names.add(entry.state);
    if (!entry.file) return fail(`Input ${index + 1}: select a plan JSON file.`);
    total += entry.file.size;
    if (entry.file.size > maxBytes || total > maxBytes) return fail('Input exceeds the 32 MiB limit per file or in total.');
  }
  return {named, entries};
}

async function readInputs(snapshot, request) {
  const inputs = [];
  for (const [index, entry] of snapshot.entries.entries()) {
    if (request !== serial) return;
    let json;
    try { json = await entry.file.text(); }
    catch { throw new InputReadError(`Input ${index + 1}: could not read the selected file. Reselect it and retry.`); }
    if (request !== serial) return;
    inputs.push({state: entry.state, json});
  }
  return snapshot.named ? {inputs} : {json: inputs[0].json};
}

function renderResources() {
  const focus = element('focus').value;
  const query = element('resource-search').value.toLowerCase();
  const matches = resources.filter(entry => [entry.address, entry.resource_type, entry.module, entry.mode, entry.state ?? 'single plan'].some(value => value.toLowerCase().includes(query)));
  resourcePage = Math.max(0, Math.min(resourcePage, Math.ceil(matches.length / pageSize) - 1));
  const start = resourcePage * pageSize;
  element('resource-selection').textContent = focus === '' ? 'No focus selected.' : `Focus: ${focus}. ${resources.some(entry => entry.selector === focus) ? 'Present in original input; generation validates selection.' : 'Not in the completed list; generation validates this manual selector.'}`;
  element('resource-count').textContent = `${matches.length} of ${resources.length} addresses match. Showing ${matches.length ? start + 1 : 0}–${Math.min(start + pageSize, matches.length)}.`;
  element('resource-previous').disabled = resourcePage === 0;
  element('resource-next').disabled = start + pageSize >= matches.length;
  element('resource-inventory').replaceChildren(...matches.slice(start, start + pageSize).map(entry => {
    const label = document.createElement('label');
    const checkbox = document.createElement('input');
    checkbox.type = 'checkbox';
    checkbox.checked = entry.selector === focus;
    checkbox.value = entry.selector;
    checkbox.onchange = () => {
      element('focus').value = checkbox.checked ? entry.selector : '';
      settingsChanged();
      Array.from(element('resource-inventory').querySelectorAll('input')).find(input => input.value === entry.selector)?.focus();
    };
    label.append(checkbox, ` ${entry.address} — ${entry.resource_type}; ${entry.module}; ${entry.mode}; state: ${entry.state ?? 'single plan (unnamed)'}; current ${entry.current}; deposed ${entry.deposed}`);
    return label;
  }));
}

function renderInventory() {
  const selected = new Set(Array.from(element('modules').querySelectorAll('input'), input => input.value).filter(value => value !== ''));
  const query = element('module-search').value.toLowerCase();
  const matches = inventory.filter(entry => `${entry.state ?? ''} ${entry.selector ?? '(root)'}`.toLowerCase().includes(query));
  inventoryPage = Math.max(0, Math.min(inventoryPage, Math.ceil(matches.length / pageSize) - 1));
  const start = inventoryPage * pageSize;
  element('module-count').textContent = `${selected.size} selectors selected. ${matches.length} of ${inventory.length} rows match. Showing ${matches.length ? start + 1 : 0}–${Math.min(start + pageSize, matches.length)}.`;
  element('module-previous').disabled = inventoryPage === 0;
  element('module-next').disabled = start + pageSize >= matches.length;
  element('module-inventory').replaceChildren(...matches.slice(start, start + pageSize).map(entry => {
    const label = document.createElement('label');
    const checkbox = document.createElement('input');
    checkbox.type = 'checkbox';
    checkbox.disabled = entry.selector === null;
    checkbox.checked = selected.has(entry.selector);
    checkbox.value = entry.selector ?? '';
    checkbox.onchange = () => {
      if (checkbox.checked) addModule(entry.selector, false);
      else {
        for (const input of element('modules').querySelectorAll('input')) {
          if (input.value === entry.selector) input.closest('.module-row').remove();
        }
        settingsChanged();
      }
      Array.from(element('module-inventory').querySelectorAll('input')).find(input => input.value === entry.selector)?.focus();
    };
    label.append(checkbox, ` ${entry.selector ?? `${entry.state ? entry.state + ':' : ''}(root; not selectable)`} — ${entry.instance ? 'instance' : 'configuration (aggregate)'}; direct ${entry.direct}; subtree ${entry.subtree}`);
    return label;
  }));
}

function settingsChanged() {
  settingsRead++;
  stop();
  clearResult();
  const changes = element('view').value === 'changes';
  element('changed').disabled = changes;
  element('context-depth').disabled = !changes && !element('changed').checked;
  element('context-depth').placeholder = changes ? '1' : '0';
  element('focus-depth').disabled = element('focus').value === '';
  element('settings-error').textContent = '';
  document.querySelectorAll('[aria-invalid]').forEach(input => {
    input.removeAttribute('aria-invalid');
    input.setAttribute('aria-describedby', settingHelp(input));
  });
  if (assets) element('status').textContent = 'Settings changed. Generate again to apply them.';
  renderInventory();
  renderResources();
}

element('generate-form').addEventListener('input', event => {
  if (!['module-search', 'resource-search'].includes(event.target.id) && !element('module-inventory').contains(event.target) && !element('resource-inventory').contains(event.target)) settingsChanged();
});
element('file').addEventListener('change', () => {
  inventory = [];
  resources = [];
  resourcePage = 0;
  element('resource-search').value = '';
  element('focus').value = '';
  inventoryPage = 0;
  element('module-search').value = '';
  element('modules').replaceChildren();
  settingsChanged();
  inspectModules();
});
element('module-search').oninput = () => { inventoryPage = 0; renderInventory(); };
element('module-search').onkeydown = event => {
  if (event.key === 'Enter') event.preventDefault();
};
element('module-previous').onclick = () => { inventoryPage--; renderInventory(); };
element('module-next').onclick = () => { inventoryPage++; renderInventory(); };
element('inspect-modules').onclick = inspectModules;
element('inspect-resources').onclick = inspectModules;
element('resource-search').oninput = () => { resourcePage = 0; renderResources(); };
element('resource-search').onkeydown = event => { if (event.key === 'Enter') event.preventDefault(); };
element('resource-previous').onclick = () => { resourcePage--; renderResources(); };
element('resource-next').onclick = () => { resourcePage++; renderResources(); };
element('clear-focus').onclick = () => { element('focus').value = ''; settingsChanged(); };
element('add-module').onclick = () => addModule();
function moduleRow(value) {
  const row = document.createElement('div');
  row.className = 'module-row';
  const label = document.createElement('label');
  const input = document.createElement('input');
  input.type = 'text';
  input.value = value;
  input.id = `module-${++moduleId}`;
  input.autocomplete = 'off';
  input.spellcheck = false;
  input.setAttribute('aria-describedby', 'modules-help');
  label.htmlFor = input.id;
  label.append('Module selector ', input);
  const remove = document.createElement('button');
  remove.type = 'button';
  remove.textContent = 'Remove module';
  remove.onclick = () => {
    const next = row.nextElementSibling?.querySelector('input') || row.previousElementSibling?.querySelector('input') || element('add-module');
    row.remove();
    settingsChanged();
    next.focus();
  };
  row.append(label, remove);
  return row;
}

function addModule(value = '', focus = true) {
  const row = moduleRow(value);
  element('modules').append(row);
  settingsChanged();
  if (focus) row.querySelector('input').focus();
}

function applySettings(options) {
  const rows = options.modules.map(moduleRow);
  for (const [key, id] of Object.entries(PlanoramaSettings.controls)) {
    const input = element(id);
    if (input.type === 'checkbox') input.checked = options[key];
    else input.value = options[key];
  }
  element('cloudflare-accounts').value = options.cloudflare_accounts.join('\n');
  element('cloudflare-zones').value = options.cloudflare_zones.join('\n');
  element('focus').value = options.focus ?? '';
  element('context-depth').value = options.context_depth ?? '';
  element('focus-depth').value = options.focus_depth ?? '';
  element('modules').replaceChildren(...rows);
  element('module-search').value = '';
  element('resource-search').value = '';
  resourcePage = 0;
  inventoryPage = 0;
  element('spatial-types').querySelectorAll('input').forEach(input => { input.checked = options.spatial_types.includes(input.value); });
  settingsChanged();
}

element('reset-settings').onclick = () => {
  applySettings(PlanoramaSettings.defaults());
  if (assets) element('status').textContent = 'Settings reset to defaults. Generate again; the selected file is retained.';
};

const spatialTypes = () => Array.from(element('spatial-types').querySelectorAll('input'), input => input.value);
function settingsFailure(message, control) {
  element('settings-error').textContent = message;
  element(control).focus();
}
element('export-settings').onclick = () => {
  const options = snapshotOptions();
  if (!options) return;
  try {
    const text = PlanoramaSettings.stringify(options, spatialTypes());
    const url = URL.createObjectURL(new Blob([text], {type: 'application/json'}));
    const link = document.createElement('a');
    link.href = url;
    link.download = 'planorama-settings.json';
    document.body.append(link);
    try { link.click(); } finally { link.remove(); setTimeout(() => URL.revokeObjectURL(url), 0); }
    element('export-settings').focus();
  } catch {
    settingsFailure('Settings could not be exported. Check the options and the 64 KiB file limit.', 'export-settings');
  }
};
element('import-settings').onclick = () => element('settings-file').click();
element('settings-file').onchange = async () => {
  const file = element('settings-file').files[0];
  element('settings-file').value = '';
  if (!file) return;
  const request = ++settingsRead;
  try {
    if (file.size > PlanoramaSettings.maxBytes) throw new Error('size');
    const text = await file.text();
    if (request !== settingsRead) return;
    const options = PlanoramaSettings.parse(text, spatialTypes());
    applySettings(options);
    if (assets) element('status').textContent = 'Settings imported. Generate again; selected plan files are retained. Selectors absent from the current lists are kept.';
    element('import-settings').focus();
  } catch {
    if (request === settingsRead) settingsFailure('Could not import settings. Use a valid version 1 browser settings file up to 64 KiB. Current settings are unchanged.', 'import-settings');
  }
};

function settingHelp(input) {
  if (input.id === 'context-depth' || input.id === 'view') return 'context-help';
  return input.id.startsWith('cloudflare-') ? 'cloudflare-scope-help' : input.id.startsWith('html-') ? 'diagnostics-help' : input.id === 'focus-depth' ? 'depth-help' : 'modules-help';
}

function invalidSetting(input, message) {
  input.setAttribute('aria-invalid', 'true');
  input.setAttribute('aria-describedby', settingHelp(input) + ' settings-error');
  element('settings-error').textContent = message;
  input.focus();
}

function snapshotOptions() {
  const options = PlanoramaSettings.defaults();
  for (const [key, id] of Object.entries(PlanoramaSettings.controls)) {
    const input = element(id);
    options[key] = input.type === 'checkbox' ? input.checked : input.value;
  }
  for (const [key, id] of [['cloudflare_accounts', 'cloudflare-accounts'], ['cloudflare_zones', 'cloudflare-zones']]) {
    options[key] = element(id).value.split(/\r?\n/).map(value => value.trim()).filter(Boolean);
    if (options[key].length > 256 || options[key].some(value => value !== 'unknown' && !/^[0-9a-fA-F]{32}$/.test(value))) {
      invalidSetting(element(id), 'Use at most 256 Cloudflare scope IDs (32 hexadecimal characters) or unknown, one per line.');
      return;
    }
  }
  options.spatial_types = Array.from(element('spatial-types').querySelectorAll('input:checked'), input => input.value);
  const context = element('context-depth');
  if (!context.disabled && context.value !== '') {
    if (!/^[0-9]+$/.test(context.value) || Number(context.value) > 4294967295) {
      invalidSetting(context, 'Change context depth must be a nonnegative integer from 0 to 4294967295, or empty for the default.');
      return;
    }
    options.context_depth = Number(context.value);
  }
  if (options.view==='overview' && options.format==='mermaid'){
    invalidSetting(element('view'),'Choose a diagram view other than Overview for Mermaid.');
    return;
  }
  if (options.view === 'overview' && (options.html_diagnostics || options.html_semantic_diagnostics)) {
    invalidSetting(element('view'), 'Overview does not support diagnostics. Choose another view or turn off both diagnostics.');
    return;
  }
  if (options.format !== 'html' && (options.html_diagnostics || options.html_semantic_diagnostics)) {
    invalidSetting(element(options.html_semantic_diagnostics ? 'html-semantic-diagnostics' : 'html-diagnostics'), 'HTML diagnostics require HTML output. Choose HTML or turn off both diagnostic options.');
    return;
  }
  if (element('focus').value !== '') {
    options.focus = element('focus').value;
    const depth = element('focus-depth');
    if (depth.value !== '') {
      if (!/^[0-9]+$/.test(depth.value) || Number(depth.value) > 4294967295) {
        invalidSetting(depth, 'Focus depth must be a nonnegative integer from 0 to 4294967295, or empty for the default.');
        return;
      }
      options.focus_depth = Number(depth.value);
    }
  }
  for (const input of element('modules').querySelectorAll('input')) {
    if (input.value === '') {
      invalidSetting(input, 'Enter a module selector or remove the empty row.');
      return;
    }
    options.modules.push(input.value);
  }
  try { return PlanoramaSettings.validate(options, spatialTypes()); }
  catch {
    settingsFailure('Unsupported or invalid browser settings.', 'export-settings');
  }
}

function mermaidPreview(markdown,policy) {
  const source=markdown.trim().split('\n').slice(1,-1).join('\n');
  const code=JSON.stringify(source).replaceAll('<','\\u003c');
  return `<!doctype html><head>${policy}</head><body>
    <main>Rendering Mermaid…</main><script>${mermaidBundle}
    </script><script>
    const pane=document.querySelector('main');
    mermaid.initialize({startOnLoad:false,securityLevel:'strict',maxTextSize:1000000,maxEdges:2000});
    mermaid.render('architecture',${code}).then(result=>{pane.innerHTML=result.svg;})
      .catch(()=>{pane.textContent='Preview unavailable. Download the Markdown or reduce the selected resources.';});
    </script></body>`;
}

element('copy-mermaid').addEventListener('click',async()=>{
  const source=element('mermaid-source');
  const request=serial;
  try {
    await navigator.clipboard.writeText(source.value);
    if (serial===request) element('status').textContent='Markdown copied.';
  } catch {
    if (serial!==request) return;
    source.focus(); source.select();
    element('status').textContent='Markdown selected. Use your browser’s copy command.';
  }
});

function clearResult() {
  element('mermaid-tools').hidden=true;
  element('mermaid-source').value='';
  element('download').hidden = true;
  element('download').removeAttribute('href');
  element('preview').removeAttribute('src');
  if (resultUrl) URL.revokeObjectURL(resultUrl);
  if (previewUrl) URL.revokeObjectURL(previewUrl);
  resultUrl = previewUrl = undefined;
}

function stop() {
  clearInterval(elapsedTimer);
  elapsedTimer = undefined;
  element('elapsed').hidden = true;
  serial++;
  if (worker) worker.terminate();
  worker = undefined;
  if (inspecting) element('inventory-status').textContent = 'Module and resource listing cancelled. Reload either list to retry.';
  inspecting = false;
  element('generate').disabled = !assets;
  element('cancel').disabled = true;
}

async function loadAssets() {
  const load = async path => {
    const response = await fetch(path, {credentials: 'omit'});
    if (!response.ok) throw new Error('asset');
    return response;
  };
  const [glue, code, bytes] = await Promise.all([
    load('pkg/planorama.js').then(response => response.text()),
    load('worker.js').then(response => response.text()),
    load('pkg/planorama_bg.wasm').then(response => response.arrayBuffer()),
  ]);
  assets = {module: await WebAssembly.compile(bytes), url: URL.createObjectURL(new Blob([glue, '\n', code], {type: 'text/javascript'}))};
  element('generate').disabled = false;
  element('compare').disabled = false;
  element('status').textContent = 'Ready. Generation works offline while this page remains open.';
  element('inspect-modules').disabled = false;
  element('inspect-resources').disabled = false;
  if (element('file').files[0]) inspectModules();
}

async function inspectModules() {
  stop();
  clearResult();
  const request = serial;
  const snapshot = snapshotInputs('inventory-status');
  if (!snapshot || !assets) {
    return;
  }
  inspecting = true;
  element('cancel').disabled = false;
  element('inventory-status').textContent = 'Listing modules and resources…';
  try {
    const payload = await readInputs(snapshot, request);
    if (request !== serial) return;
    worker = new Worker(assets.url);
    worker.onerror = event => {
      event.preventDefault();
      if (request !== serial) return;
      stop();
      element('inventory-status').textContent = 'Module and resource listing failed. Try a smaller plan.';
    };
    worker.onmessage = ({data}) => {
      if (request !== serial) return;
      inspecting = false;
      stop();
      inventory = data.ok ? data.modules : [];
      resources = data.ok ? data.resources : [];
      renderInventory();
      renderResources();
      element('inventory-status').textContent = data.ok ? 'Modules from the original input, with resource addresses listed above. No selection filters applied.' : data.error.message;
    };
    worker.postMessage({module: assets.module, ...payload, operation: 'inspect'});
  } catch (error) {
    if (request !== serial) return;
    stop();
    element('inventory-status').textContent = error instanceof InputReadError ? error.message : 'Could not read the selected file or list modules and resources.';
  }
}

element('cancel').onclick = () => {
  settingsRead++;
  stop();
  clearResult();
  element('status').textContent = 'Cancelled. Select a file or generate again.';
};

for (const id of ['after-plan','compare-anonymous']) element(id).onchange = () => {
  stop();
  clearResult();
  element('status').textContent = 'Comparison options changed.';
};

element('generate-form').onsubmit = async event => {
  event.preventDefault();
  settingsRead++;
  stop();
  clearResult();
  const request = serial;
  const snapshot = snapshotInputs('status');
  if (!snapshot || !assets) return;
  const comparing = event.submitter === element('compare');
  const after = element('after-plan').files[0];
  if (comparing && (snapshot.named || !after || Math.max(snapshot.entries[0].file.size,after.size)>2*1024*1024)) {
    element('status').textContent = 'Select a single Before plan and an After plan, each up to 2 MiB.';
    return;
  }
  const options = comparing ? {format:'html',anonymize:element('compare-anonymous').checked} : snapshotOptions();
  if (!options) return;
  const {format} = options;
  element('generate').disabled = true;
  element('cancel').disabled = false;
  element('status').textContent = 'Generating…';
  startElapsed();
  try {
    const payload = await readInputs(snapshot, request);
    if (request !== serial) return;
    worker = new Worker(assets.url);
    const activeWorker = worker;
    worker.onerror = event => {
      event.preventDefault();
      if (request !== serial) return;
      stop();
      element('status').textContent = 'Diagram generation failed. Try a smaller plan.';
    };
    worker.onmessage = ({data}) => {
      if (request !== serial) return;
      if (worker !== activeWorker) return;
      if (data.type === 'progress') {
        if (data.request === request && Object.hasOwn(stages, data.stage)) {
          const message = `${stages[data.stage]}…`;
          if (element('status').textContent !== message) element('status').textContent = message;
        }
        return;
      }
      stop();
      if (!data.ok) {
        element('status').textContent = generationMessage(data.error);
        return;
      }
      const mermaid=format==='mermaid';
      const type = mermaid ? 'text/markdown' : format === 'svg' ? 'image/svg+xml' : 'text/html';
      element('mermaid-tools').hidden=!mermaid;
      element('mermaid-source').value=mermaid?data.content:'';
      resultUrl = URL.createObjectURL(new Blob([data.content], {type}));
      const policy = '<meta http-equiv="Content-Security-Policy" content="default-src &apos;none&apos;; script-src &apos;unsafe-inline&apos;; style-src &apos;unsafe-inline&apos;; img-src data:; connect-src &apos;none&apos;; frame-src &apos;none&apos;; form-action &apos;none&apos;; base-uri &apos;none&apos;">';
      const preview = mermaid ? mermaidPreview(data.content,policy) : format === 'html' ? data.content.replace('<head>', '<head>' + policy) : '<!doctype html><head>' + policy + '</head><body>' + data.content;
      previewUrl = URL.createObjectURL(new Blob([preview], {type: 'text/html'}));
      element('preview').src = previewUrl;
      element('download').href = resultUrl;
      element('download').download = (comparing ? 'comparison.' : 'diagram.') + (mermaid?'md':format);
      element('download').textContent = 'Download ' + format.toUpperCase();
      element('download').hidden = false;
      element('status').textContent = `Generated in ${Math.round(data.elapsed_ms)} ms. ${data.diagnostics.join(' ')}`;
    };
    if (comparing) {
      payload.operation='compare';
      payload.after=await after.text();
      if (request !== serial) return;
    }
    worker.postMessage({module: assets.module, ...payload, options, request});
  } catch (error) {
    if (request !== serial) return;
    stop();
    element('status').textContent = error instanceof InputReadError ? error.message : 'Could not read the selected file or start the generator.';
  }
};

loadAssets().catch(() => {
  element('status').textContent = 'Could not load the generator. Reload while connected.';
});
