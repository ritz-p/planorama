const fs = require('node:fs');
const path = require('node:path');
const {execFileSync} = require('node:child_process');

const {analyze,formatRisks,exceeds,thresholds} = require('./action-risk.cjs');

function flag(value) {
  if (value !== 'true' && value !== 'false') throw Error('Expected true or false');
  return value === 'true';
}

const {exclusions,sarif}=require('./action-reports.cjs');

const actions = ['create','update','delete','replace','read','no-op','other'];
function isState(value) {
  return !!value && !['resource_changes','resource_drift','planned_values'].some(k=>Object.hasOwn(value,k)) &&
    ((value.version===4 && Array.isArray(value.resources)) ||
     (value.format_version?.startsWith?.('1.') && !!value.values) ||
     (value.format_version==='1.0' && Object.keys(value).length===1));
}

function stateCounts(state) {
  const counts={managed:0,data:0,deposed:0};
  function add(resource,instance){
    if(instance.deposed) counts.deposed++;
    else if(resource.mode==='data') counts.data++;
    else counts.managed++;
  }
  if(state.version===4){
    for(const row of state.resources) for(const instance of row.instances) add(row,instance);
  } else {
    const visit=module=>{
      for(const row of module?.resources || []) add(row,row);
      for(const child of module?.child_modules || []) visit(child);
    };
    visit(state.values?.root_module);
  }
  return {state:counts};
}

