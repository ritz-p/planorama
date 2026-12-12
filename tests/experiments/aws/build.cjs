const fs = require('node:fs');
const path = require('node:path');
const {execFileSync:exec} = require('node:child_process');

function build(dest, experiments) {
  const root=path.resolve(dest);
  if (fs.existsSync(root)) throw Error('Use a new directory');
  exec('git',['clone','--quiet','--local','--no-hardlinks','--single-branch','.',root]);
  function patch(file,from,to) {
    const target=path.join(root,'src/layout',file);
    const text=fs.readFileSync(target,'utf8');
    if (text.split(from).length!==2) throw Error('Unexpected anchor in '+file);
    fs.writeFileSync(target,text.replace(from,()=>to));
  }
  for (const experiment of experiments) {
    require('./'+experiment+'.cjs')(patch);
  }
  exec('cargo',['fmt','--all'],{cwd:root});
  exec('cargo',['build','--release','--locked','--bin','planorama'],{cwd:root,stdio:'inherit'});
}

if (require.main===module) {
  const [dest,...experiments]=process.argv.slice(2);
  if (!dest || !experiments.length || experiments.some(id=>!['repair','local','anneal','bundled','partial','independent','compact','adaptive'].includes(id))) throw Error('Expected NEW_DIRECTORY EXPERIMENT...');
  build(dest,experiments);
}
