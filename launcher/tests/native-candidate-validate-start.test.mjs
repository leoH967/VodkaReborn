import assert from 'node:assert/strict'
import test from 'node:test'
import { runInNewContext } from 'node:vm'
import ts from 'typescript'
import { launcherScript, modules } from './launcher-source.mjs'

// Exercise real module logic with explicitly synthetic status/host responses.
// This does not generate an approval pin or imply GPU/gameplay validation.
test('Native candidate consent, exact typed profiles and Validate & Start are isolated and revision-bound', async () => {
  const file=modules.find(m=>m.fileName==='pages/enginehook.ts')
  const actionbar=modules.find(m=>m.fileName==='actionbar.ts')
  assert.ok(file&&actionbar)
  const stored=new Map([['reborn-enginehook-preview-v1',JSON.stringify({selected:true,root:'D:/Native'})]])
  const confirms=[]
  const context={localStorage:{getItem:k=>stored.get(k),setItem:(k,v)=>stored.set(k,v)},config:{paths:{gameDir:'D:/Game'}},settingsLoaded:true,
    t:s=>s,esc:s=>s,confirmAction:async(...p)=>{confirms.push(p);return true},setNotice(){},updateChrome(){},renderPane(){},document:{getElementById:()=>null}}
  const body=file.statements.filter(n=>!ts.isImportDeclaration(n)).map(n=>n.getText().replace(/^export /,'')).join('\n')
  const api=runInNewContext(launcherScript(body+`;({nativeReady,nativeCheckLabel,nativeRequestOptions,nativeHotkeyOptions,preflightNative,nativeLaunchMatches,nativeSettingsApplied,remember,exactCandidateProfiles,currentCandidateProfiles,validCandidateSelection,nativeSummary,configuredNativeProduct,updateReadyStatus,
    establish(next,dirty=false){status=next;dirtySettings=dirty;statusKey=inputKey()},
    enter(){candidateBase={...options};candidateTest=true;statusKey=inputKey()},leave(){endCandidateTest()},archive(p){candidateArchive=p;statusKey=inputKey()},
    inspected(profiles,extended){candidateProfilesView={...candidateProfileIdentity(status),profiles:exactCandidateProfiles(profiles,extended)}},
    select(q,fg){candidateSelection={upscaler:'dlss-sr',quality:q,resolution:'1440p',frameGeneration:fg};candidateGraphicsRevision=configuredNativeProduct(status)?.quality===q?null:nativeSettingsIdentity(status,options.root);dirtySettings=!!candidateGraphicsRevision;statusKey=inputKey()},
    setOpt(k,v){options[k]=v;statusKey=inputKey()}, opts(){return options}, current(){return {candidateTest,candidateArchive,candidateSelection,candidateGraphicsRevision}},
    setRevision(next){status=next;statusKey=inputKey()}})`),context)
  const rev='a'.repeat(64),scope='b'.repeat(64)
  const profile=(quality,renderScalePercent,renderWidth,renderHeight)=>({upscaler:'dlss-sr',quality,renderScalePercent,renderWidth,renderHeight,outputWidth:2560,outputHeight:1440,frameGenerationModes:['off','fsr3-sdk-default-2x']})
  const P=profile('performance',50,1280,720),B=profile('balanced',59,1505,847),Q=profile('quality',67,1706,960),profiles=[P,B,Q]
  const U=profile('quality-custom-77',77,1969,1107),AA=profile('dlaa',100,2560,1440),extendedProfiles=[...profiles,U,AA]
  const extendedProvider={state:'verifiedLocalFiles',srFilesVerified:true,fgFilesVerified:true,gpuCapabilityVerified:false,productApproved:false,detail:'synthetic independent verified stage'}
  const st={root:'D:/Native',packageVerified:true,packageCommit:'synthetic-candidate',prepared:true,canPlay:true,canPrepare:true,blockers:[],nativeUpdateAvailable:true,nativeCandidateTestAvailable:true,nativeCandidateTestScope:true,nativeSettingsScope:scope,nativeSettingsRevision:rev}
  api.establish({...st,nativeCandidateTestScope:false});assert.equal(api.nativeReady(),true);assert.equal(api.nativeCheckLabel(),'Ready to play');assert.equal(api.nativeRequestOptions(st,false).candidateTest,undefined)
  const customReadback={...st,nativeProductConfiguredQuality:'quality-custom-77',observedSettings:{upscaler:'dlss-sr',resolution:'1440p',renderScale:77}}
  assert.equal(api.configuredNativeProduct(customReadback),null,'extended saved alias is candidate-only')
  api.enter();api.establish({...st,nativeCandidateTestScope:false});assert.equal(api.nativeReady(),false);assert.notEqual(api.nativeCheckLabel(),'Ready to play')
  api.establish(st);assert.equal(api.nativeReady(),true);assert.equal(api.nativeCheckLabel(),'Validate & Start Test')
  assert.equal(api.configuredNativeProduct(customReadback).renderScale,77)
  assert.equal(api.configuredNativeProduct({...customReadback,nativeCandidateTestScope:false}),null)
  assert.equal(api.configuredNativeProduct({...customReadback,observedSettings:{...customReadback.observedSettings,renderScale:67}}),null)
  assert.equal(api.configuredNativeProduct({...customReadback,nativeProductConfiguredQuality:'dlaa',observedSettings:{...customReadback.observedSettings,renderScale:100}}).renderScale,100)
  assert.equal(api.exactCandidateProfiles(profiles).length,3);assert.equal(api.exactCandidateProfiles([{...B,renderHeight:848}]).length,0);assert.equal(api.exactCandidateProfiles([{...P,frameGenerationModes:['dlss-2x']}]).length,0);assert.equal(api.exactCandidateProfiles([P,P]).length,0)
  assert.equal(api.exactCandidateProfiles(extendedProfiles).length,3,'no extended provider proof preserves original P/B/Q only');assert.equal(api.exactCandidateProfiles(extendedProfiles,extendedProvider).length,5);assert.equal(api.exactCandidateProfiles(extendedProfiles,{...extendedProvider,state:'refused'}).length,3);assert.equal(api.exactCandidateProfiles(extendedProfiles,{...extendedProvider,srFilesVerified:false}).length,3);assert.equal(api.exactCandidateProfiles([U],{...extendedProvider,fgFilesVerified:false})[0].frameGenerationModes.join(','),'off');assert.equal(api.exactCandidateProfiles([{...U,quality:'ultra-quality'}],extendedProvider).length,0);assert.equal(api.exactCandidateProfiles([{...U,renderWidth:1971}],extendedProvider).length,0);assert.equal(api.exactCandidateProfiles([{...AA,renderWidth:2559}],extendedProvider).length,0)
  const p1080={...P,resolution:'1080p',renderWidth:960,renderHeight:540,outputWidth:1920,outputHeight:1080}
  const p2160={...P,resolution:'2160p',renderWidth:1920,renderHeight:1080,outputWidth:3840,outputHeight:2160}
  assert.equal(api.exactCandidateProfiles([P,p1080,p2160]).length,3)
  assert.equal(api.exactCandidateProfiles([{...p1080,outputWidth:2560}]).length,0)
  assert.equal(api.exactCandidateProfiles([{...p2160,renderWidth:1280}]).length,0)
  assert.equal(api.exactCandidateProfiles([{...p1080,resolution:'1440p'}]).length,0)
  api.select('quality','off');assert.equal(api.validCandidateSelection(st),false);assert.equal(api.nativeReady(),false);assert.equal(await api.preflightNative('play'),null)
  api.inspected(profiles);api.select('quality','fsr3-sdk-default-2x');assert.equal(api.validCandidateSelection(st),true);assert.equal(api.nativeReady(),true)
  const launch=await api.preflightNative('play')
  assert.equal(launch.options.candidateTest,true);assert.equal(launch.options.productGraphics.upscaler,'dlss-sr');assert.equal(launch.options.productGraphics.quality,'quality');assert.equal(launch.options.productGraphics.frameGeneration,'fsr3-sdk-default-2x');assert.equal(launch.options.applySettings,true);assert.equal(launch.options.expectedSettingsRevision,rev);assert.equal(launch.options.nativeProviderTransition,undefined);assert.equal(launch.options.localNativeCandidateArchive,undefined);assert.equal(confirms.at(-1)[0],'Validate & Start Test');assert.equal(api.nativeLaunchMatches(launch,'play'),true)
  // Extended is a separate actual backend-offered provider tier, not an
  // alternate spelling of UltraQuality enum4 or a P/B/Q fallback.
  api.select('quality-custom-77','off');assert.equal(api.nativeReady(),false);assert.equal(await api.preflightNative('play'),null)
  api.inspected(extendedProfiles,extendedProvider);api.select('quality-custom-77','off');assert.equal(api.nativeReady(),true);assert.match(api.nativeSummary(),/Ultra Quality/)
  let extended=await api.preflightNative('play');assert.equal(extended.options.productGraphics.quality,'quality-custom-77');assert.equal(extended.options.expectedSettingsRevision,rev);assert.equal(extended.options.applySettings,true)
  api.select('dlaa','fsr3-sdk-default-2x');assert.match(api.nativeSummary(),/DLAA \(100%\)/);extended=await api.preflightNative('play');assert.equal(extended.options.productGraphics.quality,'dlaa');assert.equal(extended.options.productGraphics.frameGeneration,'fsr3-sdk-default-2x')
  api.setRevision({...st,nativeSettingsRevision:'c'.repeat(64)});assert.equal(api.nativeReady(),false);assert.equal(await api.preflightNative('play'),null);assert.equal(api.nativeRequestOptions(st,false,'status').localNativeCandidateArchive,undefined)
  api.leave();api.establish(st);assert.equal(api.current().candidateTest,false);assert.equal(api.nativeHotkeyOptions().candidateTest,undefined)
  api.enter();api.establish(st);api.archive('D:/Candidate.zip');
  // Same verified-only candidate can be imported on an ordinary 16GB PC
  // without enabling the heavier preparation/benchmark resource opt-in.
  const verification={...st,canPrepare:false,canUpdate:true};
  api.establish(verification);assert.equal(api.updateReadyStatus(verification),true);
  assert.equal(await api.preflightNative('prewarm'),null);
  const update=await api.preflightNative('update');assert.equal(update.options.localNativeCandidateArchive,'D:/Candidate.zip');assert.equal(update.options.candidateTest,true);assert.equal(update.options.applySettings,false);assert.equal(api.nativeRequestOptions(st,false,'status').localNativeCandidateArchive,undefined)
  // A real disk/emergency/ownership refusal from the backend wins even
  // if a heavier canPrepare field happens to be true. Old status keeps
  // the original guarded behavior; no missing capability inference.
  api.establish({...st,canUpdate:false});assert.equal(await api.preflightNative('update'),null);
  api.establish({...st,canPrepare:false});assert.equal(await api.preflightNative('update'),null);
  api.establish(st);assert.ok(await api.preflightNative('update'));
  api.inspected(profiles);api.select('performance','off');assert.equal(api.nativeHotkeyOptions().candidateTest,true);assert.equal(api.nativeHotkeyOptions().applySettings,false)
  api.setOpt('renderScale',100);api.remember();const saved=JSON.parse(stored.get('reborn-enginehook-preview-v1'));assert.equal(saved.candidateTest,undefined);assert.equal(saved.productGraphics,undefined);assert.equal(saved.localNativeCandidateArchive,undefined);assert.notEqual(saved.renderScale,100)
  api.leave();assert.equal(api.opts().renderScale,50)
  const caption=actionbar.getFullText().match(/const nativeLabel = ([^\n]+)/)[1];const t=s=>s
  assert.equal(runInNewContext(caption,{native:true,nativeCheckLabel:()=> 'Validate & Start Test',t}),'Validate & Start Test')
  assert.equal(runInNewContext(caption,{native:true,nativeCheckLabel:()=> 'Ready to play',t}),'Play Native')
})
