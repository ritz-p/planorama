const fs = require('node:fs');
const path = require('node:path');
const {execFileSync} = require('node:child_process');

function flag(value) {
  if (value !== 'true' && value !== 'false') throw Error('Expected true or false');
  return value === 'true';
}

function planSummary(plan) {
  const counts = new Map(['create', 'update', 'delete', 'replace', 'read', 'no-op', 'other'].map(k => [k, 0]));
  if (!Array.isArray(plan.resource_changes)) return 'Resource changes unavailable in the supplied plan.\n';
  for (const row of plan.resource_changes) {
    const steps = row.change?.actions;
    let kind = 'other';
    if (Array.isArray(steps)) {
      if (steps.includes('create') && steps.includes('delete')) kind = 'replace';
      else if (steps.length === 1 && counts.has(steps[0])) kind = steps[0];
    }
    counts.set(kind, counts.get(kind) + 1);
  }
  return 'Resource actions in the full input plan\n\n| Action | Count |\n|---|---:|\n' +
    [...counts].map(([action, count]) => '| ' + action + ' | ' + count + ' |').join('\n') + '\n';
}

function run(binary, env, execute = execFileSync) {
  const format = env.PLANORAMA_FORMAT;
  if (!['html', 'svg'].includes(format)) throw Error('Expected html or svg');
  const anonymous = flag(env.PLANORAMA_ANONYMIZE);
  const changed = flag(env.PLANORAMA_CHANGED);
  const view = env.PLANORAMA_VIEW ?? 'full';
  const depth = env.PLANORAMA_CONTEXT_DEPTH ?? '';
  if (!['full','overview','network','security','dependency','changes'].includes(view)) throw Error('Invalid view');
  const selection = ['--view',view];
  if (changed) selection.push('--changed-only');
  if (depth !== '') {
    if ((!changed && view !== 'changes') || !/^\d+$/.test(depth) || Number(depth) > 4294967295) {
      throw Error('Invalid context-depth');
    }
    selection.push('--context-depth',depth);
  }
  const summary = flag(env.PLANORAMA_SUMMARY);
  flag(env.PLANORAMA_UPLOAD);
  if (!env.PLANORAMA_INPUT) throw Error('Specify plan');
  const input = path.resolve(env.GITHUB_WORKSPACE, env.PLANORAMA_INPUT);
  const before = env.PLANORAMA_BEFORE && path.resolve(env.GITHUB_WORKSPACE, env.PLANORAMA_BEFORE);
  const includeHtml = flag(env.PLANORAMA_COMPARISON_HTML ?? 'false');
  if (includeHtml && !before) throw Error('HTML comparison requires before-plan');
  const dir = fs.mkdtempSync(path.join(env.RUNNER_TEMP, 'planorama-report-'));
  const diagram = path.join(dir, 'diagram.' + format);
  const comparison = before ? path.join(dir, 'comparison.md') : '';
  const html = includeHtml ? path.join(dir, 'comparison.html') : '';
  const privacy = anonymous ? ['--anonymize'] : [];
  const options = {stdio: 'ignore'};
  execute(binary, [input, '--format', format, ...privacy, ...selection, '-o', diagram], options);
  if (before) execute(binary, ['diff', before, input, '--format', 'markdown', ...privacy, '-o', comparison], options);
  if (html) execute(binary, ['diff', before, input, '--format', 'html', ...privacy, '-o', html], options);
  if (summary) {
    const plan = JSON.parse(fs.readFileSync(input, 'utf8').replace(/^\uFEFF/, ''));
    let text = '## Planorama\n\n' + planSummary(plan);
    if (before) {
      text += fs.statSync(comparison).size > 900 * 1024
        ? '\nComparison too large for the job summary. See the comparison output.\n'
        : '\n' + fs.readFileSync(comparison, 'utf8') + '\n';
    }
    fs.appendFileSync(env.GITHUB_STEP_SUMMARY, text);
  }
  fs.appendFileSync(env.GITHUB_OUTPUT, 'comparison_html=' + html + '\ndirectory=' + dir + '\ndiagram=' + diagram + '\ncomparison=' + comparison + '\n');
}

module.exports = {run, planSummary};
if (require.main === module) {
  try { run(process.argv[2], process.env); }
  catch {
    console.error('Planorama failed. Check the plan files, before-plan for comparison-html, comparison support, view, context-depth, booleans and output format.');
    process.exitCode = 1;
  }
}
