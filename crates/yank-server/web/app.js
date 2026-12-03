"use strict";
const { msg, t, setText } = YankI18n;
const $ = s => document.querySelector(s);
const labels = {all:msg("nav.all"),pinned:msg("nav.pinned"),text:msg("kind.text"),link:msg("kind.link"),image:msg("kind.image"),files:msg("kind.files"),code:msg("kind.code"),color:msg("kind.color"),accounts:msg("nav.accounts"),devices:msg("nav.devices")};
const kindIcons = {text:"file-text",link:"link",image:"image",files:"folder",code:"code",color:"palette"};
function kindIcon(kind) {const icon=node("img","kubai-icon clip-kind");icon.setAttribute("src","/icons/"+(kindIcons[kind]||"clipboard")+".svg");icon.setAttribute("alt","");icon.setAttribute("aria-hidden","true");icon.setAttribute("width","28");icon.setAttribute("height","28");return icon;}
let token = "", currentUser = null;
try { localStorage.removeItem("yank.token"); } catch {}
try { sessionStorage.removeItem("yank.token"); } catch {}
let view = "all", clips = [], selected = null, generation = 0, currentAbort, nextOffset = 0, more = false, busy = false;
const checkedClips = new Set();
const compactHistory=matchMedia("(max-width:1080px)");
let searchTimer, listPosition, countsNeeded=true;
let copyRequest=0;
let theme;
try { theme = localStorage.getItem("yank.appearance"); } catch {}
if (!["system", "light", "dark"].includes(theme)) theme="system";
let toastTimer, lastNotice;
function notify(message) {
  const toast=$("#toast");
  const repeated=lastNotice===t(message.key,message.params);
  setText(toast,message);
  if(repeated&&!toast.textContent.endsWith("\u00a0"))toast.append(node("span","","\u00a0"));
  lastNotice=toast.textContent;
  toast.classList.add("visible");
  clearTimeout(toastTimer);
  toastTimer=setTimeout(()=>{toast.classList.remove("visible");setText(toast,"");},3500);
}
function applyTheme() {
  document.documentElement.dataset.theme=theme==="system"?(matchMedia("(prefers-color-scheme: dark)").matches?"dark":"light"):theme;
  document.querySelectorAll("[data-theme-choice]").forEach(button=>button.setAttribute("aria-pressed",String(button.dataset.themeChoice===theme)));
}
applyTheme();matchMedia("(prefers-color-scheme: dark)").addEventListener("change",applyTheme);
document.querySelectorAll("[data-theme-choice]").forEach(button=>button.onclick=()=>{
  theme=button.dataset.themeChoice;try {localStorage.setItem("yank.appearance",theme);} catch {}applyTheme();
});
function uiError(key, params={}) { const error=new Error(t(key,params));error.localized=msg(key,params);return error; }
function errorMessage(error) { return error.localized || msg("request.network"); }
async function api(path, options={}) {
  let r;
  try { r=await fetch(path,{...options,headers:{"Content-Type":"application/json",...options.headers}}); }
  catch(error) { if(error.name==="AbortError")throw error;throw uiError("request.network"); }
  if(!r.ok){
    let key=({401:"auth.error",403:"request.forbidden",404:"request.missing",409:"request.conflict",429:"request.rate"})[r.status];
    if(!key)key=r.status>=500?"request.server":r.status===400?(path.includes("password")?"password.error":path==="/api/accounts"?"accounts.invalid":"request.invalid"):"request.error";
    throw uiError(key,{status:r.status});
  }
  if(r.status===204)return null;
  try { return await r.json(); } catch { throw uiError("request.server"); }
}
function openSettings(focusLogin=true){
  if($("#settings").open)return;
  $("#token").value="";
  $("#username").value=currentUser?.username||"";
  setText($("#settings-error"),"");
  setText($("#settings-title"),msg(currentUser?"settings.connected":"settings.title"));
  setText($("#settings-submit"),msg(currentUser?"settings.switch":"settings.submit"));
  $("#session-actions").hidden=!currentUser;
  $("#logout").hidden=!currentUser;
  $("#change-password").hidden=!currentUser;
  setText($("#session-identity"),currentUser?msg("status.signedIn",{username:currentUser.username}):"");
  $("#settings").showModal();
  (!currentUser&&focusLogin?$("#username"):$("#settings-title")).focus();
}
["#connection","#connect-mobile"].forEach(id=>$(id).onclick=()=>openSettings(false));
["#connect-top","#empty-connect"].forEach(id=>$(id).onclick=()=>openSettings());
$("#close-settings").onclick=()=>$("#settings").close();
$("#settings-form").onsubmit=async event=>{
  event.preventDefault();
  const submit=event.submitter;
  submit.disabled=true;
  try{
    const response=await api("/api/login",{method:"POST",body:JSON.stringify({username:$("#username").value,password:$("#token").value,remember:$("#remember").checked})});
    const dialog=$("#settings");
    if(dialog.open)dialog.close();
    clearSession();
    currentUser=response.user;
    token="session";
    $("#token").value="";
    $("#accounts-nav").hidden=!currentUser.admin;
    await refresh();
    if(currentUser===response.user&&document.activeElement===document.body)$("#search").focus({preventScroll:true});
  }catch(error){setText($("#settings-error"),errorMessage(error));}
  finally{submit.disabled=false;}
};
function clearSession() {
  checkedClips.clear();
  clearTimeout(searchTimer);setSearchPending(false);countsNeeded=true;
  currentAbort?.abort(); generation++;
  currentUser=null; token=""; $("#search").value=""; clips=[]; selected=null; more=false; view="all";
  listPosition=null;$("#copy-manual-value").value="";
  $("#export-options").open=false;
  if($("#copy-manual").open)$("#copy-manual").close();
  $("#mobile-view").value="all"; $("#page-description").hidden=false; $("#library-view").hidden=false; $("#accounts-view").hidden=true; $("#devices-view").hidden=true;
  $("#accounts-nav").hidden=true; $("#accounts").replaceChildren(); $("#devices").replaceChildren();
  setText($("#connection-status"),msg("status.signedOut")); $("#connection-dot").classList.remove("online");
  setText($("#connect-label"),msg("connect")); setText($("#breadcrumb"),labels.all);
  setText($("#page-title"),msg("library.title"));
  setText($("#nav-count"),"—"); setText($("#pin-count"),"—"); $("#refresh").disabled=false; $("#more").disabled=false;
  document.querySelectorAll("[data-view]").forEach(n=>{const active=n.dataset.view==="all";n.classList.toggle("selected",active);if(active)n.setAttribute("aria-current","page");else n.removeAttribute("aria-current");});
  render();
}
$("#logout").onclick=async()=>{
  const button=$("#logout");
  button.disabled=true;
  setText($("#settings-error"),"");
  try{await api("/api/logout",{method:"POST"});clearSession();$("#settings").close();notify(msg("logout.done"));}
  catch(error){setText($("#settings-error"),errorMessage(error));}
  finally{button.disabled=false;}
};
function node(tag,cls,text){const el=document.createElement(tag);if(cls)el.className=cls;if(text!==undefined)setText(el,text);return el;}
function date(ts){return msg("date",{timestamp:ts});}
setInterval(()=>{
  document.querySelectorAll(".clip-time[data-timestamp]").forEach(element=>{
    setText(element,msg("relativeDate",{timestamp:Number(element.dataset.timestamp)}));
  });
},60000);
function select(id, focusDetail=true){
  if(!selected)listPosition=compactHistory.matches?{id,top:window.scrollY,width:window.innerWidth}:null;
  selected=clips.find(clip=>clip.id===id)||null;
  document.querySelectorAll(".clip-row").forEach(row=>{
    row.classList.toggle("selected",row.dataset.id===id);
    row.setAttribute("aria-pressed",String(row.dataset.id===id));
  });
  renderDetail();
  if(selected&&focusDetail){
    $("#detail-title").focus({preventScroll:true});
    if(compactHistory.matches)$("#inspector").scrollIntoView({block:"start"});
  }
}
function renderDetail(){
  const c=selected, image=$("#detail-image");
  $("#detail").hidden=!c;$("#close-detail").hidden=!c;$("#detail-empty").hidden=!!c;
  $("#inspector").classList.toggle("open",!!c);
  const png=c?.formats.some(format=>format.mime==="image/png");
  const url=png?`/api/clips/${encodeURIComponent(c.id)}/png?v=${encodeURIComponent(c.version_id||"")}`:"";
  if(image.getAttribute("src")!==url){
    $("#image-error").hidden=true;
    image.hidden=!png;
    if(png)image.setAttribute("src",url);else image.removeAttribute("src");
  }
  if(!c)return;
  $("#download-image").hidden=!png;
  if(png)$("#download-image").setAttribute("href",url);
  else $("#download-image").removeAttribute("href");
  $("#copy-image").hidden=!png||!navigator.clipboard?.write||typeof ClipboardItem==="undefined";
  setText($("#detail-kind"),labels[c.kind]||c.kind);
  setText($("#detail-title"),c.description||msg("record.untitled"));
  $("#detail-content").hidden=!!png&&!c.text;
  setText($("#detail-content"),c.text||msg("binary.hint"));
  setText($("#pin span"),c.pinned?msg("unpin"):msg("pin"));
  $("#copy").hidden=!c.text;
  $("#detail-meta").replaceChildren();
  for(const [k,v]of [[msg("meta.source"),c.device_id],[msg("meta.time"),date(c.updated_at)],[msg("meta.formats"),c.formats.map(f=>f.mime||f.format).join(" · ")],[msg("meta.collection"),c.collection||msg("meta.unfiled")]]){
    $("#detail-meta").append(node("dt","",k),node("dd","",v));
  }
}
$("#detail-image").onerror=()=>{
  if(!$("#detail-image").getAttribute("src"))return;
  $("#detail-image").hidden=true;
  $("#image-error").hidden=false;
};
function renderSelection() {
  $("#select-all").checked=clips.length>0&&checkedClips.size===clips.length;
  $("#select-all").indeterminate=checkedClips.size>0&&!$("#select-all").checked;
  $("#list-heading").hidden=checkedClips.size>0;
  setText($("#selection-count"),checkedClips.size?msg("bulk.count",{count:checkedClips.size}):"");
  $("#delete-selected").hidden=!checkedClips.size;$("#clear-selection").hidden=!checkedClips.size;
}
function render(){
  const wrap=$("#clips");wrap.replaceChildren();let previousGroup, entries;
  for(const clip of clips){
    const group=clip.pinned?"pinned":new Date(clip.updated_at*1000).toDateString();
    if(group!==previousGroup){
      const section=node("div","day-group");
      const heading=node("h2","day-heading",clip.pinned?msg("nav.pinned"):msg("dayGroup",{timestamp:clip.updated_at}));
      const id="day-group-"+wrap.childElementCount;
      heading.setAttribute("id",id);
      entries=node("ul","day-list");
      entries.setAttribute("role","list");
      entries.setAttribute("aria-labelledby",id);
      section.append(heading,entries);
      wrap.append(section);
      previousGroup=group;
    }
    const item=node("button","clip-row"+(selected?.id===clip.id?" selected":""));
    item.dataset.id=clip.id;item.setAttribute("aria-pressed",String(selected?.id===clip.id));
    if(clip.description)item.setAttribute("aria-label",clip.description);else{item.dataset.i18nAriaLabel="record.label";item.setAttribute("aria-label",t("record.label"));}
    const body=node("div","clip-body"),title=node("div","clip-title");
    title.append(node("span","",clip.description||msg("record.untitled")));
    if(clip.pinned)title.append(node("span","pin-marker",msg("record.pinned")));
    body.append(title,node("div","clip-snippet",clip.text.replace(/\s+/g," ").trim()||msg(clip.formats.length===1?"record.oneFormat":"record.formats",{count:clip.formats.length})));
    const time=node("div","clip-time",msg("relativeDate",{timestamp:clip.updated_at}));
    time.dataset.timestamp=clip.updated_at;
    const source=node("div","clip-source",clip.device_id);
    const origin=node("div","clip-origin");origin.append(source,time);
    item.append(kindIcon(clip.kind),body,origin);item.onclick=()=>select(clip.id);
    const row=node("li","selectable-row");
    const checkbox=node("input");checkbox.setAttribute("type","checkbox");checkbox.checked=checkedClips.has(clip.id);
    checkbox.dataset.checkId=clip.id;
    checkbox.dataset.i18nAriaLabel="bulk.record";checkbox.setAttribute("aria-label",t("bulk.record",{title:clip.description}));
    checkbox.dataset.recordTitle=clip.description;
    checkbox.onchange=()=>{if(checkbox.checked)checkedClips.add(clip.id);else checkedClips.delete(clip.id);renderSelection();};
    const checkTarget=node("label","row-check");checkTarget.append(checkbox);
    row.append(checkTarget,item);
    if(clip.text){
      const button=node("button","quiet row-copy");
      button.dataset.copyId=clip.id;
      button.dataset.i18nTitle="copy";
      button.setAttribute("title",t("copy"));
      const icon=node("img","kubai-icon");
      icon.setAttribute("src","/icons/copy.svg");icon.setAttribute("alt","");
      button.append(icon,node("span","sr-only",clip.description?msg("copy.record",{title:clip.description}):msg("copy")));
      button.onclick=()=>copyText(clip);
      row.append(button);
    }
    entries.append(row);
  }
  renderSelection();
  const hasRecords=clips.length>0;
  $("#library-toolbar").hidden=!token;
  $("#refresh").hidden=!token;
  $("#bulk-actions").hidden=!hasRecords;
  $("#library-layout").classList.toggle("empty-library",!hasRecords);
  $("#export").disabled=!hasRecords;
  $("#more").hidden=!more;
  $("#empty").hidden=hasRecords;
  $("#empty-connect").hidden=!!token;
  const searching=!!$("#search").value;
  $("#clear-search").hidden=!searching;
  $("#clear-empty-search").hidden=!token||!searching;
  $("#clear-filter").hidden=!token||searching||view==="all";
  const count=more?"records.countMore":clips.length===1?"records.single":"records.count";
  setText($("#result-count"),token?msg(count,{count:clips.length}):msg("records.connect"));
  if(!hasRecords){
    const title=!token?"empty.connect.title":searching?"empty.search.title":view==="all"?"empty.library.title":"search.filtered.title";
    const description=!token?"empty.connected":searching?"empty.search.description":view==="all"?"empty.library.description":"search.filtered.description";
    setText($("#empty h2"),msg(title));
    setText($("#empty p"),msg(description));
  }
  renderDetail();
}
async function refresh(append=false, updateCounts=true) {
  clearTimeout(searchTimer);
  if(!token){openSettings();return;}
  const gen=++generation;
  currentAbort?.abort();
  currentAbort=new AbortController();
  const signal=currentAbort.signal;
  const filtering=$("#library-layout").inert;
  const fromMore=append&&document.activeElement===$("#more");
  $("#refresh").disabled=true;
  $("#more").disabled=true;
  $("#refresh").hidden=false;
  const library=view!=="devices"&&view!=="accounts";
  if(library&&!clips.length){
    $("#library-toolbar").hidden=false;
    setText($("#empty h2"),msg("records.loading"));
    setText($("#empty p"),"");
    $("#clear-filter").hidden=true;
    $("#clear-empty-search").hidden=true;
    $("#empty-connect").hidden=true;
    $("#empty").hidden=false;
  }
  try{
    if(view==="accounts"){
      await loadAccounts(signal,gen);
    }else if(view==="devices"){
      const peers=await api("/api/devices",{signal});
      if(gen!==generation)return;
      $("#devices").replaceChildren();
      for(const peer of peers){
        const card=node("article","device-card");
        const copy=node("button","button secondary",msg("devices.copyCode"));
        copy.onclick=()=>copyValue(peer.code);
        card.append(node("h3","",peer.name),node("code","",peer.code),copy);
        $("#devices").append(card);
      }
      if(!peers.length)$("#devices").append(node("p","muted",msg("devices.empty")));
    }else{
      const query=encodeURIComponent($("#search").value);
      const offset=append?nextOffset:0;
      const data=await api(`/api/clips?q=${query}&filter=${encodeURIComponent(view)}&offset=${offset}`,{signal});
      if(gen!==generation)return;
      const focusId=document.activeElement?.dataset.id;
      const copyId=document.activeElement?.dataset.copyId;
      const checkId=document.activeElement?.dataset.checkId;
      setSearchPending(false);
      more=data.length===100;
      nextOffset=offset+data.length;
      const known=new Set(clips.map(clip=>clip.id));
      const added=append?data.filter(clip=>!known.has(clip.id)):data;
      clips=append?[...clips,...added]:data;
      const available=new Set(clips.map(clip=>clip.id));
      for(const id of checkedClips)if(!available.has(id))checkedClips.delete(id);
      if(selected)selected=clips.find(clip=>clip.id===selected.id)||null;
      render();
      const nextId=fromMore&&(!document.activeElement||document.activeElement===document.body||document.activeElement===$("#more"))?added[0]?.id:focusId;
      if(nextId)document.querySelector(`.clip-row[data-id="${CSS.escape(nextId)}"]`)?.focus();
      else if(copyId)document.querySelector(`.row-copy[data-copy-id="${CSS.escape(copyId)}"]`)?.focus();
      else if(checkId)document.querySelector(`input[data-check-id="${CSS.escape(checkId)}"]`)?.focus();
      if(updateCounts||countsNeeded){
        const stats=await api("/api/stats",{signal});
        if(gen!==generation)return;
        setText($("#nav-count"),stats.clips);
        setText($("#pin-count"),stats.pinned);
        countsNeeded=false;
      }
    }
    if(gen!==generation||!currentUser)return;
    setText($("#connection-status"),msg("status.signedIn",{username:currentUser.username}));
    $("#connection-dot").classList.add("online");
    setText($("#connect-label"),msg("settings.connected"));
  }catch(error){
    if(gen!==generation||error.name==="AbortError")return;
    if(error.localized?.key==="auth.error"){
      clearSession();
    }else{
      setText($("#connection-status"),msg("status.failed"));
      $("#connection-dot").classList.remove("online");
      if(filtering&&library){clips=[];more=false;render();}
      if(library&&!clips.length){
        $("#clear-filter").hidden=view==="all"||!!$("#search").value;
        $("#clear-empty-search").hidden=!$("#search").value;
        setText($("#empty h2"),msg("status.failed"));
        setText($("#empty p"),errorMessage(error));
      }
    }
    notify(errorMessage(error));
  }finally{
    if(gen===generation){setSearchPending(false);$("#refresh").disabled=false;$("#more").disabled=false;}
  }
}
$("#refresh").onclick=()=>refresh();
$("#more").onclick=()=>refresh(true,false);
function setSearchPending(pending) {
  $("#library-layout").inert=pending;
  $("#library-layout").setAttribute("aria-busy",String(pending));
}
function updateSearch(delay=0){
  copyRequest++;
  checkedClips.clear();
  selected=null;
  listPosition=null;
  renderSelection();
  renderDetail();
  currentAbort?.abort();
  generation++;
  clearTimeout(searchTimer);
  setSearchPending(true);
  $("#export").disabled=true;
  $("#clear-search").hidden=!$("#search").value;
  setText($("#result-count"),msg("records.loading"));
  if(delay)searchTimer=setTimeout(()=>refresh(false,false),delay);
  else return refresh(false,false);
}
$("#search").oninput=event=>{
  if(!event?.isComposing)updateSearch(150);
};
$("#search").addEventListener("compositionend",()=>updateSearch(150));
$("#clear-search").onclick=()=>{
  $("#search").value="";
  $("#search").focus();
  return updateSearch();
};
$("#clear-empty-search").onclick=$("#clear-search").onclick;
function showView(nextView) {
  if(!token){openSettings();return;}
  copyRequest++;
  view=nextView;
  setSearchPending(false);
  checkedClips.clear();
  selected=null;
  listPosition=null;
  clips=[];
  more=false;
  const library=view!=="devices"&&view!=="accounts";
  document.querySelectorAll("[data-view]").forEach(button=>{
    const active=button.dataset.view===view;
    button.classList.toggle("selected",active);
    if(active)button.setAttribute("aria-current","page");
    else button.removeAttribute("aria-current");
  });
  if(library)$("#mobile-view").value=view;
  setText($("#breadcrumb"),labels[view]);
  setText($("#page-title"),view==="all"?msg("library.title"):labels[view]);
  $("#page-description").hidden=!library;
  $("#accounts-view").hidden=view!=="accounts";
  $("#devices-view").hidden=view!=="devices";
  $("#library-view").hidden=!library;
  render();
  refresh(false,false);
}
document.querySelectorAll("[data-view]").forEach(button=>button.onclick=()=>showView(button.dataset.view));
$("#mobile-view").onchange=event=>showView(event.target.value);
$("#clear-filter").onclick=()=>{
  showView("all");
  $("#search").focus();
};
function closeDetail() {
  if(!selected)return;
  const id=selected.id; selected=null; renderDetail();
  document.querySelectorAll(".clip-row").forEach(row=>{row.classList.remove("selected");row.setAttribute("aria-pressed","false");});
  const row=document.querySelector(`.clip-row[data-id="${CSS.escape(id)}"]`);
  if(row&&listPosition?.id===id&&listPosition.width===window.innerWidth){
    row.focus({preventScroll:true});
    window.scrollTo({top:listPosition.top});
    row.scrollIntoView({block:"nearest"});
  }else (row||$("#search")).focus();
  listPosition=null;
}
$("#close-detail").onclick=closeDetail;
$("#copy-manual-close").onclick=()=>$("#copy-manual").close();
$("#copy-manual").onclose=()=>{$("#copy-manual-value").value="";};
async function copyValue(value){
  if(!value)return;
  const request=++copyRequest, owner=currentUser, opener=document.activeElement;
  try{
    await navigator.clipboard.writeText(value);
    if(request===copyRequest&&currentUser===owner)notify(msg("copy.done"));
  }catch{
    if(request!==copyRequest||currentUser!==owner||$("#settings").open||$("#password-dialog").open||$("#confirm-delete").open)return;
    const dialog=$("#copy-manual"), field=$("#copy-manual-value");
    field.value=value;
    if(!dialog.open)dialog.showModal();
    field.focus();
    field.select();
    // Direct HTTP access is common for self-hosted servers on a local network.
    let copied=false;
    try{copied=document.execCommand?.("copy");}catch{}
    if(copied){
      dialog.close();
      opener?.focus({preventScroll:true});
      notify(msg("copy.done"));
    }
  }
}
function copyText(clip){return copyValue(clip?.text);}
$("#copy").onclick=()=>copyText(selected);
$("#copy-image").onclick=async()=>{
  const url=$("#detail-image").getAttribute("src"), owner=currentUser, request=++copyRequest;
  if(!url)return;
  try{
    const bytes=fetch(url).then(response=>{
      if(!response.ok)throw uiError("copy.imageError");
      return response.blob();
    });
    // Pass the pending bytes while the user activation is still available in Safari.
    bytes.catch(()=>{});
    await navigator.clipboard.write([new ClipboardItem({"image/png":bytes})]);
    if(request===copyRequest&&owner===currentUser)notify(msg("copy.imageDone"));
  }catch{
    if(request===copyRequest&&owner===currentUser)notify(msg("copy.imageError"));
  }
};
async function mutation(path,method){
  if(!selected||busy)return;
  const owner=currentUser?.id,id=selected.id;
  const position=clips.findIndex(clip=>clip.id===id);
  busy=true;
  try{
    await api(`/api/clips/${encodeURIComponent(id)}${path}`,{method});
    if(owner!==currentUser?.id)return;
    const returnToList=selected?.id===id&&
      (method==="DELETE"||(view==="pinned"&&selected.pinned));
    countsNeeded=true;
    if(method==="DELETE"){
      if(selected?.id===id)selected=null;
      notify(msg("delete.done"));
    }
    await refresh();
    if(returnToList&&owner===currentUser?.id&&!selected&&!$("#library-view").hidden){
      const next=clips[Math.min(position,clips.length-1)];
      const target=next?document.querySelector(`.clip-row[data-id="${CSS.escape(next.id)}"]`):$("#search");
      target?.focus();
    }
  }catch(error){if(owner===currentUser?.id)notify(errorMessage(error));}
  finally{busy=false;}
}
function confirmDeletion(message){
  const dialog=$("#confirm-delete");
  if(dialog.open)return Promise.resolve(false);
  setText($("#confirm-delete-message"),message);
  dialog.returnValue="";
  dialog.showModal();
  return new Promise(resolve=>{dialog.onclose=()=>resolve(dialog.returnValue==="delete");});
}
$("#pin").onclick=()=>mutation("/pin","POST");
$("#delete").onclick=async()=>{
  const id=selected?.id, owner=currentUser;
  if(id&&!busy&&await confirmDeletion(msg("delete.confirm"))&&selected?.id===id&&currentUser===owner)await mutation("","DELETE");
};
function closeExport(restoreFocus=false) {
  const options=$("#export-options");
  if(!options.open)return;
  options.open=false;
  if(restoreFocus)options.querySelector("summary").focus();
}
$("#export").onclick=()=>{closeExport(true);const url=URL.createObjectURL(new Blob([JSON.stringify(clips,null,2)],{type:"application/json"}));const a=node("a");a.href=url;a.download="yank-page.json";a.click();setTimeout(()=>URL.revokeObjectURL(url),1000);notify(msg("export.done",{count:clips.length}));};
$("#export-all").onclick=async()=>{
  const button=$("#export-all"),owner=currentUser?.id;if(!owner)return;
  closeExport(true);
  button.disabled=true;
  notify(msg("export.preparing"));
  try{
    const backup=await api("/api/export");if(owner!==currentUser?.id)return;
    const url=URL.createObjectURL(new Blob([JSON.stringify(backup,null,2)],{type:"application/json"}));
    const anchor=node("a");anchor.href=url;anchor.download="yank-backup.json";anchor.click();
    setTimeout(()=>URL.revokeObjectURL(url),1000);notify(msg("export.allDone"));
  }catch(error){notify(errorMessage(error));}finally{button.disabled=false;}
};
$("#select-all").onchange=event=>{
  if(event.target.checked)clips.forEach(clip=>checkedClips.add(clip.id));
  else checkedClips.clear();
  updateCheckedRows();
};
function updateCheckedRows(){
  document.querySelectorAll("input[data-check-id]").forEach(input=>{input.checked=checkedClips.has(input.dataset.checkId);});
  renderSelection();
}
$("#clear-selection").onclick=()=>{checkedClips.clear();updateCheckedRows();$("#select-all").focus();};
$("#delete-selected").onclick=async()=>{
  const owner=currentUser?.id, ids=[...checkedClips];
  if(busy||!owner||!ids.length||!await confirmDeletion(msg("bulk.confirm",{count:ids.length})))return;
  if(busy||currentUser?.id!==owner)return;
  busy=true;let removed=0;
  try{
    for(const id of ids){
      if(currentUser?.id!==owner)break;
      await api(`/api/clips/${encodeURIComponent(id)}`,{method:"DELETE"});
      checkedClips.delete(id);removed++;countsNeeded=true;
    }
    if(currentUser?.id===owner)notify(msg("bulk.done",{count:removed}));
  }catch(error){notify(msg("bulk.partial",{count:removed}));}
  finally{busy=false;if(currentUser?.id===owner){await refresh();if(!checkedClips.size&&view!=="devices"&&view!=="accounts"&&document.activeElement===document.body)(clips.length?$("#select-all"):$("#search")).focus();}}
};
document.addEventListener("pointerdown",event=>{
  document.documentElement.dataset.pointer="";
  if(!event.target.closest("#export-options"))closeExport();
});
document.addEventListener("keydown",event=>{
  delete document.documentElement.dataset.pointer;
  if(!token||$("#library-view").hidden||event.target.closest("dialog")||event.isComposing||event.keyCode===229||event.ctrlKey||event.metaKey||event.altKey)return;
  const search=event.target===$("#search");
  if(event.key==="Escape"){
    if($("#export-options").open&&event.target.closest("#export-options")){
      event.preventDefault();closeExport(true);return;
    }
    if(search&&$("#search").value){event.preventDefault();$("#clear-search").click();}
    else if(!search&&selected){event.preventDefault();closeDetail();}
    return;
  }
  if(!search&&event.target.closest("input,textarea,select,summary"))return;
  if(event.key==="/"){
    if(search)return;
    event.preventDefault();
    if(selected&&compactHistory.matches)closeDetail();
    $("#search").focus();return;
  }
  if(event.shiftKey||$("#library-layout").inert)return;
  const interactive=event.target.closest("button,a,[role=button]");
  if(interactive&&!interactive.classList.contains("clip-row"))return;
  if(event.key==="Enter"&&(search||interactive?.classList.contains("clip-row"))){
    if(event.repeat){event.preventDefault();return;}
    const clip=search?clips[0]:clips.find(clip=>clip.id===interactive.dataset.id);
    if(!clip)return;
    event.preventDefault();
    if(clip.text)copyText(clip);
    else select(clip.id);
    return;
  }
  if(!["ArrowDown","ArrowUp"].includes(event.key)||!clips.length)return;
  if(!search&&!interactive)return;
  event.preventDefault();
  const current=search?-1:clips.findIndex(clip=>clip.id===(interactive?.dataset.id||selected?.id));
  const index=Math.max(0,Math.min(clips.length-1,current+(event.key==="ArrowDown"?1:-1)));
  const id=clips[index].id;
  if(!compactHistory.matches)select(id,false);
  document.querySelector(`.clip-row[data-id="${CSS.escape(id)}"]`)?.focus();
});
async function loadAccounts(signal,gen=generation){
  const owner=currentUser?.id;
  const users=await api("/api/accounts",{signal});
  if(gen!==generation||!owner||currentUser?.id!==owner)return;
  $("#accounts").replaceChildren();
  for(const user of users){
    const card=node("article","device-card");
    card.append(node("span","tag",user.admin?msg("accounts.admin"):msg("accounts.user")),node("h3","",user.username));
    if(user.id!==owner){
      const button=node("button","button danger",msg("accounts.delete"));
      button.onclick=async()=>{
        if(!await confirmDeletion(msg("accounts.deleteConfirm",{username:user.username}))||currentUser?.id!==owner)return;
        button.disabled=true;
        try{
          await api(`/api/accounts/${encodeURIComponent(user.id)}`,{method:"DELETE"});
          if(currentUser?.id!==owner||view!=="accounts")return;
          await loadAccounts();
          if(document.activeElement===document.body)$("#new-username").focus();
          notify(msg("accounts.deleted"));
        }catch(error){notify(errorMessage(error));}
        finally{button.disabled=false;}
      };
      const reset=node("button","button secondary",msg("accounts.reset"));reset.onclick=()=>openPassword(user);
      const actions=node("div","account-actions");actions.append(reset,button);card.append(actions);
    }
    $("#accounts").append(card);
  }
}
$("#create-account").onsubmit=async e=>{e.preventDefault();const button=e.submitter;button.disabled=true;setText($("#account-error"),"");try{await api("/api/accounts",{method:"POST",body:JSON.stringify({username:$("#new-username").value,password:$("#new-password").value,admin:$("#new-admin").checked})});$("#create-account").reset();await loadAccounts();notify(msg("accounts.created"));}catch(err){setText($("#account-error"),errorMessage(err));}finally{button.disabled=false;}};
render();
api("/api/session").then(user=>{currentUser=user;token="session";$("#accounts-nav").hidden=!user.admin;refresh();}).catch(()=>{});

