'use strict';
(() => {
  const guard = async (button,operation) => {
    button.disabled=true;
    try{await operation()}catch(e){details('Unable to complete request',[['Vanish',String(e)]])}
    finally{button.disabled=false}
  };
  function action(id,fn){
    const button=$(id);
    button.onclick=()=>guard(button,fn);
  }
  function addPager(container,offset,total,go){
    if(total<=60)return;
    const page=el('div','pager');
    for(const [label,delta] of [['Previous',-60],['Next',60]]){
      const b=el('button','',label);
      b.disabled=offset+delta<0||offset+delta>=total;
      b.onclick=()=>guard(b,async()=>{
        await go(offset+delta);
        container.scrollIntoView({block:'start'});
      });
      if(delta>0)page.append(el('span','',fmt(offset+1)+'–'+fmt(Math.min(total,offset+60))+' of '+fmt(total)));
      page.append(b);
    }
    container.append(page);
  }
  function line(...labels){
    const row=el('div','planLine');
    for(const label of labels)row.append(el('span','',label));
    return row;
  }
  function stats(...pairs){
    const bar=el('div','summaryBar');
    for(const [value,unit] of pairs){
      const item=el('div');
      item.append(el('b','',value),el('small','',unit));bar.append(item);
    }
    return bar;
  }
  const title=s=>'#'+s.id+' · '+new Date(s.time).toLocaleString();
  const scope=s=>JSON.stringify(s.sources.map(src=>src.path).sort());
  let scans=[];
  function choices(){
    const later=scans.find(s=>s.id===Number($('newer').value));
    const old=later?scans.filter(s=>s.id<later.id&&scope(s)===scope(later)):[];
    $('older').replaceChildren(...old.map(s=>new Option(title(s),s.id)));
    $('delta').replaceChildren();
  }
  async function historyList(){
    scans=await invoke('history');
    const list=$('historyList');
    list.replaceChildren();
    if(!scans.length)list.append(el('div','notice','No saved scans yet. Start a new scan with local history enabled.'));
    const scopes=new Map();
    for(const s of scans){
      const key=scope(s);
      scopes.set(key,s.id);
      const row=el('div','snapshotLine');
      const text=el('div');
      text.append(el('b','',title(s)),el('div','',s.sources.map(src=>src.path).join(' · ')),
        el('small','',count(s.sources.reduce((n,src)=>n+src.files,0))+'  ·  '+size(s.bytes_read)+' read  ·  '+fmt(s.reused)+' unchanged  ·  '+fmt(s.skipped)+' skipped'));
      const open=el('button','','Open');
      open.onclick=()=>guard(open,async()=>{
        const info=await invoke('open_snapshot',{id:s.id});
        activateScan(info,false);
        $('timeline').close();
      });
      const remove=el('button','link remove','Remove');
      remove.onclick=()=>guard(remove,async()=>{
        if(!window.confirm('Remove snapshot #'+s.id+' from local history? This cannot be undone. Your files and exported inventories will stay in place.'))return;
        await invoke('forget_snapshot',{id:s.id});
        if(data?.snapshot?.id===s.id)$('scanSummary').textContent='Removed from saved history · still open in this window';
        await historyList();
      });
      row.append(text,open,remove);list.append(row);
    }
    const later=scans.filter(s=>scopes.get(scope(s))<s.id);
    $('newer').replaceChildren(...later.map(s=>new Option(title(s),s.id)));
    $('comparePanel').hidden=!later.length;
    choices();
  }
  action('past',async()=>{await historyList();$('timeline').showModal()});
  $('newer').onchange=choices;
  $('older').onchange=()=>$('delta').replaceChildren();
  async function compare(offset){
    const old=Number($('older').value), newer=Number($('newer').value);
    const d=await invoke('changes',{old,new:newer,offset});
    if(old!==Number($('older').value)||newer!==Number($('newer').value))return;
    const result=$('delta');
    result.replaceChildren(stats([fmt(d.added),'Added'],[fmt(d.changed),'Changed'],[fmt(d.removed),'No longer seen'],[fmt(d.lost_copy),'Lost a spare copy']));
    result.append(el('p','',fmt(d.unchanged)+' unchanged. Renames can appear as a removal and an addition.'));
    if(d.uncertain)result.append(el('div','notice','Skipped files or unmapped disks make this comparison incomplete. Missing paths may still exist.'));
    for(const row of d.rows)result.append(line(row.path,size(row.bytes),row.kind));
    addPager(result,offset,d.total,compare);
  }
  action('compare',()=>compare(0));

  copies.onchange=reserve.oninput=()=>{ goal.textContent='Keep '+copies.value+' copies on separate drives. Leave '+reserve.value+' GB free on each drive.'; };
  function edit(){
    $('planInputs').hidden=false;
    $('planResult').hidden=true;
  }
  action('planner',()=>{
    $('planExplanation').textContent=(sample?'Sample data with simulated free space. ':'')+
      'See what to copy and where to put it. Vanish won’t move or copy anything for you.';
    $('copies').value='2';$('reserve').value='1';
    $('planInputs').querySelector('details').open=false;
    $('goal').textContent='Aim for one original and one spare on a different drive. Leave 1 GB free on each drive.';
    const list=$('priorities');
    list.replaceChildren();
    data.sources.forEach((src,i)=>{
      const row=el('div','snapshotLine');
      const label=el('div');
      label.append(el('b','',src.path),el('small','',(src.disk==null?'Disk unknown':'Disk '+src.disk)+' · '+size(src.bytes)));
      const select=el('select');
      select.setAttribute('aria-label','Priority for '+src.path);
      select.append(new Option('Protect first','2'),new Option('Normal','1'),new Option('Backup folder','0'));
      select.value='1';
      const check=el('input');
      check.type='checkbox';check.checked=src.disk!=null;check.disabled=src.disk==null;
      const use=el('label');use.append(check,' Put copies here');
      row.append(label,select,use);list.append(row);
    });
    edit();
    $('backupDialog').showModal();
  });
  $('adjust').onclick=edit;
  async function propose(offset,settings=null){
    const p=await invoke('backup',{settings,offset});
    $('planInputs').hidden=true;
    $('planResult').hidden=false;
    const result=$('proposal');
    result.replaceChildren(stats([fmt(p.covered)+' / '+fmt(p.unique),'Already covered'],[size(p.bytes),'To copy'],[fmt(p.missing),'Copies still needed'],[size(p.needed-p.bytes),'Space still needed']));
    result.append(el('p','',p.missing?'Some files need another drive or more free space. Check the highlighted rows below.':p.total?'Copy the files on the left to the folders on the right, then scan again.':'The files checked already meet your goal.'));
    for(const w of p.warnings)result.append(el('div','notice',w));
    result.append(el('h3','','Where the copies can go'));
    for(const b of p.budgets){
      result.append(line('Disk '+b.disk+' · '+data.sources[b.source].path,size(b.assigned)+' planned',size(b.free)+' free'));
    }
    result.append(el('p','','Vanish picks one folder per drive. The actual space used may be a little higher.'));
    result.append(el('h3','',fmt(p.assigned)+' suggested copies'));
    if(!p.total)result.append(el('p','','No additional copies needed for this goal.'));
    for(const r of p.rows){
      const item=line(r.path,size(r.bytes),r.destination==null?r.reason:'→ '+data.sources[r.destination].path);
      if(r.destination==null)item.classList.add('blocked');
      result.append(item);
    }
    addPager(result,offset,p.total,propose);
  }
  action('calculate',()=>{
    if(!$('reserve').value||!$('reserve').reportValidity())throw Error('Enter a whole number of GB to reserve.');
    return propose(0,{copies:Number($('copies').value),reserve:Number($('reserve').value)*1000000000,
      priority:all('#priorities select').map(s=>Number(s.value)),destinations:all('#priorities input').map(c=>c.checked)});
  });
  action('exportPlan',async()=>{
    const path=await invoke('export_plan');
    if(path)details('Checklist saved',[['Open in Notepad',path],['Next step','Copy the listed files in File Explorer. No files were copied yet.']]);
  });
})();
