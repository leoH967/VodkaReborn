import assert from 'node:assert/strict'
import test from 'node:test'
import { runInNewContext } from 'node:vm'
import ts from 'typescript'
import { launcherScript, modules } from './launcher-source.mjs'

// Real frontend module logic, synthetic inspection/status only. No pins or GPU proof.
function fixture(confirm=true){
  const file=modules.find(m=>m.fileName==='pages/enginehook.ts')
  const storage=new Map([['reborn-enginehook-preview-v1',JSON.stringify({selected:true,root:'D:/Native'})]])
  const confirms=[]
  const mock={localStorage:{getItem:k=>storage.get(k),setItem:(k,v)=>storage.set(k,v)},config:{paths:{gameDir:'D:/Game'}},settingsLoaded:true,
    t:String,esc:String,confirmAction:async(...p)=>{confirms.push(p);return confirm},setNotice(){},updateChrome(){},renderPane(){},document:{getElementById:()=>null}}
  const body=file.statements.filter(n=>!ts.isImportDeclaration(n)).map(n=>n.getText().replace(/^export /,'')).join('\n')
  const exports=';({candidateProfileIdentity,inspectedCandidateProfiles,currentCandidateProfiles,validCandidateSelection,nativeReady,nativeCheckLabel,nativeRequestOptions,nativeHotkeyOptions,nativeLaunchMatches,preflightNative,nativeSettingsApplied,stageCandidateQuality,canEditNativeField,'+
    'inspect(next){status=next;const id=candidateProfileIdentity(next);candidateProfilesView=id?{...id,profiles:inspectedCandidateProfiles(next),aliasNeedsApply:{base:next.nativeProductProvider?.aliasNeedsApply===true,extended:next.nativeProductExtendedProvider?.aliasNeedsApply===true}}:null;statusKey=inputKey()},'+
    'establish(next){status=next;statusKey=inputKey()},select(q,r){dlssRequested=true;const ok=stageCandidateQuality(status,q,r);statusKey=inputKey();return ok},'+
    'frameGeneration(fg){candidateSelection={...candidateSelection,frameGeneration:fg};statusKey=inputKey()},display(v){options.nativeDisplayMode=v;statusKey=inputKey()},'+
    'enterCandidate(){candidateTest=true;statusKey=inputKey()},leaveCandidate(){endCandidateTest()},remember,current(){return {candidateTest,candidateSelection,candidateGraphicsRevision,dirtySettings,dlssRequested}}})'
  const api=runInNewContext(launcherScript(body+exports),mock)
  return {api,storage,confirms}
}
const revision='a'.repeat(64),scope='b'.repeat(64)
const local={state:'verifiedLocalFiles',srFilesVerified:true,fgFilesVerified:true,gpuCapabilityVerified:false,productApproved:false,detail:'synthetic only'}
const pf=(quality,renderScalePercent,renderWidth,renderHeight)=>({upscaler:'dlss-sr',quality,renderScalePercent,renderWidth,renderHeight,outputWidth:2560,outputHeight:1440,frameGenerationModes:['off','fsr3-sdk-default-2x','fsr3-sdk-default-2x-ready-off']})
const P=pf('performance',50,1280,720),B=pf('balanced',59,1505,847),Q=pf('quality',67,1706,960),U=pf('quality-custom-77',77,1969,1107)
const offered={root:'D:/Native',packageVerified:true,packageCommit:'synthetic-managed',prepared:true,canPlay:true,canPrepare:true,blockers:[],nativeUpdateAvailable:true,nativeSettingsScope:scope,nativeSettingsRevision:revision,nativeProductProbeScope:'production',nativeProductProbeProfiles:[P,B,Q,U],nativeProductProvider:local,nativeProductExtendedProvider:local}
const qualities=p=>Array.from(p,x=>x.quality)
test('ordinary typed inspection uses exact scope, Base P/B/Q, no candidate, extended or standby',()=>{
  const {api}=fixture()
  api.inspect(offered)
  assert.deepEqual(qualities(api.currentCandidateProfiles(offered)),['performance','balanced','quality'])
  assert.deepEqual(Array.from(api.currentCandidateProfiles(offered)[0].frameGenerationModes),['off','fsr3-sdk-default-2x'])
  for(const changed of [
    {...offered,nativeProductProbeScope:undefined},
    {...offered,nativeProductProbeScope:'candidate'},
    {...offered,nativeCandidateTestScope:true},
    {...offered,privateMenuReview:true},
    {...offered,prepared:false},
    {...offered,nativeProductProvider:{...local,srFilesVerified:false}},
    {...offered,nativeProductProbeProfiles:undefined,nativeProductGraphicsProfiles:[P]},
  ]) {api.inspect(changed);assert.equal(api.currentCandidateProfiles(changed).length,0)}
  const noPair={...offered,nativeProductProvider:{...local,fgFilesVerified:false}}
  api.inspect(noPair)
  assert.deepEqual(Array.from(api.currentCandidateProfiles(noPair)[0].frameGenerationModes),['off'])
  api.inspect({...offered,nativeProductProbeProfiles:[{...P,renderWidth:1281}]})
  assert.equal(api.currentCandidateProfiles(offered).length,0)
})
test('ordinary Play emits exact typed request/revision without candidate flag, archive or persistent consent',async()=>{
  const {api,storage,confirms}=fixture()
  api.inspect(offered);assert.equal(api.select('quality'),true)
  assert.equal(api.nativeReady(),true)
  assert.equal(api.nativeCheckLabel(),'Ready to play')
  api.frameGeneration('fsr3-sdk-default-2x')
  const req=await api.preflightNative('play')
  assert.ok(req);assert.equal(req.options.productGraphics.quality,'quality');assert.equal(req.options.productGraphics.frameGeneration,'fsr3-sdk-default-2x')
  assert.equal(req.options.candidateTest,undefined);assert.equal(req.options.localNativeCandidateArchive,undefined)
  assert.equal(req.options.applySettings,true);assert.equal(req.options.expectedSettingsRevision,revision);assert.equal(req.options.nativeProviderTransition,undefined)
  assert.equal(api.nativeLaunchMatches(req,'play'),true)
  assert.equal(confirms.some(x=>x[0]==='Validate & Start Test'),false)
  const hot=api.nativeHotkeyOptions();assert.equal(hot.applySettings,false);assert.equal(hot.candidateTest,undefined);assert.equal(hot.productGraphics.quality,'quality')
  for(const purpose of ['prepare','prewarm','benchmark','update','full-known']){
    const x=api.nativeRequestOptions(offered,true,purpose);assert.equal(x.productGraphics,undefined);assert.equal(x.applySettings,false)
  }
  for(const action of ['prepare','prewarm','benchmark']){
    assert.equal(await api.preflightNative(action),null)
  }
  assert.equal(api.current().dirtySettings,true,'non-Play refuses without consuming typed apply consent')
  api.remember();const saved=JSON.parse(storage.get('reborn-enginehook-preview-v1'))
  assert.equal(saved.productGraphics,undefined);assert.equal(saved.candidateTest,undefined);assert.equal(saved.applySettings,false)
  api.nativeSettingsApplied();assert.equal(api.current().candidateGraphicsRevision,null)
})
test('saved exact ordinary quality can select Off without INI write; stale revision/scope and Windowed FG fail closed',async()=>{
  const {api}=fixture()
  const saved={...offered,nativeProductConfiguredQuality:'balanced',observedSettings:{upscaler:'dlss-sr',resolution:'1440p',renderScale:59}}
  api.inspect(saved);assert.equal(api.select('balanced'),true)
  assert.equal(api.current().candidateGraphicsRevision,null)
  assert.equal((await api.preflightNative('play')).options.applySettings,false)
  api.frameGeneration('fsr3-sdk-default-2x');api.display('windowed')
  assert.equal(api.validCandidateSelection(saved),false);assert.equal(await api.preflightNative('play'),null)
  api.display('borderless');api.select('quality')
  api.establish({...saved,nativeSettingsRevision:'c'.repeat(64)});assert.equal(api.nativeReady(),false);assert.equal(await api.preflightNative('play'),null)
  const other={...saved,nativeSettingsScope:'d'.repeat(64)}
  api.establish(other);assert.equal(api.validCandidateSelection(other),false)
})
test('candidate and ordinary scope caches never cross; private and unavailable product stays unavailable',()=>{
  const {api}=fixture()
  api.inspect(offered);assert.equal(api.select('performance'),true)
  const candidate={...offered,nativeCandidateTestScope:true,nativeProductProbeScope:'candidate'}
  api.enterCandidate();api.establish(candidate);assert.equal(api.currentCandidateProfiles(candidate).length,0)
  api.inspect(candidate);assert.deepEqual(qualities(api.currentCandidateProfiles(candidate)),['performance','balanced','quality','quality-custom-77'])
  api.leaveCandidate();api.establish(offered);assert.equal(api.currentCandidateProfiles(offered).length,0)
  api.inspect({...offered,nativeProductProbeProfiles:[]});assert.equal(api.select('performance'),false)
  assert.equal(api.nativeReady(),false)
})

