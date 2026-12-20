function savedView({byId,search},view,folds,applyFilters,key,clear) {
  const status=byId('view-status');
  const facets=[...byId('search-filters').querySelectorAll('select')];
  const inputs=[...byId('logical-filter-controls').querySelectorAll('input:not(:disabled)')];
  const snapshot=()=>({
    box:view.snapshot(), facets:facets.map(el=>el.selectedIndex),
    actions:inputs.map(el=>el.checked), closed:folds?.snapshot() || []
  });
  const initial=snapshot();
  function valid(data) {
    const {box,actions,closed,facets:indices}=data || {};
    const [, ,width,height]=initial.box;
    return Array.isArray(box) && box.length===4 && box.every(Number.isFinite) &&
      box[2]>=40 && box[2]<=4*width && box[3]>0 && box[3]<=4*height+1 &&
      Math.abs(box[0])<100*width && Math.abs(box[1])<100*height &&
      Array.isArray(indices) && indices.length===facets.length &&
      indices.every((n,i)=>Number.isInteger(n) && n>=0 && n<facets[i].options.length) &&
      Array.isArray(actions) && actions.length===inputs.length && actions.every(b=>typeof b==='boolean') &&
      Array.isArray(closed) && (!closed.length || folds?.valid(closed));
  }
  function apply(data) {
    clear();
    search.value='';
    facets.forEach((el,i)=>{ el.selectedIndex=data.facets[i]; });
    inputs.forEach((el,i)=>{ el.checked=data.actions[i]; });
    applyFilters();
    folds?.restore(data.closed);
    search.dispatchEvent(new Event('input'));
    view.restore(data.box);
  }
  for (const op of ['save','restore','reset']) {
    byId('view-'+op).addEventListener('click',async()=>{
      if (op==='reset') apply(initial);
      try {
        const name=await key;
        if (!name) throw Error();
        if (op==='reset') {
          localStorage.removeItem(name);
          status.textContent='View reset and saved settings cleared.';
        } else if (op==='save') {
          const data=snapshot();
          if (!valid(data)) throw Error();
          localStorage.setItem(name,JSON.stringify(data));
          status.textContent='View saved in this browser.';
        } else {
          const value=localStorage.getItem(name);
          if (!value) { status.textContent='No saved view for this diagram.'; return; }
          const data=JSON.parse(value);
          if (!valid(data)) throw Error();
          apply(data);
          status.textContent='View restored.';
        }
      } catch {
        status.textContent=op==='reset'?'View reset. Storage unavailable.':'Storage unavailable or saved view invalid.';
      }
    });
  }
}
