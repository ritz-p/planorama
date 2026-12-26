const fs = require('node:fs');
const path = require('node:path');
const {createHash} = require('node:crypto');
const {execFileSync} = require('node:child_process');

const maxBuffer = 128 * 1024 * 1024;
function download(url) {
  return execFileSync('curl', ['-q', '--proto', '=https', '--proto-redir', '=https',
    '--fail', '--silent', '--location', '--max-time', '120', '--max-filesize', String(maxBuffer), url], {maxBuffer});
}

function install(destination, env, fetchArchive = download) {
  const pinned = env.PLANORAMA_BINARY_VERSION==='bundled';
  const version = pinned ? 'v0.2.1' : env.PLANORAMA_BINARY_VERSION;
  const file = env.PLANORAMA_BINARY_PATH;
  if (pinned && env.PLANORAMA_BINARY_SHA256) throw Error('The bundled version already pins a digest');
  const expected = pinned ? 'b611a20e0a9b57c2f8a290b3b4a19d62def4a9c3e619c2395485a185ca6c907d' : env.PLANORAMA_BINARY_SHA256;
  if (Boolean(version) === Boolean(file) || !/^[a-fA-F0-9]{64}$/.test(expected || '')) {
    throw Error('Choose binary-path or binary-version and pin binary-sha256');
  }
  if (version && (!/^v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(version)
      || process.platform !== 'linux' || process.arch !== 'x64')) {
    throw Error('Expected a stable vX.Y.Z release on Linux x64');
  }
  const stem = 'planorama-' + version + '-x86_64-unknown-linux-gnu';
  const data = file ? fs.readFileSync(path.resolve(env.GITHUB_WORKSPACE,file))
    : fetchArchive('https://github.com/ritz-p/planorama/releases/download/' + version + '/' + stem + '.tar.gz');
  if (createHash('sha256').update(data).digest('hex') !== expected.toLowerCase()) throw Error('CLI digest mismatch');
  const bytes = file ? data : execFileSync('tar', ['-xzOf','-',stem + '/planorama'], {input:data,maxBuffer});
  if (!bytes.length) throw Error('Missing executable');
  fs.writeFileSync(destination, bytes, {flag:'wx',mode:0o700});
}

module.exports = {install};
if (require.main === module) {
  try { install(process.argv[2], process.env); }
  catch {
    console.error('Could not verify the prebuilt CLI. Check the binary source, supported platform and pinned SHA-256.');
    process.exitCode = 1;
  }
}
