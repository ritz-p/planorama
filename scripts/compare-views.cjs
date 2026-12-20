'use strict';

const fs = require('node:fs');
const path = require('node:path');
const {execFileSync} = require('node:child_process');
const {gzipSync} = require('node:zlib');
const {pathToFileURL} = require('node:url');

const output = 'output/view-comparison';
const gallery = [
  ['helm_release','dashboard','hashicorp/helm'],
  ['github_repository','playground','integrations/github'],
  ['datadog_monitor','latency','datadog/datadog'],
  ['snowflake_database','analytics','snowflakedb/snowflake'],
  ['oci_core_vcn','sandbox','oracle/oci'],
  ['docker_container','frontend','kreuzwerker/docker'],
  ['vsphere_virtual_machine','worker','vmware/vsphere'],
  ['openstack_compute_instance_v2','batch','terraform-provider-openstack/openstack'],
  ['alicloud_instance','compute','aliyun/alicloud'],
  ['okta_group','operators','okta/okta']
];

const multi=['application-a','application-b','shared-services'].flatMap(s=>['--state',s+'=examples/multi-account/'+s+'.json']);
for(const s of ['application-a','application-b'])multi.push('--remote-state',s+':module.application.data.terraform_remote_state.shared=shared-services');
multi.push('--remote-state','application-b:data.terraform_remote_state.peer=application-a');
const cases=[
 ['入れ子とモジュール',['examples/plan.json'],'module.app.aws_instance.web[0]','module.app'],
 ['Google Shared VPC',['examples/google/shared.json'],'google_compute_instance.worker'],
 ['混在プロバイダ',['tests/fixtures/mixed-platforms-plan.json'],'digitalocean_loadbalancer.public'],
 ['複数アカウント',multi,'application-a:module.application.aws_autoscaling_group.app','application-a:module.application'],
 ['複数 state',['--state','consumer=tests/fixtures/multi/consumer.json','--state','network=tests/fixtures/multi/producer.json','--remote-state','consumer:data.terraform_remote_state.network=network'],'consumer:aws_instance.app'],
 ['独立した10件',['output/view-comparison/gallery.json'],'github_repository.playground']
];

function views(focus, moduleName) {
  const options = [
    ['全体',[]], ['概要',['--view','overview']], ['ネットワーク',['--view','network']],
    ['依存',['--view','dependency']], ['変更',['--view','changes']],
    ['1ホップ',['--focus',focus]], ['変更のみ',['--changed-only']],
    ['レビュー用プリセット',['--config','examples/planorama.toml','--preset','review']]
  ];
  if (moduleName) options.push(['モジュール',['--modules',moduleName]]);
  return options;
}

function galleryPlan() {
  return {format_version:'1.2',terraform_version:'1.9.8',
    resource_changes:gallery.map(([type,name,source]) => ({
      address:type+'.'+name,mode:'managed',type,name,provider_name:'registry.terraform.io/'+source,
      change:{actions:['create'],before:null,after:{}}
    }))};
}

function scaled(width,height) {
  const ratio = Math.min(1280/width,720/height,1);
  return {w:width,h:height,fit:Math.round(100*ratio),ratio};
}

function dimensions(svg) {
  const match = svg.match(/<svg\b[^>]*\bwidth="(\d+)" height="(\d+)"/);
  if (!match || !Number(match[1]) || !Number(match[2])) throw Error('Unexpected SVG size');
  return scaled(Number(match[1]),Number(match[2]));
}