function inlineDiagram(file,limit) {
  if(fs.statSync(file).size>limit) return '\nDiagram too large to embed. See diagram.md in the generated reports.\n';
  const text=fs.readFileSync(file,'utf8');
  if (!/^```mermaid\nflowchart LR\n[^`]+\n```\n?$/.test(text)) throw Error('Invalid Mermaid output');
  return '\n'+text+'\n';
}

function planCounts(plan) {
  if(isState(plan)) return stateCounts(plan);
  if (!Array.isArray(plan.resource_changes)) return null;
  const counts = new Map(actions.map(k => [k, 0]));
  for (const row of plan.resource_changes) {
    const steps = row?.change?.actions;
    let kind = 'other';
    if (Array.isArray(steps)) {
      if (steps.includes('create') && steps.includes('delete')) kind = 'replace';
      else if (steps.length === 1 && counts.has(steps[0])) kind = steps[0];
    }
    counts.set(kind, counts.get(kind) + 1);
  }
  return Object.fromEntries(counts);
}

function planSummary(plan) {
  return formatCounts(planCounts(plan));
}

function formatCounts(values) {
  if (values === null) return 'Resource changes unavailable in the supplied plan.\n';
  if(values.state) {
    const keys=['managed','data','deposed'];
    if(!keys.every(k=>Number.isSafeInteger(values.state[k]) && values.state[k]>=0)) throw Error('Invalid state counts');
    return 'Resources in the full state snapshot\n\n| Kind | Count |\n|---|---:|\n'+keys.map(k=>'| '+k+' | '+values.state[k]+' |').join('\n')+'\n';
  }
  if (!actions.every(key => Number.isSafeInteger(values[key]) && values[key] >= 0)) throw Error('Invalid counts');
  const counts = actions.map(key => [key,values[key]]);
  return 'Resource actions in the full input plan\n\n| Action | Count |\n|---|---:|\n' +
    counts.map(([action, count]) => '| ' + action + ' | ' + count + ' |').join('\n') + '\n';
}

function run(binary, env, execute = execFileSync) {
  const format = env.PLANORAMA_FORMAT;
  if (!['html', 'svg', 'mermaid'].includes(format)) throw Error('Expected html, svg or mermaid');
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
  const threshold = env.PLANORAMA_FAIL_ON ?? 'none';
  if (!thresholds.includes(threshold)) throw Error('Invalid fail-on');
  const scope=env.PLANORAMA_FAIL_SCOPE ?? 'all';
  if (!['all','new'].includes(scope) || (scope==='new' && !env.PLANORAMA_BEFORE)) throw Error('Invalid fail scope');
  const outputSarif=flag(env.PLANORAMA_SARIF ?? 'false');
  const omit=env.PLANORAMA_EXCLUSIONS ?
    exclusions(fs.readFileSync(path.resolve(env.GITHUB_WORKSPACE,env.PLANORAMA_EXCLUSIONS),'utf8')) : [];
  const risk = flag(env.PLANORAMA_RISK ?? 'false') || threshold !== 'none' || outputSarif || scope==='new' || !!env.PLANORAMA_EXCLUSIONS;
  const comment = flag(env.PLANORAMA_COMMENT ?? 'false');
  const summary = flag(env.PLANORAMA_SUMMARY);
  flag(env.PLANORAMA_UPLOAD);
  if (!!env.PLANORAMA_INPUT===!!env.PLANORAMA_STATE) throw Error('Specify exactly one of plan and state');
  if (env.PLANORAMA_BEFORE && env.PLANORAMA_BEFORE_STATE) throw Error('Conflicting comparison inputs');
  const input = path.resolve(env.GITHUB_WORKSPACE, env.PLANORAMA_INPUT || env.PLANORAMA_STATE);
  const earlier=env.PLANORAMA_BEFORE || env.PLANORAMA_BEFORE_STATE;
  const before=earlier && path.resolve(env.GITHUB_WORKSPACE,earlier);
  const read=file=>fs.readFileSync(file,'utf8').replace(/^\uFEFF/,'');
  const source=read(input), plan=JSON.parse(source);
  const previous=before ? JSON.parse(read(before)) : undefined;
  if ((env.PLANORAMA_STATE && !isState(plan)) || (env.PLANORAMA_BEFORE_STATE && !isState(previous))) throw Error('Expected Terraform state');
  const state=isState(plan), fromState=isState(previous);
  if (risk && (state || fromState)) throw Error('Risk analysis requires plan inputs');
  if (state && (changed || view==='changes')) throw Error('Change views require a plan');
  if (format==='mermaid' && view==='overview') throw Error('Mermaid does not support overview');
  if ((state || fromState || format==='mermaid') && ['bundled','v0.1.1'].includes(env.PLANORAMA_BINARY_VERSION)) {
    throw Error('Use a source build or compatible binary for state and Mermaid');
  }
  const includeHtml = flag(env.PLANORAMA_COMPARISON_HTML ?? 'false');
  if (includeHtml && !before) throw Error('HTML comparison requires before-plan or before-state');
  const dir = fs.mkdtempSync(path.join(env.RUNNER_TEMP, 'planorama-report-'));
  const diagram = path.join(dir, 'diagram.' + (format==='mermaid'?'md':format));
  const comparison = before ? path.join(dir, 'comparison.md') : '';
  const html = includeHtml ? path.join(dir, 'comparison.html') : '';
  const privacy = anonymous ? ['--anonymize'] : [];
  const options = {stdio: 'ignore'};
  execute(binary, [input, '--format', format, ...privacy, ...selection, '-o', diagram], options);
  if (before) execute(binary, ['diff', before, input, '--format', 'markdown', ...privacy, '-o', comparison], options);
  if (html) execute(binary, ['diff', before, input, '--format', 'html', ...privacy, '-o', html], options);
  const embed=format==='mermaid' && anonymous;
  if(comment && embed) fs.appendFileSync(env.GITHUB_OUTPUT,'comment_diagram='+diagram+'\n');
  const counts = plan ? planCounts(plan) : null;
  if (comment) fs.appendFileSync(env.GITHUB_OUTPUT,'counts=' + JSON.stringify(counts) + '\n');
  const baseline = risk ? previous : undefined;
  const assessment = risk ? analyze(plan,{baseline,exclusions:omit}) : null;
  if (assessment) {
    if (outputSarif) {
      const location=path.join(dir,'planorama.sarif');
      fs.writeFileSync(location,JSON.stringify(sarif(assessment.findings,env.GITHUB_WORKSPACE,input,source)));
      fs.appendFileSync(env.GITHUB_OUTPUT,'sarif='+location+'\n');
    }
    const report = path.join(dir,'risk.md');
    fs.writeFileSync(report,assessment.report);
    fs.appendFileSync(env.GITHUB_OUTPUT,'risk_failed=' + exceeds(scope==='new' ? assessment.introduced : assessment.counts,threshold) + '\n');
    fs.appendFileSync(env.GITHUB_OUTPUT,'risk_report=' + report + '\nrisk_counts=' + JSON.stringify(assessment.counts) + '\n');
  }
  if (summary) {
    let text = '## Planorama\n\n' + formatCounts(counts);
    if (embed) text+=inlineDiagram(diagram,48000);
    if (assessment) text += formatRisks(assessment.counts)+assessment.delta;
    if (before) {
      text += fs.statSync(comparison).size > 900 * 1024
        ? '\nComparison too large for the job summary. See the comparison output.\n'
        : '\n' + fs.readFileSync(comparison, 'utf8') + '\n';
    }
    fs.appendFileSync(env.GITHUB_STEP_SUMMARY, text);
  }
  fs.appendFileSync(env.GITHUB_OUTPUT, 'comparison_html=' + html + '\ndirectory=' + dir + '\ndiagram=' + diagram + '\ncomparison=' + comparison + '\n');
}

module.exports = {run, planSummary, formatCounts, inlineDiagram};
if (require.main === module) {
  try { run(process.argv[2], process.env); }
  catch {
    console.error('Planorama failed. Specify plan or state, before-plan or before-state for comparison-html. State and Mermaid require a compatible CLI (omit bundled). Risk checks require plans. Check comparison support, view, context-depth, fail-on, fail-scope, risk-exclusions, SARIF workspace path, booleans and output format.');
    process.exitCode = 1;
  }
}
