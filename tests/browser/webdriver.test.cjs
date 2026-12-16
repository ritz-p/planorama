const { test } = require('node:test');
const assert = require('node:assert/strict');
const { mkdtempSync, writeFileSync, rmSync } = require('node:fs');
const { tmpdir } = require('node:os');
const { join } = require('node:path');
const { pathToFileURL } = require('node:url');
const { Driver, wait } = require('./webdriver.cjs');
const { ViewerTests } = require('./viewer.cjs');

test('offline monitor detects attempted HTTP(S) and severe console errors; cleanup follows failure', async () => {
  const directory = mkdtempSync(join(tmpdir(), 'planorama-monitor-'));
  let driver;
  try {
    driver = await Driver.start();
    driver.execute_cdp_cmd('Network.enable', {});
    driver.execute_cdp_cmd('Network.emulateNetworkConditions', { offline: true, latency: 0, downloadThroughput: 0, uploadThroughput: 0 });
    const file = join(directory, 'probe.html');
    writeFileSync(file, '<!doctype html><title>Monitor probe</title>');
    driver.get(pathToFileURL(file).href);
    const suite = new ViewerTests(driver, directory);
    suite.check_logs();
    driver.execute_script('console.error("deliberate severe error")');
    assert.throws(() => suite.check_logs(), /deliberate severe error/);
    for (const protocol of ['http', 'https']) {
      driver.execute_script('window.probeDone=false; fetch(arguments[0]).catch(()=>{}).finally(()=>window.probeDone=true)', protocol + '://example.invalid/probe');
      wait(() => driver.execute_script('return window.probeDone'), 'offline request rejection');
      driver.get_log('browser');
      assert.throws(() => suite.check_logs(), /example.invalid/);
    }
    assert.throws(() => wait(() => false, 'deliberate condition failure', 50), /Timed out waiting/);
  } finally {
    try { if (driver) await driver.quit(); }
    finally { rmSync(directory, { recursive: true, force: true }); }
  }
  assert.ok(driver.process.exitCode !== null || driver.process.signalCode !== null);
});

test('ChromeDriver retries a port conflict once after draining output and propagates other failures', async () => {
  const { EventEmitter } = require('node:events');
  const busy = 'bind() failed: Address already in use';
  const driver = new Driver();
  const children = [];
  const launch = (...events) => () => {
    const child = new EventEmitter();
    child.stdout = new EventEmitter();
    child.stderr = new EventEmitter();
    children.push(child);
    const entry = events.shift();
    assert.ok(entry, 'unexpected launch');
    queueMicrotask(() => {
      if (entry instanceof Error) return child.emit('error', entry);
      if (entry === 'ready') {
        child.stdout.emit('data', 'ChromeDriver was started successfully on port 4251.');
        return;
      }
      const [code, message] = entry;
      child.emit('exit', code);
      child.stderr.emit('data', message.slice(0, 8));
      child.stderr.emit('data', message.slice(8));
      child.emit('close', code);
    });
    return child;
  };
  assert.equal(await driver.launchChromeDriver(launch([1, busy], 'ready')), 4251);
  assert.equal(children.length, 2);
  assert.equal(driver.process, children[1]);
  await assert.rejects(driver.launchChromeDriver(launch([1, busy], [1, busy])), /Address already in use/);
  await assert.rejects(driver.launchChromeDriver(launch([1, 'invalid flag'])), /invalid flag/);
  await assert.rejects(driver.launchChromeDriver(launch([2, busy])), /exited 2/);
  await assert.rejects(driver.launchChromeDriver(launch(new Error('spawn failed'))), /spawn failed/);
  assert.equal(children.length, 7);
});
