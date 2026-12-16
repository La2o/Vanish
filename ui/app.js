'use strict';
const $ = id => document.getElementById(id);
const all = selector => [...document.querySelectorAll(selector)];
const invoke = window.__TAURI__.core.invoke;
const paths = {
  clock:'M4 5V2M4 5h4M4 5a9 9 0 1 1-1 10M12 7v5l3 2',
  shield:'M12 2L4 5v6q0 7 8 11 8-4 8-11V5zM8 12l3 3 5-6',
  disk:'M4 5h16l2 9v5H2v-5zM2 14h20M6 16.5h.1M10 16.5h.1',
  folder:'M2 6q0-2 2-2h6l2 3h8q2 0 2 2v9q0 2-2 2H4q-2 0-2-2z',
  plus:'M12 5v14M5 12h14', close:'M6 6l12 12M6 18L18 6',
  search:'M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0M15 15l6 6',
  info:'M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M12 11v5M12 8h.01',
  scan:'M3 9V4h5M16 4h5v5M3 15v5h5M16 20h5v-5M2 12h20',
  file:'M5 3h9l5 5v13H5zM14 3v6h5M9 13h6M9 17h4',
  image:'M3 4h18v16H3zM3 17l6-6 5 5 3-3 4 4M16 8h.1',
  video:'M3 5h13v14H3zM16 10l5-3v10l-5-3z',
  audio:'M9 17V5l11-2v12M9 17a3 3 0 1 1-6 0 3 3 0 1 1 6 0M20 15a3 3 0 1 1-6 0 3 3 0 1 1 6 0',
};
function icon(name) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg','svg');
  svg.setAttribute('viewBox','0 0 24 24');
  svg.setAttribute('aria-hidden','true');
  svg.setAttribute('class','icon');
  const p = document.createElementNS(svg.namespaceURI,'path');
  p.setAttribute('d',paths[name]);
  svg.append(p);
  return svg;
}
all('[data-icon]').forEach(el=>el.prepend(icon(el.dataset.icon)));
function el(tag,css,text) {
  const node=document.createElement(tag);
  if(css) node.className=css;
  if(text!=null) node.textContent=text;
  return node;
}
const fmt=n=>n.toLocaleString('en-US');
function size(n) {
  const i=n?Math.min(5,Math.floor(Math.log10(n)/3)):0;
  return +(n/1000**i).toFixed(2)+' '+['B','KB','MB','GB','TB','PB'][i];
}
const count=n=>fmt(n)+(n===1?' file':' files');
const nameOf=p=>p.split(/[\\/]/).pop()||p;
let data, sample=true, mode='disk',target=0,tab='all',offset=0,seq=0,chosen=[],timer;
let planAfterScan=false;
function home(show){
  $('home').hidden=!show;
  for(const key of ['simulator','newScan','recoveryBtn','badge','homeBtn'])$(key).hidden=show;
  window.scrollTo(0,0);
}
$('homeBtn').onclick=()=>home(true);
$('begin').onclick=()=>setup(false);
$('beginPlan').onclick=()=>setup(false,true);
$('beginHistory').onclick=()=>$('past').click();
$('beginRecovery').onclick=()=>$('recoveryBtn').click();
$('example').onclick=()=>load(null).catch(e=>details('Unable to load example',[['Error',String(e)]]));
function error(message){
  $('error').hidden=!message;
  $('error').textContent=message;
}
function details(title,pairs){
  $('detailsTitle').textContent=title;
  $('detailBody').replaceChildren();
  for(const [label,value] of pairs) $('detailBody').append(el('h3','',label),el('p','',value));
  $('details').showModal();
}
function drawChart(fraction){
  const svg=$('meter');
  svg.replaceChildren();
  for(let i=0;i<100;i++){
    const tick=document.createElementNS(svg.namespaceURI,'path');
    tick.setAttribute('d','M100 6V25');
    tick.setAttribute('transform','rotate('+i*3.6+' 100 100)');
    tick.setAttribute('stroke',fraction==null?'#405853':i<Math.round(fraction*100)?'#53E5B4':'#FFA27F');
    tick.setAttribute('stroke-width','3.7');
    svg.append(tick);
  }
  $('percent').textContent=fraction==null?'—':fraction>0.99&&fraction<1?'>99%':fraction>0&&fraction<0.01?'<1%':Math.round(fraction*100)+'%';
}
function renderSources(lost) {
  $('roots').replaceChildren();
  data.sources.forEach((s,i)=>{
    const btn=el('button','root');
    btn.disabled=mode==='disk'&&s.disk==null;
    btn.setAttribute('aria-pressed',lost.includes(i));
    const text=el('div','label');
    const label=mode==='disk'&&s.disk!=null?'Disk '+s.disk+'  ·  '+nameOf(s.path):nameOf(s.path);
    text.append(el('b','',label),el('small','',s.path));
    const note=el('div','sizes');
    note.append(el('b','',size(s.bytes)),el('small','',count(s.files)));
    const symbol=el('div','symbol');
    symbol.append(icon(mode));
    btn.append(symbol,text,note);
    btn.title=s.path;
    btn.onclick=()=>{target=i;reset()};
    $('roots').append(btn);
  });
}
function row(r){
  const btn=el('button','grid row');
  const file=el('div','filename');
  const name=nameOf(r.path);
  const type=/\.(png|jpe?g|tif|raw|dng|psd|webp)$/i.test(name)?'image':/\.(mp4|mov|mkv|avi)$/i.test(name)?'video':/\.(wav|mp3|flac)$/i.test(name)?'audio':'file';
  const square=el('span','symbol '+type);
  square.append(icon(type));
  const label=el('div','label');
  label.append(el('b','',name),el('small','',r.path.slice(0,-name.length)));
  file.append(square,label);
  const status=el('span','status '+(r.matching_path?'good':'bad'),r.matching_path?'Copy found':'At risk');
  btn.append(file,el('span','',size(r.bytes)),status,el('span','copy',r.matching_path||'—'));
  btn.title=r.path;
  btn.onclick=()=>details('File details',[['Original file',r.path],['Size',fmt(r.bytes)+' bytes'],['Matching copy',r.matching_path||'No match in the remaining scanned files.']]);
  return btn;
}
async function refresh(){
  const id=++seq;
  try{
    const filter={query:$('query').value,matched:tab==='all'?null:tab==='safe',offset};
    const {summary:s,rows,total}=await invoke('report',{target,mode,filter});
    if(id!==seq)return;
    error('');
    renderSources(s.lost_sources);
    const disk=mode==='disk';
    $('description').textContent=disk?'Choose a drive to see what would happen if it stopped working.':'Compare one folder with the others, even on the same drive.';
    all('[data-mode]').forEach(b=>b.setAttribute('aria-pressed',b.dataset.mode===mode));
    all('[data-tab]').forEach(b=>b.setAttribute('aria-pressed',b.dataset.tab===tab));
    const source=data.sources[target];
    $('scenario').textContent=disk?'If drive '+source.path.slice(0,2)+' failed':'If you lost '+nameOf(source.path);
    $('scenario').title=source.path;
    const matched=s.bytes-s.unmatched_bytes;
    drawChart(s.bytes?matched/s.bytes:null);
    $('safe').textContent=size(matched);
    $('risk').textContent=size(s.unmatched_bytes);
    $('unique').textContent=size(s.unique_missing_bytes);
    $('advice').textContent=!s.affected?'No files could be checked here.':s.unmatched?
      'We couldn’t find another copy of '+count(s.unmatched)+' in the folders checked. Choose “At risk” to see which ones.':
      'Every file checked here had another copy. Open a few copies to make sure they work.';
    $('safeCount').textContent=count(s.affected-s.unmatched);
    $('riskCount').textContent=count(s.unmatched);
    $('count').textContent=fmt(total);
    $('rows').replaceChildren(...rows.map(row));
    if(!rows.length)$('rows').append(el('p','empty',s.affected?'No files match this filter.':'No readable files in this selection.'));
    $('prev').disabled=offset===0;
    $('next').disabled=offset+rows.length>=total;
    $('range').textContent=fmt(offset+1)+'–'+fmt(offset+rows.length)+' of '+fmt(total);
    document.querySelector('.pager').hidden=total<=60;
    const w=$('warnings');
    w.replaceChildren();
    if(data.skipped){
      const skipped=el('button','link',fmt(data.skipped)+' skipped entries · Review');
      skipped.onclick=()=>details('Skipped entries (first 100)',data.issues.map(i=>[i.reason,i.path]));
      w.append(skipped);
    }
    if(s.uncertain)w.append(el('span','',s.uncertain+' unmapped sources excluded.'));
    if(disk&&s.lost_sources.length+s.uncertain===data.sources.length)w.append(el('span','','Only one drive was checked. Choose Edit folders to add a backup drive, or By folder to compare folders on this drive.'));
    if(!disk&&data.sources.some(v=>v.disk==null))w.append(el('span','','Some disks could not be identified. Folder matches do not establish disk independence.'));
    w.hidden=!w.childElementCount;
  }catch(e){if(id===seq)error(String(e))}
}
function reset(){
  offset=0;
  $('query').value='';
  tab='all';
  refresh();
}
async function load(roots){
  seq++;
  const info=await invoke('inventory',{roots,tracked:$('track').checked,full:$('full').checked});
  activateScan(info,roots===null);
}
function activateScan(info,demo){
  home(false);
  seq++;
  data=info;
  sample=demo;
  $('saveInventory').hidden=sample;
  $('badge').textContent=sample?'Sample data':data.historical?'Past snapshot':'Local scan';
  $('rescan').hidden=sample;
  $('planner').disabled=data.historical;
  const snap=data.snapshot;
  $('scanSummary').textContent=sample?'Explore three sample disks':data.historical?
    'Historical snapshot · '+new Date(snap.time).toLocaleString()+' · Rescan to plan a backup':
    snap?'Scan #'+snap.id+'  ·  '+fmt(snap.reused)+' unchanged files skipped  ·  '+size(snap.bytes_read)+' read':'One-time check · no history saved';
  $('badge').classList.toggle('local',!sample);
  $('edit').textContent=sample?'Use my folders':'Edit folders';
  const index=data.sources.findIndex(s=>s.disk!=null);
  target=Math.max(0,index);
  mode=index<0?'folder':'disk';
  document.querySelector('[data-mode=disk]').disabled=index<0;
  reset();
}
function listChosen(){
  $('folderHelp').textContent=!chosen.length?'Choose the folder you care about, such as Pictures.':
    chosen.length===1?'Now add a folder on a different drive, such as a USB drive. You can also scan just this folder to save a file list.':
    'Ready to compare. Vanish checks the files you chose without changing them.';
  $('add').lastChild.textContent=chosen.length?'Add another folder':'Choose a folder';
  $('chosen').replaceChildren();
  chosen.forEach((p,i)=>{
    const line=el('div','chosen');
    const remove=el('button','plain');
    remove.append(icon('close'));
    remove.setAttribute('aria-label','Remove '+p);
    remove.onclick=()=>{chosen.splice(i,1);listChosen()};
    line.append(el('span','',p),remove);
    $('chosen').append(line);
  });
  $('start').disabled=!chosen.length;
}
function setup(edit,plan=false){
  planAfterScan=plan;
  $('setup').querySelector('h2').textContent=plan?'Plan a backup':'Check my files';
  chosen=edit&&!sample?data.sources.map(s=>s.path):[];
  $('problem').textContent='';
  listChosen();
  $('setup').showModal();
}
$('newScan').onclick=()=>setup(false);
$('edit').onclick=()=>setup(true);
$('rescan').onclick=()=>setup(true);
$('track').onchange=()=>{
  $('full').disabled=!$('track').checked;
  $('full').checked=!$('track').checked;
};
$('aboutBtn').onclick=$('help').onclick=()=>$('about').showModal();
$('add').onclick=async()=>{
  try{
    chosen=[...new Set([...chosen,...await invoke('pick')])];
    listChosen();
  }catch(e){$('problem').textContent=String(e)}
};
$('demo').onclick=()=>{$('setup').close();load(null).catch(error)};
$('busy').oncancel=e=>e.preventDefault();
$('cancel').onclick=()=>{invoke('stop');$('cancel').disabled=true};
$('start').onclick=async()=>{
  $('busy').querySelector('h2').textContent='Scanning files';
  $('cancel').hidden=false;
  $('cancel').textContent='Cancel scan';
  $('setup').close();
  $('progress').textContent='Preparing folders…';
  $('cancel').disabled=false;
  $('busy').showModal();
  const poll=setInterval(async()=>{
    const p=await invoke('progress');
    $('progress').textContent=count(p.files)+'  ·  '+fmt(p.reused)+' unchanged  ·  '+size(p.bytes)+' read  ·  '+fmt(p.skipped)+' skipped';
  },250);
  try{await load(chosen);if(planAfterScan)$('planner').click()}
  catch(e){$('problem').textContent=String(e);$('setup').showModal()}
  finally{clearInterval(poll);$('busy').close()}
};
all('[data-mode]').forEach(b=>b.onclick=()=>{
  mode=b.dataset.mode;
  if(mode==='disk'&&data.sources[target].disk==null)target=data.sources.findIndex(s=>s.disk!=null);
  reset();
});
all('[data-tab]').forEach(b=>b.onclick=()=>{tab=b.dataset.tab;offset=0;refresh()});
$('query').oninput=()=>{clearTimeout(timer);offset=0;timer=setTimeout(refresh,175)};
function page(delta){
  offset+=delta;
  refresh().then(()=>document.querySelector('.files').scrollIntoView());
}
$('next').onclick=()=>page(60);
$('prev').onclick=()=>page(-60);
all('[data-link]').forEach(b=>b.onclick=async()=>{
  try {await invoke('open_link',{destination:b.dataset.link})}
  catch(e){details('Could not open browser',[['Open this address',b.dataset.link==='support'?'https://ko-fi.com/ygsnaffy':'https://github.com/La2o']])}
});
