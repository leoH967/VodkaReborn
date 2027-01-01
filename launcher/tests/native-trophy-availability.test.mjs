import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import vm from 'node:vm'
import test from 'node:test'
import assert from 'node:assert/strict'
const source=stripTypeScriptTypes(readFileSync(new URL('../src/pages/trophies.ts',import.meta.url),'utf8'))
  .replace(/^import[^\n]*\n/gm,'').replace(/^export\s*\{[^\n]*\}\s*$/gm,'')
test('Native requires current exact scoped reply, never calls Classic data reader or shows unverified counts; Classic remains available',async()=>{
  let native=true, candidate=true
  const calls=[]
  const state={config:{activeProfile:'Classic profile',paths:{dataDir:'classic-data',gameDir:'title',larpExe:'classic-core'}}}
  let reply={nativeAvailable:false,recorded:false,trophies:[]}
  const context=vm.createContext({
    nativeSelected:()=>native,nativeHotkeyOptions:()=>({root:'native-root',candidateTest:candidate}),state,t:s=>s,esc:s=>s,
    document:{getElementById:()=>null},
    invoke:async (name,args)=>{calls.push({name,args});return await reply},
  })
  vm.runInContext(source+'\nglobalThis.actual={trophiesPage,refresh,observed:()=>snapshot}',context)
  const {trophiesPage,refresh,observed}=context.actual
  assert.match(trophiesPage.render(),/id="trophy-explorer" hidden/)
  await refresh()
  assert.equal(calls[0].name,'list_native_trophies')
  assert.equal(calls[0].args.root,'native-root')
  assert.equal(calls[0].args.candidateTest,true)
  assert.match(trophiesPage.render(),/id="trophy-explorer" hidden/)
  assert.equal(observed().nativeAvailable,false)
  reply={nativeAvailable:true,scope:'shared',recorded:true,trophies:[{id:1,percent:100,unlockedAt:null}]}
  await refresh()
  assert.doesNotMatch(trophiesPage.render(),/id="trophy-explorer" hidden/)
  assert.equal(observed().trophies[0].percent,100)
  candidate=false
  assert.match(trophiesPage.render(),/id="trophy-explorer" hidden/,'never reuse copied candidate proof in ordinary scope')
  native=false
  reply={recorded:true,trophies:[{id:2,percent:100,unlockedAt:123}]}
  await refresh()
  assert.equal(calls.at(-1).name,'list_trophies')
  assert.equal(calls.at(-1).args.dataDir,'classic-data')
  assert.equal(observed().trophies[0].id,2)
  let resolve
  reply=new Promise(r=>resolve=r)
  const pending=refresh()
  native=true;candidate=true
  const pendingNative=refresh()
  resolve({recorded:true,trophies:[{id:3,percent:100}]})
  await Promise.all([pending,pendingNative])
  assert.match(trophiesPage.render(),/id="trophy-explorer" hidden/,'no unscoped or stale Classic reply enables Native')
})

test('Classic empty successful readback offers guidance without treating errors, loading, earned or in-progress trophies as waiting',async()=>{
  let native=false,reply={recorded:false,trophies:[]}
  const ctx=vm.createContext({nativeSelected:()=>native,nativeHotkeyOptions:()=>({root:'native-root'}),state:{config:{paths:{dataDir:'classic-data',gameDir:'title',larpExe:'core'}}},t:s=>s,esc:s=>s,document:{getElementById:()=>null},invoke:async()=>await reply})
  vm.runInContext(source+'\nglobalThis.actual={refresh,classicWaitingForFirstReport}',ctx)
  const {refresh,classicWaitingForFirstReport:waiting}=ctx.actual
  assert.equal(waiting(),false)
  await refresh();assert.equal(waiting(),true)
  reply={recorded:true,trophies:[]};await refresh();assert.equal(waiting(),true)
  reply={recorded:true,trophies:[{id:1,percent:20,unlockedAt:null}]};await refresh();assert.equal(waiting(),false)
  reply={recorded:true,trophies:[{id:1,percent:100,unlockedAt:123}]};await refresh();assert.equal(waiting(),false)
  reply=Promise.reject(new Error('permission denied'));await refresh();assert.equal(waiting(),false)
  let resolve;reply=new Promise(r=>resolve=r);const reading=refresh();assert.equal(waiting(),false)
  resolve({recorded:false,trophies:[]});await reading;assert.equal(waiting(),true)
  native=true;assert.equal(waiting(),false)
})
