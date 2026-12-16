'use strict';
(() => {
  let map=null, roots=[], letter='', start=0, revision=0, delay,fromHome=false;
  const message=(msg='')=>{
    $('recoveryError').hidden=!msg;
    $('recoveryError').textContent=String(msg);
  };
  function action(id,handler){
    const b=$(id);
    b.onclick=async()=>{
      if(b.getAttribute('aria-busy')==='true')return;
      b.setAttribute('aria-busy','true');
      message();
      try { await handler(); }
      catch(e) {
        if($('recovery').hidden) details('File list error',[['Unable to save',String(e)]]);
        else message(e);
      } finally {b.removeAttribute('aria-busy')}
    };
  }
  async function task(title,command,args,cancellable=false){
    $('busy').querySelector('h2').textContent=title;
    $('progress').textContent='Working locally…';
    $('cancel').hidden=!cancellable;
    $('cancel').disabled=false;
    $('cancel').textContent='Cancel';
    $('busy').showModal();
    const poll=cancellable?setInterval(async()=>{
      const p=await invoke('progress');
      $('progress').textContent=count(p.files)+' · '+size(p.bytes)+' processed';
    },300):null;
    try{return await invoke(command,args)}
    finally{clearInterval(poll);$('busy').close()}
  }
  action('saveInventory',()=>{
    if(sample)return;
    $('saveSource').replaceChildren(...data.sources.map((s,i)=>new Option(s.path,i)));
    $('saveSource').value=String(target);
    $('saveNote').textContent=data.skipped?fmt(data.skipped)+' entries skipped across this scan. Unreadable files are not included.':'Keep this file list private. It includes file and folder names.';
    $('saveDialog').showModal();
  });
  action('saveConfirm',async()=>{
    $('saveDialog').close();
    const path=await task('Save file list','save_map',{source:Number($('saveSource').value)});
    if(path)details('File list saved',[['Location',path],['Next step','Keep the list and your backup copies. Choose Recover files to see what you can get back.']]);
  });
  function view(active){
    if(active){
      fromHome=!$('home').hidden;
      $('home').hidden=true;
      $('back').textContent=fromHome?'Back to home':'Back to results';
      for(const key of ['simulator','newScan','recoveryBtn','badge','homeBtn'])$(key).hidden=true;
    }else home(fromHome);
    $('recovery').hidden=!active;
    window.scrollTo(0,0);
  }
  action('recoveryBtn',async()=>{
    view(true);
    map=null;
    roots=[];
    list();
    const field=$('pastFolder');
    field.replaceChildren(new Option('Choose a past scan…',''));
    const scans=await invoke('history');
    for(const s of scans)s.sources.forEach((src,i)=>field.add(new Option(new Date(s.time).toLocaleString()+' · '+src.path,s.id+':'+i)));
    field.disabled=!scans.length;
    if(!scans.length)field.options[0].text='No scans saved on this PC';
  });
  $('pastFolder').onchange=()=>{map=null;list()};
  function list(){
    $('mapName').textContent=map||'';
    $('survivors').replaceChildren(...roots.map((p,i)=>{
      const line=el('div','chosen');
      const b=el('button','plain');
      b.setAttribute('aria-label','Remove '+p);
      b.append(icon('close'));
      b.onclick=()=>{roots.splice(i,1);list()};
      line.append(el('span','',p),b);
      return line;
    }));
    $('prepare').disabled=(!map&&!$('pastFolder').value)||!roots.length;
  }
  action('openMap',async()=>{map=await invoke('choose_map')||map;if(map)$('pastFolder').value='';list()});
  action('addSurvivor',async()=>{roots=[...new Set([...roots,...await invoke('pick')])];list()});
  function driveStatus(){
    $('mount').textContent=letter?'Eject '+letter:'Browse in Ghost Drive';
    $('ghostNote').textContent=letter?
      'Open '+letter+'\\ in Explorer. Keep Vanish and the source disks connected. Close files before ejecting. Never save work on this temporary drive.':
      'Ghost Drive lets you look through the files in Explorer. Choose Restore to save permanent copies in a new folder.';
  }
  async function restoreFile(only){
    const r=await task('Restore verified copies','restore',{only},true);
    if(!r)return;
    details(r.cancelled?'Recovery stopped':r.failed||r.missing?'Partial recovery':'Recovery complete',[
      ['New folder',r.destination],
      ['Verified',count(r.restored)+' · '+size(r.bytes)],
      ['Missing or failed',fmt(r.missing)+' missing · '+fmt(r.failed)+' failed'],
      ...r.errors.map(e=>['Failed',e])
    ]);
  }
  function row(item){
    const div=el('div','recRow');
    div.append(el('b','',item.path),el('span','',size(item.bytes)),el('span','status '+(item.available?'good':'bad'),item.available?'Available':'Missing'));
    if(item.available){
      const button=el('button','','Restore…');
      button.onclick=()=>restoreFile(item.id).catch(message);
      div.append(button);
    }
    return div;
  }
  async function review(){
    const rev=++revision;
    const r=await invoke('review',{query:$('recQuery').value,missing:$('missing').checked,offset:start});
    if(rev!==revision)return;
    $('recoveredCount').textContent=fmt(r.available)+' of '+count(r.count)+' available';
    $('recSize').textContent=size(r.bytes)+' to restore · '+fmt(r.count-r.available)+' missing';
    $('resultMap').textContent=(map?nameOf(map):$('pastFolder').selectedOptions[0].text)+' · '+fmt(r.original_skipped)+' skipped in original scan · '+fmt(r.skipped)+' skipped now';
    $('mount').disabled=$('restore').disabled=!r.available;
    $('found').textContent=fmt(r.total);
    $('recoveryRows').replaceChildren(...r.rows.map(row));
    if(!r.rows.length)$('recoveryRows').append(el('p','empty','No files in this view.'));
    $('recPager').hidden=r.total<=60;
    $('recRange').textContent=fmt(start+1)+'–'+fmt(start+r.rows.length)+' of '+fmt(r.total);
    $('recNext').disabled=start+r.rows.length>=r.total;
    $('recPrev').disabled=start===0;
  }
  action('prepare',async()=>{
    const [snapshot,source]=$('pastFolder').value.split(':').map(Number);
    await task('Looking for copies','prepare',{path:map,roots,snapshot:map?null:snapshot,source:map?null:source},true);
    start=0;
    $('missing').checked=false;
    $('recQuery').value='';
    await review();
    driveStatus();
    $('inputs').hidden=true;
    $('results').hidden=false;
    window.scrollTo(0,0);
  });
  action('mount',async()=>{
    if(letter){
      try{await task('Ejecting Ghost Drive','eject',{close:false})}
      catch(e){
        if(String(e).includes('Drive detached.')){letter='';driveStatus()}
        throw e;
      }
      letter='';
    }else letter=await task('Mounting Ghost Drive','mount',{});
    driveStatus();
  });
  action('restore',()=>restoreFile(null));
  async function reset(){
    if(letter)throw Error('Eject Ghost Drive before changing sources.');
    clearTimeout(delay);
    revision++;
    if(!$('results').hidden)await invoke('eject',{close:true});
    $('results').hidden=true;
    $('inputs').hidden=false;
    $('recoveryRows').replaceChildren();
  }
  action('resetPlan',reset);
  action('back',async()=>{await reset();view(false)});
  $('missing').onchange=()=>{start=0;review().catch(message)};
  $('recQuery').oninput=()=>{
    clearTimeout(delay);start=0;
    delay=setTimeout(()=>review().catch(message),170);
  };
  for(const [id,step] of [['recNext',60],['recPrev',-60]])action(id,async()=>{
    start=Math.max(0,start+step);
    await review();
    $('recoveryFiles').scrollIntoView();
  });
})();
