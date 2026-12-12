const fs = require('node:fs');
const path = require('node:path');
const {run} = require('./aws-cases.cjs');
const {validate} = require('./layout-quality.cjs');
const {checkFiles} = require('./presentation-quality.cjs');

const columns = {
  nodes:'ノード', edges:'辺', crossings:'交差', independent:'独立線の重なり (px)',
  overlap:'文字・バッジの重なり', 'badge-frame-intersection':'枠との交差',
  'content-overflow':'枠外', 'header-overflow':'見出し外', 'badge-text-overflow':'バッジ外',
};
const categories = Object.keys(columns).slice(4);
const read = file => JSON.parse(fs.readFileSync(file, 'utf8'));

function measure(layout, report) {
  validate(layout);
  if (report?.status === 'error') throw Error(report.error);
  if (!['passed','failed'].includes(report?.status) || report.schema_version !== 1 ||
      report.limits?.complete !== true || !Array.isArray(report.findings) ||
      !(report.counts?.text > 0 && report.counts?.frames > 0))
    throw Error('Missing or incomplete browser measurements');
  const sections = layout.summary.visible_straight_sections;
  const metrics = {
    nodes:layout.states.reduce((sum, state) => sum + state.resources, 0),
    edges:layout.edges.length, crossings:sections.crossings, independent:sections.independent_overlap_length,
    ...Object.fromEntries(categories.map(key => [key, 0])),
  };
  for (const {category} of report.findings) {
    if (!categories.includes(category)) throw Error('Unknown presentation category: ' + category);
    metrics[category]++;
  }
  return metrics;
}

const escape = value => String(value).replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');

function gallery(cases, version) {
  const errors = cases.filter(c => c.stage);
  const rows = cases.filter(c => !c.stage);
  const headers = Object.values(columns).map(label => '<th><button>' + label + '</button></th>').join('');
  const body = rows.map(({id, description, question, metrics}) => {
    const cells = Object.keys(columns).map(key => '<td>' + metrics[key] + '</td>').join('');
    return `<tr><td><a href="${id}/diagram.svg"><img loading="lazy" alt="${id}" src="${id}/diagram.svg"></a></td>
<td><strong>${id}</strong><p>${escape(description)}</p><p>${escape(question)}</p>
<a href="${id}/case.json">期待する関係</a> · <a href="${id}/plan.json">入力</a> ·
<a href="${id}/layout.json">配線</a> · <a href="${id}/presentation.json">表示</a></td>${cells}</tr>`;
  }).join('');
  const failures = errors.map(c => `<li>${c.id} · ${c.stage} · ${escape(c.error)}</li>`).join('');
  return `<!doctype html><html lang="ja"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>AWS 構成の目視確認</title><style>
body{margin:2rem;color:#183048;font:15px/1.55 system-ui,sans-serif}h1{font-size:1.6rem}
a{color:#006561}strong,li{font-family:monospace}table{border-collapse:collapse;width:100%}
th{background:#15394d;color:white;position:sticky;top:0}td,th{padding:.65rem;border-bottom:1px solid #ccd9df}
td{font-variant-numeric:tabular-nums;text-align:center}td:nth-child(2){text-align:left;min-width:16rem}
tr:nth-child(even){background:#f3f7fa}img{width:clamp(220px,22vw,420px);height:220px;object-fit:contain;background:white}
button{font:inherit;color:inherit;background:none;cursor:pointer;border:0;min-width:3.3rem}
button:hover{text-decoration:underline}[aria-sort=descending] button::after{content:" ↓"}[aria-sort=ascending] button::after{content:" ↑"}
li{color:#9c3219;overflow-wrap:anywhere}</style>
<h1>AWS 構成の目視確認</h1><p>${escape(version)} · <a href="summary.json">計測完了 ${rows.length} 件 ／ 失敗 ${errors.length} 件</a></p>
<p>列名で並べ替え、縮小図で原寸を開きます。ノードは診断上のリソース数、辺は配線数です。共有区間は独立線の重なりから除外しています。件数は確認の手がかりです。誤読の有無は入力と照合してください。</p>
${errors.length ? '<h2>失敗・未計測</h2><ul>' + failures + '</ul>' : ''}
<table><thead><tr><th>原寸 SVG</th><th>構成と設問</th>${headers}</tr></thead><tbody>${body}</tbody></table>
<script>
const body = document.querySelector('tbody');
for (const button of document.querySelectorAll('th button')) button.onclick = () => {
  const header = button.parentElement;
  const ascending = header.getAttribute('aria-sort') === 'descending';
  document.querySelectorAll('th').forEach(th => th.removeAttribute('aria-sort'));
  header.setAttribute('aria-sort', ascending ? 'ascending' : 'descending');
  const value = row => Number(row.cells[header.cellIndex].textContent);
  body.append(...[...body.rows].sort((a,b) => (value(a)-value(b)) * (ascending ? 1 : -1)));
};
</script></html>\n`;
}

async function inspect(output, cases, version, check = checkFiles) {
  const rendered = cases.filter(c => !c.stage);
  const svg = c => path.join(output, c.id, 'diagram.svg');
  let reports;
  if (rendered.length) {
    try {
      await check(rendered.map(svg), output);
      reports = new Map(read(path.join(output, 'presentation.json')).map(r => [r.file, r]));
    } catch (error) {
      for (const c of rendered) Object.assign(c, {stage:'presentation', error:error.message});
    }
  }
  for (const c of rendered) {
    if (c.stage) continue;
    const dir = path.join(output, c.id);
    try {
      const report = reports.get(svg(c));
      if (report) fs.writeFileSync(path.join(dir, 'presentation.json'), JSON.stringify(report, null, 2) + '\n');
      c.metrics = measure(read(path.join(dir, 'layout.json')), report);
    } catch (error) {
      Object.assign(c, {stage:'diagnostics', error:error.message});
    }
  }
  fs.writeFileSync(path.join(output, 'index.html'), gallery(cases, version));
}

if (require.main === module) run(inspect).catch(error => { console.error(error.message); process.exitCode = 2; });
module.exports = {inspect, measure};