test('same saved DLSS quality asks for an explicit, revision-bound verified provider Apply',async()=>{
  const saved={...offered,nativeProductConfiguredQuality:'balanced',nativeProductProvider:{...local,aliasNeedsApply:true},
    observedSettings:{upscaler:'dlss-sr',resolution:'1440p',renderScale:59}}
  const {api,confirms}=fixture()
  api.inspect(saved);assert.equal(api.select('balanced'),true)
  assert.ok(api.current().candidateGraphicsRevision)
  const req=await api.preflightNative('play')
  assert.equal(req.options.applySettings,true)
  assert.equal(req.options.expectedSettingsRevision,revision)
  assert.ok(confirms.some(x=>x[0]==='Apply verified Native provider'))
  const declined=fixture(false)
  declined.api.inspect(saved);assert.equal(declined.api.select('balanced'),true)
  assert.equal(await declined.api.preflightNative('play'),null)
  assert.ok(declined.confirms.some(x=>x[0]==='Apply verified Native provider'))
  const normal=fixture()
  normal.api.inspect({...saved,nativeProductProvider:{...local,aliasNeedsApply:false}})
  assert.equal(normal.api.select('balanced'),true)
  assert.equal((await normal.api.preflightNative('play')).options.applySettings,false)
  assert.equal(normal.confirms.length,0)
})
test('verified unrelated Native controls remain editable even with a provider transition blocker',()=>{
  const {api}=fixture()
  const saved={...offered,canPlay:false,blockers:['review provider'],nativeProductConfiguredQuality:'balanced',
    observedSettings:{upscaler:'dlss-sr',resolution:'1440p',renderScale:59,launcherRepresentable:false},
    nativeConfigFields:['texture-detail','present-mode','fps-cap','display-mode']}
  api.inspect(saved);assert.equal(api.select('balanced'),true)
  for(const field of saved.nativeConfigFields)assert.equal(api.canEditNativeField(field),true,field)
  assert.equal(api.nativeReady(),false)
})

