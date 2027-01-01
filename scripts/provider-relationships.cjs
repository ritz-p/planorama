const {execFileSync}=require('node:child_process');

function sample(source,[type,path,endpoint],parent='parent',child='child') {
  const data=endpoint.startsWith('data.');
  const target=endpoint.replace(/^data\./,'');
  const from=endpoint+'.'+parent, to=type+'.'+child;
  const field=target==='proxmox_node_config'?'node_name':'id';
  const expressions=path.split('.').reduceRight((value,key,i)=>
    i?[{[key]:value}]:{[key]:value},{references:[from+'.'+field,from]});
  const row=(address,type,name,lookup)=>({address,type,name,mode:lookup?'data':'managed',
    provider_name:'registry.terraform.io/'+source,
    change:{actions:[lookup?'read':'create'],after:{},after_unknown:{id:true}}});
  const input={format_version:'1.2',resource_changes:[row(from,target,parent,data),row(to,type,child,false)],
    configuration:{root_module:{resources:[{address:to,mode:'managed',type,name:child,expressions}]}}};
  return {input,from,to};
}

function checkLink(content,{from,to},kind) {
  const metadata=content.match(/<metadata id="architecture-relationships">([^<]*)<\/metadata>/);
  const links=JSON.parse((metadata?.[1] || '[]').replaceAll('&quot;','"').replaceAll('&amp;','&'));
  const id=address=>'terraform:'+Buffer.from(address).toString('hex')+'-current';
  const [edge]=links;
  if (links.length!==1 || edge.from!==id(from) || edge.to!==id(to) || edge.kind!==kind ||
      !edge.provenance?.some(p=>p.kind==='reference' && p.from===from && p.to===to)) {
    throw Error('Expected '+kind+' reference from '+from+' to '+to);
  }
}

function verifyRules(entry,binary) {
  for (const rule of entry.rules) {
    const pair=sample(entry.source,rule);
    for (const format of ['svg','html']) {
      const content=execFileSync(binary,['-','--format',format,'-o','-'],{
        encoding:'utf8',input:JSON.stringify(pair.input),maxBuffer:16*1024*1024,stdio:'pipe'});
      checkLink(content,pair,entry.parents.includes(rule)?'containment':'dependency');
      if (!content.includes(rule[3])) throw Error('Missing '+format+' role '+rule.join(' / '));
    }
  }
}

module.exports={checkLink,sample,verifyRules};
