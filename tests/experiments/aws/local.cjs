const fs = require('node:fs');
module.exports = patch => {
  const body=fs.readFileSync(__dirname+'/ordering.rs','utf8');
  patch('../layout.rs',"impl<'a> Layout<'a> {",body+"\nimpl<'a> Layout<'a> {");
  const call='pipeline::route_step(graph, &mut placed).await;';
  patch('../layout.rs',call,'reorder(graph,&mut placed.layout,false);\n        '+call);
};
