const fs = require('node:fs');
module.exports = patch => {
  const body=fs.readFileSync(__dirname+'/ordering.rs','utf8');
  patch('../layout.rs',"impl<'a> Layout<'a> {",body+"\nimpl<'a> Layout<'a> {");
  const call='super::locality::refine_step(graph, &mut placed.layout).await;';
  patch('pipeline.rs',call,call+'\n    super::reorder(graph,&mut placed.layout,false);');
};
