const fs = require('node:fs');
module.exports = patch => {
  const file='routing_shared/spacing/reroute.rs';
  const body=fs.readFileSync(__dirname+'/repair.rs','utf8');
  patch(file,'fn bundled(',body+'\nfn bundled(');
  patch(file,'    let mut order = Vec::new();','    repair(graph,layout).await;\n    let mut order = Vec::new();');
};