test('dynamic ordinary family policy preserves scoped Extended and exact output choices',async()=>{
  const {api}=fixture()
  const policy='family-title-current-probe'
  const aa={...pf('dlaa',100,1920,1080),resolution:'1080p',outputWidth:1920,outputHeight:1080,evidencePolicy:policy}
  const p4={...P,resolution:'2160p',renderWidth:1920,renderHeight:1080,outputWidth:3840,outputHeight:2160,evidencePolicy:policy}
  const dynamic={...offered,nativeProductProbeProfiles:[aa,p4]}
  api.inspect(dynamic);assert.deepEqual(qualities(api.currentCandidateProfiles(dynamic)),['dlaa','performance'])
  assert.equal(api.select('dlaa','1080p'),true);assert.equal(api.nativeReady(),true)
  const req=await api.preflightNative('play');assert.equal(req.options.productGraphics.quality,'dlaa');assert.equal(req.options.productGraphics.resolution,'1080p');assert.equal(req.options.candidateTest,undefined)
  api.inspect({...dynamic,nativeProductProbeScope:'candidate'});assert.equal(api.currentCandidateProfiles(dynamic).length,0)
  api.inspect({...dynamic,nativeProductProbeProfiles:[{...aa,renderWidth:1921}]});assert.equal(api.currentCandidateProfiles(dynamic).length,0)
  const noExtended={...dynamic,nativeProductExtendedProvider:{...local,srFilesVerified:false}};api.inspect(noExtended);assert.deepEqual(qualities(api.currentCandidateProfiles(noExtended)),['performance'])
  const noFg={...dynamic,nativeProductExtendedProvider:{...local,fgFilesVerified:false}};api.inspect(noFg);assert.deepEqual(Array.from(api.currentCandidateProfiles(noFg)[0].frameGenerationModes),['off'])
})
test('saved DLSS prewarm preserves the exact profile and gives per-operation low-memory consent',async()=>{
  const saved={...offered,canPrepare:false,canPrewarm:true,systemRamBytes:16*1024**3,nativeProductConfiguredQuality:'balanced',observedSettings:{upscaler:'dlss-sr',resolution:'1440p',renderScale:59}}
  const {api,confirms,storage}=fixture()
  api.inspect(saved);assert.equal(api.select('balanced'),true)
  assert.equal(api.current().dirtySettings,false)
  api.frameGeneration('fsr3-sdk-default-2x')
  const req=await api.preflightNative('prewarm');assert.ok(req)
  assert.equal(req.options.productGraphics,undefined);assert.equal(req.options.applySettings,false)
  assert.equal(req.options.expectedSettingsRevision,revision);assert.equal(req.options.allowLowMemorySmoke,true)
  assert.equal(req.options.nativeProviderTransition,undefined);assert.equal(api.nativeLaunchMatches(req,'prewarm'),true)
  assert.ok(confirms[0][1].includes('Allow monitored low-memory preview'))
  api.remember();assert.equal(JSON.parse(storage.get('reborn-enginehook-preview-v1')).allowLowMemorySmoke,false)
  api.establish({...saved,canPrewarm:false});assert.equal(await api.preflightNative('prewarm'),null)
  const denied=fixture(false);denied.api.inspect(saved);assert.equal(denied.api.select('balanced'),true);assert.equal(await denied.api.preflightNative('prewarm'),null)
  const stale=fixture();stale.api.inspect({...saved,nativeProductProvider:{...local,aliasNeedsApply:true}});assert.equal(stale.api.select('balanced'),true);assert.equal(await stale.api.preflightNative('prewarm'),null)
  const dirty=fixture();dirty.api.inspect(saved);assert.equal(dirty.api.select('quality'),true);assert.equal(await dirty.api.preflightNative('prewarm'),null)
})
