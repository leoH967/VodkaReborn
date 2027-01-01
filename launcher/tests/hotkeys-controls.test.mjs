import assert from 'node:assert/strict'
import test from 'node:test'
import { Script } from 'node:vm'
import ts from 'typescript'
import { launcherScript, modules } from './launcher-source.mjs'

// Exercise actual Controls page transaction functions, not a parallel mock
// implementation. No Win32 input, title launch or filesystem writes.
const file = modules.find(m => m.fileName.endsWith('settings/hotkeys.ts'))
assert.ok(file)
const legacy = modules.find(m => m.fileName.endsWith('settings/legacy-shortcuts.ts'))
assert.ok(legacy)
const authority = legacy.statements.filter(n => ts.isFunctionDeclaration(n) && ['legacyShortcutScope','classicSnapshotStatus','authoritativeClassicConflict'].includes(n.name?.text))
assert.equal(authority.length,3)
const source = file.statements.filter(n => !ts.isImportDeclaration(n)).concat(authority).map(n => n.getText().replace(/^export /,'')).join('\n')
const script = new Script(launcherScript(source + '\nglobalThis.hk={draft,set,key,changedCoreConflicts,unavailableTitleCheck,preset,apply,authoritativeClassicConflict,capturedKey,select:r=>{renderer=r}}'),
  { filename: 'launcher:hotkeys' })
const row = (id, configuredKey, locked=false) => ({
  id,configuredKey,defaultKey:configuredKey,supported:true,available:null,locked,conflicts:[],
  choices:['F1','F2','F3','F6','F8','F9','F10','F11','F12','F24','LBracket'],knownTitleBindingOverlap:false,
})
const snapshot = () => ({renderer:'classic',revision:'revision-1',writable:true,runtimeVerified:true,profileActive:true,
  appliesNextLaunch:true,warning:null,knownTitleKeys:[],rows:[
    row('panel_key','F9'),row('first_person_key','F10'),row('pt_split_key','F2'),row('advisor_dismiss_key','F11'),
    row('vehicle_auto_center_key','F8',true),row('cursor_capture_key','F6'),row('diagnostic_capture_key','F6'),
  ]})
function fixture() {
  const calls=[], dialogs=[]
  const state={config:{paths:{larpExe:'core',dataDir:'profile',gameDir:'game',bindings:'bindings'}},t:String,esc:String,
    nativeHotkeyOptions:()=>({root:'native-root'}),rememberClassicShortcutSnapshot(){},flushPendingWrites:async()=>{},confirmAction:async(...args)=>{dialogs.push(args);return true},
    invoke:async(command, args)=>{calls.push([command,structuredClone(args)]);return snapshot()},
    bindingKeyId:k=>/^F\d+$/.test(k)?111+Number(k.slice(1)):k, AbortController,
  }
  script.runInNewContext(state)
  const d=state.hk.draft()
  d.snapshot=snapshot()
  return {state,hk:state.hk,d,calls,dialogs}
}

test('unverified runtime remains inert even if actions are listed',async()=>{
  const {hk,d,calls}=fixture()
  d.snapshot.runtimeVerified=false; d.snapshot.writable=false
  hk.set(d,d.snapshot.rows[0],null)
  await hk.apply(d)
  assert.equal(d.edits.size,0)
  assert.equal(calls.length,0)
})

test('free profile stages only unlocked target keys and keeps F9/F10',async()=>{
  const {hk,d,calls,dialogs}=fixture()
  await hk.preset(d,'free')
  assert.equal(calls.length,0)
  assert.equal(dialogs.length,1)
  assert.equal(d.edits.has('panel_key'),false)
  assert.equal(d.edits.has('first_person_key'),false)
  assert.equal(d.edits.has('vehicle_auto_center_key'),false)
  assert.equal(d.edits.get('pt_split_key'),null)
  assert.equal(d.edits.get('advisor_dismiss_key'),null)
  await hk.apply(d)
  assert.equal(calls[0][0],'save_hotkeys')
  assert.equal(calls[0][1].expectedRevision,'revision-1')
  assert.equal(calls[0][1].change.operation,'edit')
  assert.equal(calls[0][1].change.edits.length,4)
  assert.equal(calls[0][1].renderer,'classic')
  assert.equal(d.edits.size,0)
})

test('new internal duplicate fails, an atomic swap can apply',async()=>{
  const {hk,d,calls}=fixture()
  hk.set(d,d.snapshot.rows[0],'F2')
  assert.ok(hk.changedCoreConflicts(d))
  await hk.apply(d)
  assert.equal(calls.length,0)
  hk.set(d,d.snapshot.rows[2],'F9')
  assert.ok(!hk.changedCoreConflicts(d))
  await hk.apply(d)
  assert.equal(calls[0][1].change.edits.length,2)
})

test('new game overlap requires explicit confirmation; stale save preserves draft',async()=>{
  const {state,hk,d,calls}=fixture()
  d.snapshot.knownTitleKeys=['F12']
  hk.set(d,d.snapshot.rows[0],'F12')
  state.confirmAction=async()=>false
  await hk.apply(d);assert.equal(calls.length,0)
  state.confirmAction=async()=>true
  state.invoke=async(command,args)=>{calls.push([command,args]);throw new Error('stale revision')}
  await hk.apply(d)
  assert.equal(calls[0][1].confirmGameConflicts,true)
  assert.match(d.notice,/stale revision/)
  assert.equal(d.edits.get('panel_key'),'F12')
})

test('unknown title bindings permit disabling but not new assignment',async()=>{
  const {hk,d,calls}=fixture()
  d.snapshot.knownTitleKeys=null
  hk.set(d,d.snapshot.rows[0],'F12')
  assert.ok(hk.unavailableTitleCheck(d))
  await hk.apply(d);assert.equal(calls.length,0)
  hk.set(d,d.snapshot.rows[0],null)
  assert.ok(!hk.unavailableTitleCheck(d))
  await hk.apply(d);assert.equal(calls[0][1].change.edits[0].key,null)
})

test('renderer and scope drafts are isolated; supported physical keys are canonical',()=>{
  const {state,hk,d}=fixture()
  hk.set(d,d.snapshot.rows[0],null)
  hk.select('native')
  assert.notEqual(hk.draft(),d)
  hk.select('classic')
  assert.equal(hk.draft().edits.get('panel_key'),null)
  state.config.paths.dataDir='different'
  assert.notEqual(hk.draft(),d)
  assert.equal(hk.capturedKey({key:'F24',keyCode:135}),'F24')
  assert.equal(hk.capturedKey({key:'?',keyCode:219}),'LBracket')
  assert.equal(hk.capturedKey({key:'M',keyCode:77}),null)
})

test('verified sidecar releases disabled historical keys, unverified falls back',async()=>{
  const {state,hk}=fixture()
  const s=snapshot()
  s.rows[0].configuredKey=null
  state.invoke=async()=>s
  assert.equal(await hk.authoritativeClassicConflict('F9'),false)
  assert.equal(await hk.authoritativeClassicConflict('F2'),true)
  s.runtimeVerified=false
  assert.equal(await hk.authoritativeClassicConflict('F9'),undefined)
})