function edgeCount(svg) {
  const records = [...svg.matchAll(/<metadata id="[^"]*architecture-relationships">([\s\S]*?)<\/metadata>/g)];
  if (!records.length) throw Error('Missing relationship metadata');
  const decode = value => value.replaceAll('&quot;','"').replaceAll('&lt;','<')
    .replaceAll('&gt;','>').replaceAll('&apos;',"'").replaceAll('&amp;','&');
  const local = records.reduce((n,match) => n+JSON.parse(decode(match[1])).length,0);
  return local + [...svg.matchAll(/<path\b[^>]*\bdata-cross-state="true"/g)].length;
}

function positions(layout) {
  return new Map(layout.resource_geometry.records.filter(r=>r.bounds).map(r=>[
    JSON.stringify([r.identity.state,r.identity.address,r.identity.mode,r.identity.deposed]),
    [r.bounds.x,r.bounds.y]
  ]));
}

function movement(previous, current) {
  let common=0, changed=0;
  const omitted=[];
  for (const [id,[x,y]] of previous) {
    const point = current.get(id);
    if (!point) { omitted.push(JSON.parse(id)); continue; }
    common++;
    if (point[0]!==x || point[1]!==y) changed++;
  }
  return {shift:changed+'/'+common,hidden:omitted.length,omitted};
}

function render(binary,args,stem,format) {
  const file=stem+'.'+format;
  const start=performance.now();
  execFileSync(binary,[...args,'--format',format,'-o',file],{stdio:'pipe'});
  const ms=Math.round(performance.now()-start);
  return {[format]:fs.readFileSync(file,'utf8'),[format+'Ms']:ms};
}

function compare(binary,name,trials,index) {
  const rows=[];
  let original;
  for (const [number,[mode,cli]] of trials.entries()) {
    const stem=path.join(output,index+'-'+number);
    const row={mode,stem,command:['planorama',...cli].join(' '),
      ...render(binary,cli,stem,'svg'), ...render(binary,cli,stem,'html')};
    Object.assign(row,dimensions(row.svg));
    if (mode==='概要') {
      row.note=row.svg.match(/>(\d+ nodes? · \d+ edges? omitted)/)?.[1] ?? 'サービス単位の件数';
      row.edges=0;
    } else {
      const file=stem+'.layout.json';
      execFileSync(binary,[...cli,'--format','svg','--layout-diagnostics-json',file,'-o','-'],{stdio:'ignore'});
      const layout=JSON.parse(fs.readFileSync(file,'utf8'));
      const current=positions(layout);
      if (!original) original=current;
      Object.assign(row,movement(original,current));
      if (layout.limits.pair_metrics_complete) row.metrics=layout.summary.visible_straight_sections;
      row.edges=edgeCount(row.svg);
      row.note=current.size+' 件（座標あり）';
    }
    rows.push(row);
  }
  return {name,rows};
}

function placements(svg) {
  if (edgeCount(svg)!==0) throw Error('Placement trials require independent resources');
  const cards=svg.match(/<g id="resource-[\s\S]*?\n<\/g>/g);
  if (cards?.length!==gallery.length) throw Error('Unexpected gallery markup');
  const groups=[['alicloud','oci','openstack','vsphere'],['docker','helm','github'],['datadog','snowflake','okta']];
  return [['縦1列',1],['横1列',cards.length],['3列',3],['種類別',4]].map(([name,cols]) => {
    const grouped=name==='種類別', used=new Set();
    const width=cols*420+30, height=(grouped?groups.length:Math.ceil(cards.length/cols))*146+40;
    const body=cards.map((card,i)=>{
      const type=card.match(/data-terraform-address="(\w+?)_/)[1];
      const y=grouped?groups.findIndex(g=>g.includes(type)):Math.floor(i/cols);
      const x=grouped?groups[y]?.indexOf(type):i%cols;
      const [,left,top,w,h]=card.match(/<rect x="(\d+)" y="(\d+)" width="(\d+)" height="(\d+)"/);
      if (y<0 || x<0 || used.has(y*cols+x) || w>420 || h>146) throw Error('Gallery grid no longer fits');
      used.add(y*cols+x);
      return '<g transform="translate('+(25+420*x-left)+' '+(25+146*y-top)+')">'+card+'</g>';
    }).join('');
    const diagram='<svg xmlns="http://www.w3.org/2000/svg" width="'+width+'" height="'+height+
      '" viewBox="0 0 '+width+' '+height+'" font-family="system-ui">'+body+'</svg>';
    return {mode:name+'・試作',...scaled(width,height),edges:0,svg:diagram,
      html:'<!doctype html><meta charset="utf-8"><style>svg{max-width:100%;height:auto}</style>'+diagram,
      command:'元のカード10件を再配置した静的な試作です。既定の外枠と凡例は省略しています。',
      note:'10 件（独立）'};
  });
}

async function measure(data) {
  const {Driver}=require('../tests/browser/webdriver.cjs');
  const {inspectPresentation}=require('./presentation-quality.cjs');
  const driver=await Driver.start();
  try {
    for (const group of data) {
      for (const [i,row] of group.rows.entries()) {
        const file=row.stem ? row.stem+'.svg' : path.join(output,'placement-'+i+'.svg');
        if (!row.stem) fs.writeFileSync(file,row.svg);
        driver.get(pathToFileURL(path.resolve(file)).href);
        const sizes=driver.execute_script('return [...document.querySelectorAll("text")].map(t=>parseFloat(getComputedStyle(t).fontSize))');
        if (!sizes.length) throw Error('No SVG text found');
        row.minFont=Math.round(Math.min(...sizes)*row.ratio*10)/10;
        if (!row.stem || row.mode==='概要') continue;
        const report=driver.execute_script('return ('+inspectPresentation.toString()+')();');
        if (report.counts.text && report.counts.frames && report.limits.complete) row.findings=report.findings.length;
      }
    }
  } finally { await driver.quit(); }
}

async function main() {
  const binary=path.resolve(process.env.PLANORAMA_BIN || 'target/release/planorama');
  fs.mkdirSync(output,{recursive:true});
  fs.writeFileSync(path.join(output,'gallery.json'),JSON.stringify(galleryPlan()));
  const data=cases.map(([name,args,focus,moduleName],i)=>{
    const trials=views(focus,moduleName).map(([mode,options])=>[mode,[...args,...options]]);
    return compare(binary,name,trials,i);
  });
  const rows=data.at(-1).rows;
  rows.push(...placements(rows[0].svg));
  data.push(compare(binary,'Azure Private DNS の変更前後',[
    ['変更前',['examples/azurerm/private-dns/before.json']],
    ['変更後',['examples/azurerm/private-dns/after.json']]
  ],data.length));
  if (process.argv.includes('--measure')) await measure(data);
  const payload=gzipSync(JSON.stringify(data)).toString('base64');
  const html=fs.readFileSync(path.join(__dirname,'view-comparison.html'),'utf8');
  fs.writeFileSync(path.join(output,'index.html'),html.replace('PAYLOAD',payload));
  console.log(output+'/index.html');
}

module.exports={views,positions,movement,edgeCount,galleryPlan,placements,dimensions};
if (require.main===module) main().catch(e=>{ console.error(e.message); process.exitCode=1; });
