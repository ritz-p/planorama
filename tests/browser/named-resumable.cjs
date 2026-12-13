const assert = require('node:assert/strict');
const fs = require('node:fs');

function checkLimits(binding) {
  const limit = reason => error => {
    const parsed = JSON.parse(String(error));
    assert.deepEqual(parsed, {
      code: 'resource_limit',
      message: 'The browser generation budget was exceeded. Reduce the input or select fewer modules or a narrower focus.',
      reason,
    });
    return true;
  };
  const plan = (count, width = 0, dependencies) => {
    const resource_changes = Array.from({length: count}, (_, index) => ({
      address: 'terraform_data.PRIVATE' + index + 'x'.repeat(width),
      type: 'terraform_data', change: {actions: ['create'], after: {input: 'SECRET'}},
    }));
    const resources = dependencies && resource_changes.map(({address, type}, index) => ({
      address, type, mode: 'managed', depends_on: dependencies(index).map(i => resource_changes[i].address),
    }));
    return JSON.stringify({format_version: '1.2', resource_changes, configuration: resources && {root_module: {resources}}});
  };
  const run = (json, progress = false) => {
    const job = Array.isArray(json)
      ? binding.Generation.named(JSON.stringify(json.map((value, i) => ({state: 'PRIVATE' + i, json: value}))), '{}')
      : new binding.Generation(json, '{}');
    try {
      let output;
      do {
        output = progress ? job.step_with_progress(4096, () => {}) : job.step(4096);
      } while (output === undefined);
      return JSON.parse(output).content;
    } finally {
      assert.throws(() => job.step(1), error => {
        const closed = JSON.parse(String(error));
        return closed.code === 'generation_closed' && !Object.hasOwn(closed, 'reason');
      });
      job.free();
    }
  };
  const input = plan(1).padEnd(2 * 1024 * 1024, ' ');
  assert.ok(run(input).includes('<svg'));
  assert.throws(() => run(input + ' '), limit('input'));
  assert.throws(() => run([input, ' ']), limit('input'));
  assert.throws(() => new binding.Generation(plan(1), ' '.repeat(65537)), limit('options'));
  assert.throws(() => run(JSON.stringify({PRIVATE: Array(32768).fill(0)})), limit('structure'));
  assert.ok(run(plan(256)).includes('<svg'));
  assert.throws(() => run(plan(257), true), limit('nodes'));
  assert.throws(() => run([plan(128), plan(129)]), limit('nodes'));
  const dense = plan(50, 0, i => Array.from({length: i}, (_, j) => j));
  assert.throws(() => run(dense), limit('edges'));
  const routed = plan(235, 0, i => {
    if (!i) return [];
    if (i === 84) return [i - 1, 0];
    return [i < 84 ? i - 1 : 0];
  });
  assert.throws(() => run(routed, true), limit('routing'));
  const outputLimit = 4 * 1024 * 1024;
  const below = plan(1, 329000), above = plan(1, 330000);
  const bytes = Buffer.byteLength(run(below));
  assert.ok(bytes <= outputLimit && bytes > outputLimit - 16384);
  assert.ok(Buffer.byteLength(JSON.parse(binding.generate(above, '{}')).content) > outputLimit);
  assert.throws(() => run(above), limit('output'));
  assert.equal(run(plan(1)), JSON.parse(binding.generate(plan(1), '{}')).content);
}

