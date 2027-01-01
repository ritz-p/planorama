'use strict';

const {rules} = require('./action-risk.cjs');
const path = require('node:path');

function exclusions(text) {
  const result=[];
  let current;
  for (const line of text.replace(/^\uFEFF/,'').split(/\r?\n/)) {
    if (/^\s*(?:#.*)?$/.test(line)) continue;
    if (/^\s*\[\[exclude\]\]\s*(?:#.*)?$/.test(line)) {
      current={};
      result.push(current);
      continue;
    }
    const match=line.match(/^\s*(address|reason|rule)\s*=\s*("(?:[^"\\]|\\.)*"|'[^']*')\s*(?:#.*)?$/);
    if (!current || !match || Object.hasOwn(current,match[1])) throw Error('Invalid exclusion');
    const value=match[2].startsWith('"') ? JSON.parse(match[2]) : match[2].slice(1,-1);
    if (!value.trim() || /[\x00-\x1f\x7f]/.test(value)) throw Error('Invalid exclusion value');
    current[match[1]]=value;
  }
  for (const entry of result) {
    if (!entry.reason || !(entry.address || entry.rule) ||
        (entry.rule && !Object.hasOwn(rules,entry.rule))) throw Error('Invalid exclusion selector');
  }
  return result;
}

function locations(source) {
  const lines=[];
  let depth=0, line=1, changes=false;
  for (const token of source.matchAll(/"(?:\\.|[^"\\])*"|[{}\[\]\n]/g)) {
    const value=token[0];
    if (value==='\n') line++;
    else if (value.startsWith('"')) {
      if (depth===1) changes=JSON.parse(value)==='resource_changes';
    } else if (value==='{' || value==='[') {
      if (changes && depth===2 && value==='{') lines.push(line);
      depth++;
    } else {
      depth--;
      if (depth===1) changes=false;
    }
  }
  return lines;
}

function sarif(findings,workspace,file,source) {
  const relative=path.relative(workspace,file);
  if (!relative || relative==='..' || relative.startsWith('..'+path.sep) || path.isAbsolute(relative)) {
    throw Error('SARIF requires a plan inside the workspace');
  }
  const uri=relative.split(path.sep).map(encodeURIComponent).join('/');
  const lines=locations(source);
  const descriptors=Object.entries(rules).map(([id,[severity,text]])=>({
    id:'planorama/'+id,shortDescription:{text},properties:{precision:'high',tags:['infrastructure',severity]}
  }));
  const results=findings.map(({index,rule,severity,reason,status})=>({
    ruleId:'planorama/'+rule,level:severity==='critical'?'error':severity==='unknown'?'note':'warning',
    message:{text:reason+' ('+status+', resource_changes index '+(index??'unavailable')+')'},
    locations:[{physicalLocation:{artifactLocation:{uri},region:{startLine:lines[index]??1}}}]
  }));
  return {version:'2.1.0',$schema:'https://json.schemastore.org/sarif-2.1.0.json',
    runs:[{tool:{driver:{name:'Planorama',rules:descriptors}},results}]};
}

module.exports={exclusions,sarif};
