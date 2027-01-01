const fs = require('node:fs');
const {createHash} = require('node:crypto');
const {formatCounts,inlineDiagram} = require('./action.cjs');

const {formatRisks} = require('./action-risk.cjs');

function eligible(env, event) {
  return env.GITHUB_EVENT_NAME === 'pull_request'
    && env.GITHUB_ACTOR !== 'dependabot[bot]'
    && event.pull_request?.head?.repo?.full_name === env.GITHUB_REPOSITORY
    && Number.isSafeInteger(event.number) && event.number > 0;
}

async function publish(env, event, request = fetch) {
  if (!eligible(env,event)) return 'skipped';
  const repo = env.GITHUB_REPOSITORY;
  const root = env.GITHUB_API_URL + '/repos/' + repo;
  const run = env.GITHUB_SERVER_URL + '/' + repo + '/actions/runs/' + env.GITHUB_RUN_ID;
  const artifact = env.PLANORAMA_ARTIFACT_ID;
  const key = createHash('sha256').update(JSON.stringify([
    env.GITHUB_WORKFLOW_REF?.split('@')[0], env.GITHUB_JOB, env.PLANORAMA_ARTIFACT_NAME,
  ])).digest('hex');
  const marker = '<!-- planorama-action:' + key + ' -->';
  const links = '[Workflow run](' + run + ')' +
    (artifact && /^\d+$/.test(artifact) ? ' · [Download reports](' + run + '/artifacts/' + artifact + ')' : '');
  const counts = JSON.parse(env.PLANORAMA_COUNTS);
  const risks = env.PLANORAMA_RISK_COUNTS ? formatRisks(JSON.parse(env.PLANORAMA_RISK_COUNTS)) : '';
  const diagram=env.PLANORAMA_COMMENT_DIAGRAM ? inlineDiagram(env.PLANORAMA_COMMENT_DIAGRAM,48000) : '';
  const body = marker + '\n## Planorama\n\n' + formatCounts(counts) + risks + diagram + '\n' + links;

  async function api(route, method = 'GET') {
    const response = await request(root + route, {
      method, redirect:'error', signal:AbortSignal.timeout(30000),
      headers:{Authorization:'Bearer ' + env.PLANORAMA_TOKEN, Accept:'application/vnd.github+json', 'Content-Type':'application/json'},
      body:method === 'GET' ? undefined : JSON.stringify({body}),
    });
    if (!response.ok) throw Object.assign(Error('GitHub comment request failed'), {status:response.status});
    if (method === 'GET') return response.json();
  }

  let previous;
  const route = '/issues/' + event.number + '/comments';
  for (let page = 1; ; page++) {
    const comments = await api(route + '?per_page=100&page=' + page);
    previous = comments.find(item => item.user?.login === 'github-actions[bot]' && item.user.type === 'Bot'
      && item.body?.startsWith(marker) && Number.isSafeInteger(item.id));
    if (previous || comments.length < 100) break;
  }
  const current = await api('/pulls/' + event.number);
  if (current.state !== 'open' || current.head?.sha !== event.pull_request.head.sha) return 'superseded';
  if (previous) {
    await api('/issues/comments/' + previous.id, 'PATCH');
    return 'updated';
  }
  await api(route,'POST');
  return 'created';
}

module.exports = {publish};
if (require.main === module) {
  Promise.resolve().then(() => publish(process.env, JSON.parse(fs.readFileSync(process.env.GITHUB_EVENT_PATH,'utf8'))))
    .then(result => console.log('Planorama PR comment: ' + result))
    .catch(error => {
      if (error.status === 403) {
        console.warn('::warning::PR comment skipped. Check pull-requests write permission and API limits.');
      } else {
        console.error('Unable to publish the Planorama PR comment.');
        process.exitCode = 1;
      }
    });
}