module.exports = binding => {
  checkLimits(binding);
  const json = fs.readFileSync('tests/fixtures/browser-named.json', 'utf8');
  const inputs = JSON.stringify([{state:'a', json}, {state:'b', json}]);
  const invalid = code => error => JSON.parse(String(error)).code === code;
  const mapped = JSON.stringify(['producer','consumer'].map(state => ({state,json:fs.readFileSync(`tests/fixtures/multi/${state}.json`,'utf8')})));
  const mapping = {consumer:'consumer',remote:'data.terraform_remote_state.network',producer:'producer'};
  for (const format of ['svg','html']) {
    const options = JSON.stringify({format,remote_state_mappings:[mapping]});
    const expected = binding.generate_named(mapped, options);
    for (const units of [1,4096]) {
      const job = binding.Generation.named(mapped, options);
      try {
        let actual;
        do { actual = job.step(units); } while (actual === undefined);
        assert.equal(actual, expected);
      } finally { job.free(); }
    }
    const job = binding.Generation.named(mapped, options);
    job.step(1); job.cancel();
    assert.throws(() => job.step(1), invalid('generation_closed')); job.free();
  }
  for (const [mappings, code] of [[[{...mapping,producer:'missing'}],'unknown_remote_state_mapping'], [[mapping,{...mapping,producer:'consumer'}],'ambiguous_remote_state_mapping']]) {
    const job = binding.Generation.named(mapped, JSON.stringify({remote_state_mappings:mappings}));
    try {
      assert.throws(() => { while(job.step(4096) === undefined) {} }, invalid(code));
      assert.throws(() => job.step(1), invalid('generation_closed'));
    } finally { job.free(); }
  }
  for (const create of [options => binding.generate_named(mapped, options), options => binding.Generation.named(mapped, options)]) {
    assert.throws(() => create(' '.repeat(65537)), invalid('resource_limit'));
    assert.throws(() => create(JSON.stringify({remote_state_mappings:Array(257).fill(mapping)})), invalid('resource_limit'));
  }
  for (const named of [false, true]) {
    for (const format of ['svg', 'html']) {
      for (const selection of [{}, {modules:[named ? 'a:module.app' : 'module.app']}, {focus:(named ? 'a:' : '') + 'module.app.terraform_data.item'}]) {
        const options = JSON.stringify({format, ...selection, html_diagnostics:format === 'html', html_semantic_diagnostics:format === 'html'});
        const create = () => named ? binding.Generation.named(inputs, options) : new binding.Generation(json, options);
        const expected = named ? binding.generate_named(inputs, options) : binding.generate(json, options);
        for (const units of [1, 4096]) {
          const job = create(), stages = [];
          try {
            assert.equal(job.stage(), 'parsing');
            for (const bad of [0, 4097, 1.5, NaN, Infinity, -1, 4294967297]) {
              assert.throws(() => job.step(bad), invalid('invalid_options'));
              assert.throws(() => job.step_with_progress(bad, () => stages.push('bad')), invalid('invalid_options'));
            }
            let actual, steps = 0;
            do {
              actual = job.step_with_progress(units, stage => { stages.push(stage); throw new Error('ignored observer error'); });
              assert.ok(++steps < 1000000);
            } while (actual === undefined);
            assert.equal(actual, expected);
            assert.equal(stages[0], 'parsing');
            assert.equal(stages.at(-1), 'output');
            assert.equal(job.stage(), 'output');
            assert.ok(stages.indexOf('selection') < stages.indexOf('placement'));
            assert.ok(stages.indexOf('placement') < stages.indexOf('routing'));
            assert.ok(stages.every(stage => ['parsing','selection','placement','routing','output'].includes(stage)));
            assert.throws(() => job.step(1), invalid('generation_closed'));
          } finally { job.free(); }
        }
        const cancelled = create();
        cancelled.step(1); cancelled.cancel(); cancelled.cancel();
        assert.throws(() => cancelled.step(1), invalid('generation_closed'));
        cancelled.free();
        const retry = create();
        try { let result; do { result = retry.step(4096); } while (result === undefined); assert.equal(result, expected); }
        finally { retry.free(); }
      }
    }
  }
  for (const [value, code] of [
    [[], 'empty_inputs'],
    [[{state:'a',json},{state:'a',json}], 'duplicate_state_name'],
    [[{state:'a:b',json}], 'invalid_state_name'],
    [['a','b'].map(state => ({state,json:' '.repeat(1024*1024+1)})), 'resource_limit'],
  ]) assert.throws(() => binding.Generation.named(JSON.stringify(value), '{}'), invalid(code));
  assert.throws(() => binding.Generation.named(inputs, ' '.repeat(65537)), invalid('resource_limit'));
  assert.throws(() => binding.Generation.named(' '.repeat(2*1024*1024*6+16385), '{}'), error => JSON.parse(String(error)).reason === 'input');
  const failed = binding.Generation.named(JSON.stringify([{state:'a',json:'invalid secret'}]), '{}');
  try {
    assert.throws(() => failed.step(4096), invalid('invalid_json'));
    assert.throws(() => failed.step(1), invalid('generation_closed'));
  } finally { failed.free(); }
  const structure = JSON.stringify({format_version:'1.2', resource_changes:[], extra:Array(17000).fill(0)});
  const bounded = binding.Generation.named(JSON.stringify(['a','b'].map(state => ({state,json:structure}))), '{}');
  try {
    assert.throws(() => bounded.step(4096), error => JSON.parse(String(error)).reason === 'structure');
    assert.throws(() => bounded.step(1), invalid('generation_closed'));
  } finally { bounded.free(); }
};
