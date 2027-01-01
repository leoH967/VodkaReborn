import assert from 'node:assert/strict'
import test from 'node:test'
import { runInNewContext } from 'node:vm'
import ts from 'typescript'
import { launcherScript, modules } from './launcher-source.mjs'

const file=modules.find(m=>m.fileName==='pages/enginehook.ts')
const nodes=file.statements.filter(n=>ts.isFunctionDeclaration(n)&&['adoptObserved','observedLabel'].includes(n.name?.text))
const ctx={t:String}
runInNewContext(launcherScript(nodes.map(n=>n.getText()).join('\n')),ctx)
const opts={root:'D:/Native',resolution:'1440p',upscaler:'fsr4',renderScale:50,conversionThreads:1,allowLowMemorySmoke:false}
const seen={resolution:'1080p',upscaler:'rockstar',renderScale:67,rawRenderScale:'67',launcherRepresentable:true}

test('Native readback updates only managed graphics without requesting a settings write',()=>{
  const next=ctx.adoptObserved(opts,seen,false)
  assert.equal(next.resolution,'1080p')
  assert.equal(next.upscaler,'rockstar')
  assert.equal(next.renderScale,67)
  assert.equal(next.root,opts.root)
  assert.equal(next.applySettings,undefined)
  assert.equal(opts.renderScale,50)
})
test('Native explicit choice and unsupported saved settings survive readback',()=>{
  assert.equal(ctx.adoptObserved(opts,seen,true),opts)
  const unsupported={...seen,resolution:'2160p',launcherRepresentable:false}
  assert.equal(ctx.adoptObserved(opts,unsupported,false),opts)
  assert.match(ctx.observedLabel(unsupported),/2160p/)
  assert.equal(ctx.adoptObserved(opts,{...seen,renderScale:41},false),opts)
})
test('fresh Native workspace is not hardcoded to D: and prerequisite installation never selects a renderer',()=>{
  const persisted=new Map()
  const mock={ config:{paths:{gameDir:'D:/Game'}},settingsLoaded:true,
    localStorage:{getItem:key=>persisted.get(key),setItem:(key,value)=>persisted.set(key,value)},
    t:String,esc:String,document:{getElementById:()=>null} }
  const body=file.statements.filter(n=>!ts.isImportDeclaration(n))
    .map(n=>n.getText().replace(/^export /,'')).join('\n')
  const api=runInNewContext(launcherScript(body+
    ';({nativeBaseSetupRoot,nativeBaseSetupAllowed,nativeBaseInstalled,nativeSelected,enterCandidate(){candidateTest=true}})'
  ),mock)
  assert.equal(api.nativeBaseSetupRoot(),'')
  assert.equal(api.nativeSelected(),false)
  api.nativeBaseInstalled('E:/Native')
  assert.equal(api.nativeBaseSetupRoot(),'E:/Native')
  assert.equal(api.nativeSelected(),false)
  const saved=JSON.parse(persisted.get('reborn-enginehook-preview-v1'))
  assert.equal(saved.root,'E:/Native')
  assert.equal(saved.selected,false)
  assert.equal(saved.applySettings,false)
  api.enterCandidate()
  assert.equal(api.nativeBaseSetupAllowed(),false)
  api.nativeBaseInstalled('F:/Other')
  assert.equal(api.nativeBaseSetupRoot(),'E:/Native')
})

test('Native settings write consent is one-start only, and read-only actions cannot request writes',async()=>{
  const persisted=new Map([['reborn-enginehook-preview-v1',JSON.stringify({selected:true})]])
  const mock={
    config:{paths:{gameDir:'D:/Game'}},settingsLoaded:true,
    localStorage:{getItem:key=>persisted.get(key),setItem:(key,value)=>persisted.set(key,value)},
    t:String,esc:String,confirmAction:async()=>true,setNotice(){},
    updateChrome(){},renderPane(){},document:{getElementById:()=>null},
  }
  // Execute the actual module's settings/request/consent logic. Only supply
  // a ready status and mock the host dialog/storage; keep the request token
  // and graphics consent checks real, rather than matching a return literal.
  const body=file.statements.filter(n=>!ts.isImportDeclaration(n))
    .map(n=>n.getText().replace(/^export /,'')).join('\n')
  const api=runInNewContext(launcherScript(body+
    ';({preflightNative,nativeLaunchMatches,nativeSettingsApplied,establish(next,dirty){status=next;dirtySettings=dirty;statusKey=inputKey()}})'
  ),mock)
  const ready={prepared:true,canPlay:true,canPrepare:true,nativeUpdateAvailable:true,nativeFullKnownAvailable:true,blockers:[]}
  api.establish(ready,true)
  const play=await api.preflightNative('play')
  assert.equal(play.options.applySettings,true)
  assert.ok(play.fingerprint)
  assert.equal('fingerprint' in play.options,false)
  assert.equal(api.nativeLaunchMatches(play,'play'),true)
  assert.equal((await api.preflightNative('prewarm')).options.applySettings,true)
  assert.equal(await api.preflightNative('update'),null)
  assert.equal(await api.preflightNative('full-known'),null)
  api.nativeSettingsApplied()
  assert.equal(api.nativeLaunchMatches(play,'play'),false,'one-start consent invalidates old request')
  assert.equal(JSON.parse(persisted.get('reborn-enginehook-preview-v1')).applySettings,false)
  api.establish(ready,false)
  for(const action of ['play','prewarm','update','full-known']){
    const request=await api.preflightNative(action)
    assert.equal(request.options.applySettings,false,action)
    assert.equal(api.nativeLaunchMatches(request,action),true,action)
  }
})
