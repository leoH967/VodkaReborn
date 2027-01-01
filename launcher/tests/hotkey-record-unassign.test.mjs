import fs from 'node:fs'
import vm from 'node:vm'
import assert from 'node:assert/strict'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'
const raw=fs.readFileSync(new URL('../src/pages/settings/hotkeys.ts',import.meta.url),'utf8');
const js=stripTypeScriptTypes(raw.replace(/^import .*\n/gm,''),{mode:'strip'}).replace(/\bexport\s+/g,'');
const events=new Map(),timers=new Map();let nextId=0,uuid=0,configOpts={root:'D:/native',candidateTest:true,productGraphics:{quality:'quality',frameGeneration:'off'}};
const doc={activeElement:null};
const fakeWindow={crypto:{randomUUID:()=>('00000000-0000-4000-8000-'+String(++uuid).padStart(12,'0'))},
 setTimeout(fn,ms){timers.set(++nextId,{fn,ms});return nextId},clearTimeout(i){timers.delete(i)},
 addEventListener(type,fn,opts){const list=events.get(type)??[];list.push({fn,opts});events.set(type,list)}};
function fire(type,props={}){const e={key:'',code:'',keyCode:0,repeat:false,isComposing:false,shiftKey:false,ctrlKey:false,altKey:false,metaKey:false,prevented:false,stopped:false,preventDefault(){this.prevented=true},stopImmediatePropagation(){this.stopped=true},...props};for(const l of [...(events.get(type)??[])]){if(l.opts?.signal?.aborted)continue;l.fn(e);if(l.opts?.once)events.set(type,(events.get(type)??[]).filter(x=>x!==l));if(e.stopped)break}return e}
function makeBtn(kind,id,tag){const attr=Object.fromEntries([...tag.matchAll(/([a-z][a-z0-9-]*)="([^"]*)"/g)].map(m=>[m[1],m[2]]));return {kind,id,disabled:/\sdisabled(?:\s|>)/.test(tag),isConnected:true,dataset:{[kind]:id},textContent:kind==='hkRecord'?'Record':kind==='hkUnassign'?'Unassign':id,attrs:attr,focus(){doc.activeElement=this},setAttribute(k,v){this.attrs[k]=v},removeAttribute(k){delete this.attrs[k]},closest(){return this}}}
function makeRoot(){let html='',buttons=new Map();return {isConnected:true,onclick:null,onchange:null,get innerHTML(){return html},set innerHTML(v){html=v;for(const b of buttons.values())b.isConnected=false;buttons=new Map();for(const m of v.matchAll(/<button[^>]*>/g)){const hit=m[0].match(/data-hk-(record|unassign|action|renderer)="([^"]+)"/);if(hit){const kind='hk'+hit[1][0].toUpperCase()+hit[1].slice(1);buttons.set(kind+':'+hit[2],makeBtn(kind,hit[2],m[0]));}}},querySelector(q){const m=q.match(/\[data-hk-record="([^"]+)"\]/);if(m)return buttons.get('hkRecord:'+m[1])??null;const k=q.match(/^#hk-(.+)$/);return k?buttons.get('hkRecord:'+k[1])??null:null},button(kind,id){return buttons.get(kind+':'+id)}}}
const host=root=>({querySelector:q=>q==='.hotkeys-page'?root:null});
const state={config:{paths:{dataDir:'D:/classic',larpExe:'D:/classic.exe',bindings:'D:/bindings',gameDir:'D:/game'}},process:{active:false},updateRevision:0};const calls=[],browserCalls=[],returns=[],confirmations=[];
const ctx=vm.createContext({console,JSON,Promise,AbortController,CSS:{escape:s=>s},document:doc,window:fakeWindow,state,t:s=>s,esc:s=>String(s),nativeHotkeyOptions:()=>configOpts,rememberClassicShortcutSnapshot(){},confirmAction:async(...args)=>{confirmations.push(args);return true},flushPendingWrites:async()=>true,invoke:async(cmd,arg)=>{if(cmd==='hotkey_record_browser_accelerators'){browserCalls.push({cmd,arg});return arg.active;}calls.push({cmd,arg});if(!returns.length)throw Error('unexpected IPC');return returns.shift()},assert,fire,makeRoot,host,state,calls,browserCalls,returns,confirmations,doc,setOpts:o=>{configOpts=o}});
vm.runInContext(js,ctx);
const fixture=`(async()=>{let n=0;const chk=(v,m)=>{assert.ok(v,m);n++};
const funcs=Array.from({length:24},(_,i)=>'F'+(i+1)),stock=[...funcs,'Insert','Home','End','PageUp','PageDown','Pause','ScrollLock','PrintScreen','LBracket','RBracket'],product=stock.filter(k=>k!=='F10');
const row=(id,def,choices,locked=false)=>({id,configuredKey:def,defaultKey:def,supported:true,available:null,locked,privateUnverified:locked,conflicts:[],knownTitleBindingOverlap:false,choices});
const snap=(r='native',rev='r1')=>({renderer:r,revision:rev,writable:true,runtimeVerified:false,appliesNextLaunch:true,profileActive:true,warning:null,knownTitleKeys:[],...(r==='native'?{productHotkeyScope:'candidate-test'}:{classicHotkeyTestScope:true}),rows:r==='native'?[row('panel_key','F9',product),row('frame_log_key','F6',product),row('menu_key','F10',stock,true),row('fullscreen_key','F11',stock,true),row('vehicle_auto_center_key','F7',stock,true),row('cursor_capture_key','F8',stock,true)]:[row('panel_key','F9',stock),row('pt_toggle_key','F3',stock)]});
let current;const reset=(r='native')=>{unmountHotkeys();drafts.clear();setOpts({root:'D:/native',candidateTest:true,productGraphics:{quality:'quality',frameGeneration:'off'}});renderer=r;fixedRenderer=r;state.process.active=false;const d=draft();d.snapshot=snap(r);lastPaintScope=scope(r);lastPaintAllowed=true;lastPaintRuntimeBusy=false;lastPaintUpdateRevision=state.updateRevision;current=makeRoot();mountHotkeys(host(current),r);return d};
const click=(kind,id)=>{const b=current.button(kind,id);assert.ok(b);current.onclick({target:b});return b};
const start=id=>{const b=current.button('hkRecord',id);assert.ok(b&&!b.disabled);return click('hkRecord',id)};
let d=reset();chk(!current.innerHTML.includes('data-hk-select')&&!current.innerHTML.includes('<select')&&current.onchange===null,'no redundant dropdown or change handler in Native');
chk(current.innerHTML.includes('data-hk-current="panel_key">F9')&&current.innerHTML.includes('data-hk-unassign="panel_key"'),'visible current binding plus explicit Unassign');
chk(!current.button('hkRecord','menu_key')&&current.button('hkRecord','fullscreen_key').disabled&&current.button('hkUnassign','fullscreen_key').disabled,'hidden fixed F10 menu and locked action cannot edit');
chk(current.button('hkRecord','panel_key').attrs['aria-describedby']==='hk-current-panel_key'&&current.button('hkRecord','panel_key').attrs.title.includes('F24')&&!current.button('hkRecord','panel_key').attrs.title.includes('F10'),'accessibility and real supported key tooltip');
let b=start('panel_key');chk(b.textContent==='Press key (Esc cancels)'&&doc.activeElement===b,'record starts with real focus');
let e=fire('keydown',{key:'F12',code:'F12',keyCode:123});chk(e.prevented&&e.stopped&&d.edits.get('panel_key')==='F12'&&!capture,'previously artificial F12 restriction removed');
chk(current.innerHTML.includes('data-hk-current="panel_key">F12')&&doc.activeElement===current.button('hkRecord','panel_key')&&!calls.length,'record updates visible key and returns focus without write');
start('frame_log_key');fire('keydown',{key:'Unidentified',code:'F24',keyCode:0});chk(d.edits.get('frame_log_key')==='F24','actual generic F24 from physical code');
start('panel_key');fire('keydown',{key:'Unidentified',code:'',keyCode:0x81});chk(d.edits.get('panel_key')==='F18','generic Win32 F18 fallback');
b=start('panel_key');fire('keydown',{key:'1',code:'Digit1',keyCode:49});chk(!!capture&&d.edits.get('panel_key')==='F18'&&b.textContent==='Choose a supported key (Esc cancels)','plain digit from Fn layer is not fabricated as F key');
fire('keydown',{key:'F10',code:'F10',keyCode:121});chk(!!capture&&d.edits.get('panel_key')==='F18','Native product F10 remains reserved');
fire('keydown',{key:'F2',ctrlKey:true});chk(!!capture&&d.edits.get('panel_key')==='F18','modifier chords remain unsupported');
fire('keydown',{key:'F2'});chk(!capture&&d.edits.get('panel_key')==='F2','generic ordinary F2 accepted');
start('panel_key');fire('keydown',{key:'F7'});chk(changedCoreConflicts(d)&&current.button('hkAction','apply').disabled,'actual occupied F7 conflict blocks Apply');
click('hkUnassign','panel_key');chk(d.edits.has('panel_key')&&d.edits.get('panel_key')===null&&current.innerHTML.includes('data-hk-current="panel_key">Unassigned')&&current.button('hkUnassign','panel_key').disabled,'Unassign stages explicit null, visibly disabled when already clear');
chk(doc.activeElement===current.button('hkRecord','panel_key')&&!calls.length,'Unassign restores keyboard focus, no implicit save');
start('panel_key');const session=capture;paint();chk(capture===session&&current.button('hkRecord','panel_key').textContent===session.prompt,'same-scope repaint retains current capture');fire('keydown',{key:'F9'});chk(!d.edits.has('panel_key')&&!capture,'record default clears staged edit');
chk(privateFreeUnavailable(d)&&current.button('hkAction','free').disabled,'whole Free still honest for actual locked F7/F8/F11');
d=reset();d.snapshot.knownTitleKeys=['F12'];start('panel_key');fire('keydown',{key:'F12'});chk(titleOverlap(d,d.snapshot.rows[0])&&!changedCoreConflicts(d),'known title overlap remains separately confirmable');
let saved=snap('native','r2');saved.rows[0].configuredKey='F12';saved.knownTitleKeys=['F12'];returns.push(saved);await apply(d);
chk(confirmations.length===1&&calls.at(-1).cmd==='save_hotkeys'&&calls.at(-1).arg.expectedRevision==='r1'&&calls.at(-1).arg.confirmGameConflicts===true&&calls.at(-1).arg.change.edits[0].key==='F12','Apply preserves actual exact revision, game overlap confirmation and generic assignment');
chk(!d.edits.size&&current.innerHTML.includes('data-hk-current="panel_key">F12')&&d.notice.startsWith('Saved.'),'actual returned readback replaces draft');
click('hkUnassign','panel_key');saved=snap('native','r3');saved.rows[0].configuredKey=null;returns.push(saved);await apply(d);
chk(calls.at(-1).arg.expectedRevision==='r2'&&calls.at(-1).arg.change.edits[0].key===null&&!d.edits.size&&current.innerHTML.includes('data-hk-current="panel_key">Unassigned'),'explicit null persists only through Apply');
d=reset('classic');chk(!current.innerHTML.includes('<select')&&current.innerHTML.includes('data-hk-current="panel_key">F9'),'Classic same record-only UI');
start('panel_key');fire('keydown',{key:'F10'});chk(d.edits.get('panel_key')==='F10','Classic retired F10 menu does not impose Native reservation');
start('panel_key');fire('keydown',{code:'Insert'});chk(d.edits.get('panel_key')==='Insert','Classic generic named key remains accepted');
click('hkUnassign','panel_key');chk(d.edits.get('panel_key')===null,'Classic same null stage');
d.snapshot.writable=false;paint();chk(current.button('hkRecord','panel_key').disabled&&current.button('hkUnassign','panel_key').disabled,'read-only Classic gate unchanged');
d=reset();start('panel_key');setOpts({root:'D:/native',candidateTest:true,productGraphics:{quality:'performance',frameGeneration:'off'}});fire('keydown',{key:'F12'});chk(!capture&&!d.edits.size,'stale provider scope rejects input');
d=reset();start('panel_key');fire('blur');fire('keydown',{key:'F12'});chk(!capture&&!d.edits.size,'actual blur cancellation preserved');
start('panel_key');const token=capture.token;click('hkUnassign','panel_key');await browserCaptureQueue;chk(!capture&&d.edits.get('panel_key')===null&&browserCalls.some(c=>c.arg.token===token&&!c.arg.active),'Unassign cancels exact browser capture lease');
console.log('PASS '+n+' actual source Record/Unassign/generic-domain DOM/IPC fixtures (no Windows physical input or runtime approval claim)');})()`;
test('renderer Record-only and Unassign share the actual scoped generic key domain', async()=>{await vm.runInContext(fixture,ctx)})