let passwordTarget = null;
function openPassword(user) {
  passwordTarget = user.id === currentUser?.id ? null : user;
  $("#settings").close();
  $("#password-form").reset();
  setText($("#password-error"),"");
  setText($("#password-title"),passwordTarget ? msg("password.resetTitle",{username:user.username}) : msg("password.change"));
  $("#old-password-label").hidden = !!passwordTarget;
  $("#old-password").hidden = !!passwordTarget;
  $("#old-password").required = !passwordTarget;
  $("#password-dialog").showModal();
  (passwordTarget?$("#replacement-password"):$("#old-password")).focus();
}
$("#change-password").onclick = () => openPassword(currentUser);
$("#close-password").onclick = () => $("#password-dialog").close();
$("#password-form").onsubmit = async e => {
  e.preventDefault();
  const button = e.submitter;
  button.disabled = true;
  setText($("#password-error"),"");
  try {
    await api(passwordTarget ? `/api/accounts/${encodeURIComponent(passwordTarget.id)}/password` : "/api/password", {
      method: "POST", body: JSON.stringify({ old_password: $("#old-password").value, new_password: $("#replacement-password").value })
    });
    $("#password-form").reset();
    $("#password-dialog").close();
    if (!passwordTarget) {
      clearSession(); openSettings();
    }
    notify(msg("password.updated"));
  } catch (err) { setText($("#password-error"),errorMessage(err)); }
  finally { button.disabled = false; }
};

for (const id of ["#replacement-password", "#new-password"]) {
  const input = $(id);
  input.oninput = () => {
    const bytes = new TextEncoder().encode(input.value).length;
    input.setCustomValidity(bytes >= 8 && bytes <= 1024 ? "" : t("password.invalid"));
  };
}

// Locale changes only update text and attributes. No refresh, dialog reset or DOM replacement.
YankI18n.subscribe(() => {
  applyTheme();
  document.querySelectorAll("[data-record-title]").forEach(checkbox=>checkbox.setAttribute("aria-label",t("bulk.record",{title:checkbox.dataset.recordTitle})));
  for (const id of ["#replacement-password", "#new-password"]) $(id).oninput();
});
