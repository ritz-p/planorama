function inputNames(metadata) {
  const section = metadata.split(/^inputs:\s*$/m)[1]?.split(/^outputs:/m)[0] ?? '';
  return new Set([...section.matchAll(/^  ([\w-]+):/gm)].map(match => match[1]));
}

function exampleInputs(step, allowed) {
  const lines = step.trimEnd().split('\n');
  if (/^  id: [\w-]+$/.test(lines[0])) lines.shift();
  if (lines.shift() !== '  with:') throw Error('README: expected a with block for Planorama');
  const inputs = new Map();
  for (const line of lines) {
    const match = /^    ([\w-]+): (?:'([^']+)'|([^\s'"]+))$/.exec(line);
    if (!match || !allowed.has(match[1]) || inputs.has(match[1])) {
      throw Error('README: unexpected or duplicate Action input: ' + line.trim());
    }
    inputs.set(match[1],match[2] ?? match[3]);
  }
  if (inputs.has('state') === inputs.has('plan')) throw Error('README: specify exactly one of plan and state');
  return inputs;
}

function exampleKind(block, inputs, sha) {
  if (block.startsWith('name:')) {
    const checkout = [
      '        with:',
      '          repository: ritz-p/planorama',
      '          ref: ' + sha,
      '          persist-credentials: false',
    ].join('\n');
    const setup = block.split(/^      - uses: ritz-p\/planorama@/m)[0];
    const prefix = setup.slice(0,-checkout.length - 1);
    if (!/      - uses: actions\/checkout@[a-f0-9]{40}\n$/.test(prefix) || !setup.endsWith(checkout + '\n') ||
        inputs.get('plan') !== 'examples/plan.json') {
      throw Error('README: check out examples/plan.json at ' + sha + ' without persisting credentials');
    }
    return 'quickstart';
  }
  if (inputs.has('state')) {
    if (!inputs.has('before-state') || inputs.get('format') !== 'mermaid') {
      throw Error('README: expected a Mermaid state comparison');
    }
    return 'state';
  }
  if (!inputs.has('sarif')) return 'plan';
  if (!inputs.has('before-plan') || inputs.get('fail-scope') !== 'new' || inputs.get('sarif') !== 'true') {
    throw Error('README: expected a new-risk comparison with SARIF');
  }
  return 'risk';
}

function checkActionReadme(readme, tag, sha, releasedMetadata, candidateMetadata) {
  const released = inputNames(releasedMetadata);
  const candidate = inputNames(candidateMetadata);
  const required = new Set(['quickstart','plan','state','risk']);
  const examples = readme.matchAll(/^```ya?ml\n([\s\S]*?)^```$/gm);
  for (const [,block] of examples) {
    if (!block.includes('ritz-p/planorama@')) continue;
    const steps = [...block.matchAll(/^( *)- uses: ritz-p\/planorama@(\S+)\n/gm)];
    if (steps.length !== 1) throw Error('README: expected one Planorama step per example');
    const [line,indent,ref] = steps[0];
    const body = block.slice(steps[0].index + line.length).split(/^ *- uses:/m)[0].trimEnd();
    const lines = body.split('\n');
    if (!lines.every(s => s.startsWith(indent))) throw Error('README: inconsistent step indentation');
    const step = lines.map(s => s.slice(indent.length)).join('\n');
    const inputs = exampleInputs(step,ref === 'v1' ? candidate : released);
    const kind = exampleKind(block,inputs,sha);
    const expected = kind === 'plan' ? 'v1' : tag;
    if (ref !== expected) throw Error('README: ' + kind + ' example should use ' + expected);
    if ((kind === 'risk' || kind === 'state') && inputs.get('binary-version') !== 'bundled') {
      throw Error('README: expected bundled CLI in ' + kind + ' example');
    }
    if (!required.delete(kind)) throw Error('README: duplicate ' + kind + ' example');
  }
  if (required.size) throw Error('README: missing Action examples: ' + [...required].join(', '));
  const links = [...readme.matchAll(/\]\(https:\/\/github\.com\/ritz-p\/planorama\/blob\/([^/]+)\/action\.yml\)/g)];
  if (!links.length || links.some(link => link[1] !== tag) ||
      /現在の公開版|development examples|開発版で利用できる機能/i.test(readme)) {
    throw Error('README: describe the pinned example and link to ' + tag + '/action.yml');
  }
}

module.exports = {checkActionReadme};
