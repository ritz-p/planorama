const fs = require('node:fs');
module.exports = patch => {
  const body=fs.readFileSync(__dirname+'/compress.rs','utf8');
  patch('containers.rs','pub(super) fn place_with_heights(',body+'\npub(super) fn place_with_heights(');
  const anchor='for &child in &children[node] {';
  patch('containers.rs',anchor,
    'let (width,height)=if children[node].is_empty(){(width,height)}else{compress(&children[node],&sizes,&mut offsets,&relationships,padding,false)};\n'+anchor);
};
