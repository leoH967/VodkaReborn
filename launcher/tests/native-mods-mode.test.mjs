import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import vm from 'node:vm'
import test from 'node:test'
import assert from 'node:assert/strict'

const source = stripTypeScriptTypes(readFileSync(new URL('../src/pages/mods.ts', import.meta.url), 'utf8'))
  .replace(/^import[^\n]*\n/gm,'')
  .replace(/^export\s*\{[^\n]*\}\s*$/gm,'')
function setup(initialNative) {
  let native=initialNative, catalogCalls=0, mounts=0, redraws=0, saves=0, actions=0
  const calls=[], notices=[]
  const state={
    config:{paths:{larpExe:'classic-runtime',modsDir:'classic-mods'},launch:{disableNativeMods:false}},
    mods:{old:true},modsRequest:0,modsBusy:false,tab:'Mods',
  }
  let wait
  const context=vm.createContext({
    nativeSelected:()=>native, profileEditBlocked:()=>false,
    t:s=>s, esc:s=>s, setNotice:(...a)=>notices.push(a),
    catalogPage:fn=>{catalogCalls++;return 'CATALOG '+fn()},
    renderMods:()=> 'CLASSIC MODS INSTALL CONTROLS',
    mountCatalog:()=>mounts++,
    views:{renderPane:()=>redraws++},
    state, saveConfig:async()=>{saves++},
    document:{querySelectorAll:()=>[],activeElement:null,body:{}},
    invoke:async (name,args)=>{calls.push(name);if(name==='list_mods'&&wait)return wait;if(name==='list_mods')return {new:true};return null},
    el:()=>null,
  })
  vm.runInContext(source+'\nglobalThis.actual={modsPage,refreshMods,changeMods,setMod,runModAction}',context)
  return {
    state, calls, notices, api:context.actual,
    setNative:v=>native=v,
    deferList:p=>wait=p,
    snapshot:()=>({catalogCalls,mounts,redraws,saves,actions}),
    action:()=>{actions++},
  }
}
test('Native mods never expose or mount Classic install/catalog controls or invoke Classic mutation',async()=>{
  const h=setup(true)
  const html=h.api.modsPage.render()
  assert.match(html,/Third-party Native mods are not supported yet/)
  assert.match(html,/Switch to Classic/)
  assert.doesNotMatch(html,/CATALOG|CLASSIC MODS INSTALL CONTROLS|<button|<input/)
  h.api.modsPage.mounted()
  await h.api.refreshMods()
  await h.api.setMod({kind:'native'},false)
  await h.api.runModAction('mods-open',{dataset:{folder:'classic'}})
  await h.api.changeMods(h.action)
  assert.deepEqual(h.calls,[])
  assert.equal(h.state.config.launch.disableNativeMods,false)
  const stats=h.snapshot()
  assert.equal(stats.catalogCalls,0);assert.equal(stats.mounts,0)
  assert.equal(stats.saves,0);assert.equal(stats.actions,0)
})
test('Classic Mods retains actual existing manager/catalog, inventory and toggles',async()=>{
  const h=setup(false)
  assert.match(h.api.modsPage.render(),/CATALOG CLASSIC MODS INSTALL CONTROLS/)
  h.api.modsPage.mounted()
  await h.api.refreshMods()
  await h.api.setMod({kind:'native'},false)
  await h.api.runModAction('mods-open',{dataset:{folder:'classic'}})
  assert.equal(h.snapshot().catalogCalls,1);assert.equal(h.snapshot().mounts,1)
  assert.deepEqual(h.calls,['list_mods','list_mod_profiles','open_mods_folder'])
  assert.equal(h.state.mods.new,true)
  assert.equal(h.state.config.launch.disableNativeMods,true)
  assert.equal(h.snapshot().saves,1)
})
test('in-flight Classic inventory cannot repopulate after switching to Native',async()=>{
  const h=setup(false)
  let resolve
  h.deferList(new Promise(r=>resolve=r))
  const pending=h.api.refreshMods()
  h.setNative(true)
  resolve({new:true})
  await pending
  assert.equal(h.state.mods.old,true)
  assert.equal(h.state.mods.new,undefined)
  assert.equal(h.snapshot().redraws,0)
  assert.match(h.api.modsPage.render(),/Third-party Native mods are not supported yet/)
})
