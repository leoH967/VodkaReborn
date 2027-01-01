// Independent optional Native backend. Classic is always the initial/default choice.
import { invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'
import { state } from '../state'
import { views } from '../views'
import { t } from '../i18n'
import { esc } from '../ui'
import { confirmAction } from '../confirm'
import { setNotice } from '../feedback'
import './enginehook.css'
import { mountRendererNavigation, rememberRendererSwitch } from '../renderer-choice-motion'

export type EngineHookAction='prepare'|'prewarm'|'full-known'|'update'|'play'|'benchmark'
export type PrivateFgQuality='performance'|'balanced'|'quality'
type NativeProductQuality='performance'|'balanced'|'quality'|'quality-custom-77'|'dlaa'
type NativeProductScale=50|59|67|77|100
type NativeResolution='1080p'|'1440p'|'2160p'
function nativeResolution(v:unknown):v is NativeResolution{return v==='1080p'||v==='1440p'||v==='2160p'}
function outputTuple(r:NativeResolution):[number,number]{return r==='1080p'?[1920,1080]:r==='2160p'?[3840,2160]:[2560,1440]}
type NativeProductFg='off'|'fsr3-sdk-default-2x'|'fsr3-sdk-default-2x-ready-off'
type NativeProductScope='production'|'candidate'
interface ProductProfileIdentity {root:string;scope:string;commit:string;mode:NativeProductScope}
interface NativeProductGraphics {upscaler:'dlss-sr';quality:NativeProductQuality;resolution:NativeResolution;frameGeneration:NativeProductFg}
interface NativeProductProfile {upscaler:'dlss-sr';quality:NativeProductQuality;resolution:NativeResolution;outputWidth:number;outputHeight:number;renderWidth:number;renderHeight:number;renderScalePercent:NativeProductScale;frameGenerationModes:NativeProductFg[];evidencePolicy?:'family-title-current-probe'|'experimental-matched-title-current-probe'|'experimental-mixed-title-current-probe'}
interface NativeProductLocalStatus {state:string;detail:string;srFilesVerified:boolean;fgFilesVerified:boolean;gpuCapabilityVerified:boolean;productApproved:boolean;aliasNeedsApply?:boolean}
type NativeConsoleProfile='series-s'|'series-x'|'ps5'|'ps5-pro'
type NativeGraphicsPreset='title'|'low'|'medium'|'high'|'ultra'
interface NativeTitleKnobEdit{key:string;choice:string}
type NativeTitleAggregateEdit={kind:'console-profile';value:NativeConsoleProfile}|{kind:'graphics-preset';value:NativeGraphicsPreset}|{kind:'title-knob';value:NativeTitleKnobEdit}
interface NativeKnobChoice{key:string;label:string;writable:boolean}
interface NativeKnobRow{key:string;label:string;group:string;section:'graphics'|'advanced';appliesInGame:'Now'|'TitleReset'|'NextLaunch';about:string;risk:string|null;hardwareDependent:boolean;choices:NativeKnobChoice[]}
interface NativeAggregateReadback {consoleProfile:NativeConsoleProfile|null;graphicsPreset:NativeGraphicsPreset|null;titleValues?:Record<string,string>}
interface NativeAggregateView {saved:NativeAggregateReadback;preview:NativeAggregateReadback|null;consoleProfiles:NativeConsoleProfile[];titleKnobs?:NativeKnobRow[]}
type NativeConfigField='texture-detail'|'present-mode'|'fps-cap'|'display-mode'|'console-profile'|'graphics-preset'|'title-knob'
type NativeTextureDetail=50|60|70|80|90|100
type NativePresentMode='tearing'|'vsync'
type NativeDisplayMode='borderless'|'windowed'
const TEXTURE_LEVELS:NativeTextureDetail[]=[50,60,70,80,90,100]
const NATIVE_FPS_PRESETS=['30','60','75','90','100','120','144','165','180','240']
const NATIVE_CONFIG_FIELDS:NativeConfigField[]=['texture-detail','present-mode','fps-cap','display-mode','console-profile','graphics-preset','title-knob']
export interface PrivateFgGraphics {upscaler:'dlss-sr';quality:PrivateFgQuality;outputWidth:number;outputHeight:number;renderWidth:number;renderHeight:number;renderScalePercent:50|59|67}
export interface EngineHookOptions {
  root:string; resolution:NativeResolution; upscaler:'fsr4'|'rockstar'|'native';
  renderScale:50|59|67|77|100; conversionThreads:1; allowLowMemorySmoke:boolean; applySettings?:boolean
  privateFsrFg?:'off'|'sdk-default-diagnostic-2x'; privateFgDisplay?:'preserve'|'windowed'|'borderless'; privateFgQuality?:PrivateFgQuality
  nativeTextureDetail?:NativeTextureDetail; nativePresentMode?:NativePresentMode; nativeFpsCap?:string; nativeDisplayMode?:NativeDisplayMode
  nativeTitleAggregateEdits?:NativeTitleAggregateEdit[]
  expectedSettingsRevision?:string
  // One-shot explicit transition, never inferred from shared INI edits.
  nativeProviderTransition?:'stock'
  // One exact Play confirmation, never persisted.
  nativeRestartQualityChoice?:{decision:'apply'|'revalidate'|'discard';requestSha256:string;frameGeneration?:NativeProductFg}
  // One Play attempt only; never held in the saved draft/preferences.
  nativeSharedSaveResolution?:'keep-classic'|'use-native'
  nativeSharedSaveResolutionRevision?:string
  inspectSharedSaveConflict?:boolean
  candidateTest?:boolean;localNativeCandidateArchive?:string;inspectProductProvider?:boolean;productGraphics?:NativeProductGraphics
}
export interface EngineHookObserved {
  resolution:string;upscaler:string;renderScale:number|null;rawRenderScale:string;fsr4Model:string;
  fpsCap:string;textureDetail:string;presentMode?:string;conversionThreads:string;hdr:string;launcherRepresentable:boolean
}
export interface EngineHookStatus {
  root:string;packageVersion:string|null;packageCommit:string|null;packageVerified:boolean;prepared:boolean;
  canPrepare:boolean;canPrewarm?:boolean;canPlay:boolean;canUpdate?:boolean;privateMenuReview?:boolean;privateFsrFgReviewAvailable?:boolean;privateFsrFgQualityProfiles?:PrivateFgGraphics[];blockers:string[];warnings:string[];nativeFullKnownAvailable?:boolean;nativeUpdateAvailable?:boolean;nativeRollbackAvailable?:boolean;
  requiredConversionBytes:number;freeDiskBytes:number;systemRamBytes:number;freeRamBytes:number;freeCommitBytes:number;
  gpuName:string|null;vramBytes:number;capabilities:{feature:string;status:string;detail:string}[];observedSettings?:EngineHookObserved|null
  nativeConfigFields?:NativeConfigField[]; nativeTitleAggregate?:NativeAggregateView
  nativeSettingsScope?:string; nativeSettingsRevision?:string
  nativeProductConfiguredQuality?:NativeProductQuality
  nativeRestartQuality?:{quality:NativeProductQuality;requestSha256:string;valid:boolean;canRevalidate:boolean}
  nativeRestartQualityError?:string
  nativeCandidateTestAvailable?:boolean;nativeCandidateTestScope?:boolean
  nativeSharedSaveAvailable?:boolean
  nativeSharedSaveConflict?:{state:'none'|'conflict'|'bound';revision?:string|null}
  nativeSharedSaveConflictError?:string
  nativeProductProbeProfiles?:NativeProductProfile[];nativeProductGraphicsProfiles?:NativeProductProfile[]
  nativeProductProbeScope?:NativeProductScope
  nativeProductProvider?:NativeProductLocalStatus;nativeProductExtendedProvider?:NativeProductLocalStatus
}
const DEFAULT:EngineHookOptions={root:'',resolution:'1440p',upscaler:'fsr4',renderScale:50,conversionThreads:1,allowLowMemorySmoke:false}
const STORAGE='reborn-enginehook-preview-v1'
let chosen=false, options:EngineHookOptions={...DEFAULT}, status:EngineHookStatus|null=null, request=0, pending=false, failed=false
let dirtySettings=false, statusKey=''
let customFpsEditing=false
// Only explicitly edited INI fields may be applied; observed values are display-only.
const nativeFieldEdits=new Set<NativeConfigField>()
type NativeDraftChanges=Partial<Pick<EngineHookOptions,'resolution'|'upscaler'|'renderScale'|'nativeTextureDetail'|'nativePresentMode'|'nativeFpsCap'|'nativeTitleAggregateEdits'>>
interface NativePendingDraft {schema:1;root:string;scope:string;revision:string;changes:NativeDraftChanges}
type NativeDraftState='none'|'unverified'|'active'|'conflict'
let nativePendingDraft:NativePendingDraft|null=null
let nativeDraftState:NativeDraftState='none'
let nativeDraftPersisted=false
let sharedFieldView:{root:string;fields:NativeConfigField[];privateReview:boolean;observed:EngineHookObserved|null;aggregate:NativeAggregateView|null}|null=null
let nativeStart:((action:EngineHookAction)=>Promise<void>)|null=null, wasActive=false
// Candidate review is explicit and session-only. Its preferences/drafts never
// overwrite the ordinary Native localStorage profile or a private review route.
let candidateTest=false,candidateArchive:string|null=null,candidateBase:EngineHookOptions|null=null
let candidateSelection:NativeProductGraphics|null=null
let candidateGraphicsRevision:{root:string;scope:string;revision:string}|null=null
// Volatile observation only: adopt the actual requested session FG after the
// backend consumes the exact queued request AND saved quality reflects it.
let queuedRestartSelection:{requestSha256:string;scope:string;mode:NativeProductScope;quality:NativeProductQuality;resolution:NativeResolution;frameGeneration:NativeProductFg}|null=null
let candidateProfilesView:(ProductProfileIdentity&{profiles:NativeProductProfile[];aliasNeedsApply?:{base:boolean;extended:boolean}})|null=null
let candidateInspectionText=''
// The dropdown's unverified intent is session-only, never a stock upscaler
// enum, provider capability, or permission to enter the isolated candidate.
let dlssRequested=false

// Persist the display preference independently of experimental FG consent.
// A new private FG selection defaults to borderless only if no explicit
// Default or Windowed preference was previously saved.
let privateFgDisplayPreference:NonNullable<EngineHookOptions['privateFgDisplay']>='borderless'
// Keep the private DLSS startup preference independent of ordinary Native FSR
// and never persist consent to experimental frame generation.
let privateFgQualityPreference:PrivateFgQuality='performance'
export function bindNativeStart(callback:(action:EngineHookAction)=>Promise<void>):void{nativeStart=callback}
try{
  const p=JSON.parse(localStorage.getItem(STORAGE)??'null')
  if(p&&typeof p==='object'){
    chosen=p.selected===true
    if(typeof p.root==='string'&&p.root.trim())options.root=p.root
    if(['preserve','windowed','borderless'].includes(p.privateFgDisplayPreference))
      privateFgDisplayPreference=p.privateFgDisplayPreference
    if(['performance','balanced','quality'].includes(p.privateFgQualityPreference))
      privateFgQualityPreference=p.privateFgQualityPreference
    if(nativeResolution(p.resolution))options.resolution=p.resolution
    if(['fsr4','rockstar','native'].includes(p.upscaler))options.upscaler=p.upscaler
    if(TEXTURE_LEVELS.includes(p.nativeTextureDetail))options.nativeTextureDetail=p.nativeTextureDetail
    if(p.nativePresentMode==='tearing'||p.nativePresentMode==='vsync')options.nativePresentMode=p.nativePresentMode
    const cap=canonicalNativeFpsCap(p.nativeFpsCap)
    if(cap!==undefined)options.nativeFpsCap=cap
    if(p.nativeDisplayMode==='borderless'||p.nativeDisplayMode==='windowed')options.nativeDisplayMode=p.nativeDisplayMode
    nativePendingDraft=parseNativePendingDraft(p.pendingNativeDraft)
    if(nativePendingDraft){nativeDraftState='unverified';nativeDraftPersisted=true}
    options.renderScale=options.upscaler==='native'?100:options.upscaler==='rockstar'?67:
      [50,59,67,77,100].includes(p.renderScale)?p.renderScale:50
  }
}catch{/* Default is always Classic for invalid/absent local preferences. */}
const tx=(s:string)=>esc(t(s))
function remember(){
  if(candidateTest){nativeDraftPersisted=false;return}
  // Consent for low-memory testing is session-specific; never persist it.
  // Experimental private FG always starts Off on a new launcher session.
  const remembered={...options}
  delete remembered.privateFsrFg;delete remembered.privateFgDisplay;delete remembered.privateFgQuality;delete remembered.nativeProviderTransition
  delete remembered.nativeRestartQualityChoice;delete remembered.nativeSharedSaveResolution;delete remembered.nativeSharedSaveResolutionRevision;delete remembered.inspectSharedSaveConflict
  delete remembered.candidateTest;delete remembered.localNativeCandidateArchive;delete remembered.inspectProductProvider;delete remembered.productGraphics;delete remembered.nativeTitleAggregateEdits
  try{localStorage.setItem(STORAGE,JSON.stringify({selected:chosen,...remembered,privateFgDisplayPreference,privateFgQualityPreference,pendingNativeDraft:nativePendingDraft??undefined,allowLowMemorySmoke:false,applySettings:false}));nativeDraftPersisted=!!nativePendingDraft}catch{nativeDraftPersisted=false/* session only */}
}
function canonicalNativeFpsCap(value:unknown):string|undefined{
  if(value==='auto'||value==='uncapped')return value
  if(typeof value!=='string'||!/^\d{2,4}(?:\.\d{1,3})?$/.test(value))return
  const n=Number(value)
  return Number.isFinite(n)&&n>=20&&n<=1000?String(n):undefined
}
// Only the ordinary backend’s exact readback of an owned provider alias can
// label the configured DLSS profile. A candidate or matching local preference
// does not prove it. Exact known 1440p tuple; no arbitrary provider injection.
function extendedNativeProductQuality(q:unknown):boolean{return q==='quality-custom-77'||q==='dlaa'}
function nativeProductTuple(q:unknown,resolution:NativeResolution='1440p'):[NativeProductScale,number,number]|null{
  const scale=(q==='performance'?50:q==='balanced'?59:q==='quality'?67:q==='quality-custom-77'?77:q==='dlaa'?100:null) as NativeProductScale|null
  if(scale===null)return null
  const ratio=Math.fround(q==='performance'?0.5:q==='balanced'?1/Math.fround(1.7):q==='quality'?1/Math.fround(1.5):q==='quality-custom-77'?1/Math.fround(1.3):1)
  const [ow,oh]=outputTuple(resolution);return [scale,Math.trunc(Math.fround(ow*ratio)),Math.trunc(Math.fround(oh*ratio))]
}
function nativeProductQualityLabel(q:NativeProductQuality):string{
  return q==='performance'?t('Performance (50%)'):q==='balanced'?t('Balanced (59%)'):q==='quality'?t('Quality (67%)'):
    q==='quality-custom-77'?t('Ultra Quality'):'DLAA (100%)'
}
function configuredNativeProduct(s:EngineHookStatus|null):{quality:NativeProductQuality;renderScale:NativeProductScale;resolution:NativeResolution}|null{
  if(!s||s.privateMenuReview||!s.packageVerified)return null
  const quality=s.nativeProductConfiguredQuality,observed=s.observedSettings
  if(!nativeResolution(observed?.resolution))return null
  const resolution=observed.resolution,tuple=nativeProductTuple(quality,resolution)
  if(!quality||!tuple||observed?.upscaler!=='dlss-sr'||observed.renderScale!==tuple[0])return null
  // A saved provider alias is readback, not authority; it triggers exact
  // scoped inspection and a fresh owned probe before any Play. Never read
  // a candidate copy as if it were an ordinary installed profile.
  if(extendedNativeProductQuality(quality)&&candidateTest!==(s.nativeCandidateTestScope===true))return null
  return {quality,renderScale:tuple[0],resolution}
}
function explicitStockTransition(s:EngineHookStatus|null,d:NativePendingDraft|null,active:NativeDraftState):boolean{
  return active==='active'&&!!configuredNativeProduct(s)&&!!d&&d.changes.upscaler!==undefined
}
function showConfiguredNativeProduct(s:EngineHookStatus|null):ReturnType<typeof configuredNativeProduct>{
  return explicitStockTransition(s,nativePendingDraft,nativeDraftState)?null:configuredNativeProduct(s)
}
function normalNativeConfigFields(s:EngineHookStatus|null):NativeConfigField[]{
  if(!s||s.privateMenuReview||!Array.isArray(s.nativeConfigFields))return []
  return NATIVE_CONFIG_FIELDS.filter(f=>s.nativeConfigFields!.includes(f))
}
// An old/unsupported/private backend must never receive a pretend writable
// normal-Native option. A current ordinary capability is still rechecked by
// the actual backend at launch; local preferences alone are never authority.
function nativeBackendOptions(current:EngineHookOptions,s:EngineHookStatus|null,edited:ReadonlySet<NativeConfigField>=nativeFieldEdits):EngineHookOptions{
  const value={...current}
  delete value.expectedSettingsRevision
  delete value.nativeProviderTransition
  delete value.nativeRestartQualityChoice;delete value.nativeSharedSaveResolution;delete value.nativeSharedSaveResolutionRevision;delete value.inspectSharedSaveConflict
  delete value.candidateTest;delete value.localNativeCandidateArchive;delete value.inspectProductProvider;delete value.productGraphics
  const fields:NativeConfigField[]=current.privateFsrFg&&current.privateFsrFg!=='off'?[]:normalNativeConfigFields(s)
  if(!fields.includes('texture-detail')||!edited.has('texture-detail'))delete value.nativeTextureDetail
  if(!fields.includes('present-mode')||!edited.has('present-mode'))delete value.nativePresentMode
  if(!fields.includes('fps-cap')||!edited.has('fps-cap'))delete value.nativeFpsCap
  if(!fields.includes('display-mode'))delete value.nativeDisplayMode
  if(!value.nativeTitleAggregateEdits?.every(op=>fields.includes(op.kind)&&edited.has(op.kind)))delete value.nativeTitleAggregateEdits
  return value
}
function adoptNativeSharedObserved(current:EngineHookOptions,s:EngineHookStatus,edited:ReadonlySet<NativeConfigField>):EngineHookOptions{
  if(s.privateMenuReview)return current
  const observed=s.observedSettings
  const fields=normalNativeConfigFields(s),next={...current}
  if(observed&&fields.includes('texture-detail')&&!edited.has('texture-detail')){
    const value=Number(observed.textureDetail)
    if(TEXTURE_LEVELS.includes(value as NativeTextureDetail)&&String(value)===observed.textureDetail)
      next.nativeTextureDetail=value as NativeTextureDetail
    else delete next.nativeTextureDetail
  }
  if(observed&&fields.includes('present-mode')&&!edited.has('present-mode')){
    const mode=observed.presentMode
    if(mode==='tearing'||mode==='vsync')next.nativePresentMode=mode
    else delete next.nativePresentMode
  }
  if(observed&&fields.includes('fps-cap')&&!edited.has('fps-cap')){
    const cap=canonicalNativeFpsCap(observed.fpsCap)
    if(cap!==undefined)next.nativeFpsCap=cap
    else delete next.nativeFpsCap
  }
  if(!edited.has('console-profile')&&!edited.has('graphics-preset')&&!edited.has('title-knob'))delete next.nativeTitleAggregateEdits
  // Normal display mode is an actual startup preference, not the INI's
  // current render resolution/presentation mode. Do not replace a saved
  // explicit Windowed choice with a default Borderless selection.
  return next
}

const NATIVE_CONSOLE_KEYS:NativeConsoleProfile[]=['series-s','series-x','ps5','ps5-pro']
const NATIVE_PRESET_KEYS:NativeGraphicsPreset[]=['title','low','medium','high','ultra']
function nativeKnobToken(value:unknown):value is string{return typeof value==='string'&&/^[a-z0-9+./_-]{1,64}$/.test(value)}
function parseNativeAggregateEdits(value:unknown):NativeTitleAggregateEdit[]|null{
  if(!Array.isArray(value)||value.length<1||value.length>97)return null
  const out:NativeTitleAggregateEdit[]=[],seen=new Set<string>()
  let aggregateCount=0
  for(const op of value){
    if(!op||typeof op!=='object'||Array.isArray(op)||Object.keys(op).sort().join(',')!=='kind,value')return null
    if(op.kind==='console-profile'&&NATIVE_CONSOLE_KEYS.includes(op.value)){if(++aggregateCount>16)return null;out.push({kind:'console-profile',value:op.value})}
    else if(op.kind==='graphics-preset'&&NATIVE_PRESET_KEYS.includes(op.value)){if(++aggregateCount>16)return null;out.push({kind:'graphics-preset',value:op.value})}
    else if(op.kind==='title-knob'&&op.value&&typeof op.value==='object'&&!Array.isArray(op.value)&&Object.keys(op.value).sort().join(',')==='choice,key'&&nativeKnobToken(op.value.key)&&nativeKnobToken(op.value.choice)&&!seen.has(op.value.key)){
      seen.add(op.value.key);if(seen.size>81)return null;out.push({kind:'title-knob',value:{key:op.value.key,choice:op.value.choice}})
    }else return null
  }
  return out
}
function aggregateEditsOffered(s:EngineHookStatus,edits:NativeTitleAggregateEdit[]):boolean{
  const fields=normalNativeConfigFields(s),view=s.nativeTitleAggregate
  return !!view&&edits.every(op=>fields.includes(op.kind)&&(op.kind==='console-profile'?view.consoleProfiles.includes(op.value):op.kind==='title-knob'?!!view.titleKnobs?.find(r=>r.key===op.value.key)?.choices.some(c=>c.key===op.value.choice&&c.writable):true))
}
function pendingNativeAggregate():boolean{return nativeDraftState==='active'&&!!nativePendingDraft?.changes.nativeTitleAggregateEdits?.length}
function validNativeRevision(value:unknown):value is string{
  return typeof value==='string'&&/^[a-fA-F0-9]{64}$/.test(value)
}
function parseNativePendingDraft(raw:unknown):NativePendingDraft|null{
  if(!raw||typeof raw!=='object'||Array.isArray(raw))return null
  const d=raw as Record<string,unknown>
  if(Object.keys(d).sort().join(',')!=='changes,revision,root,schema,scope'||d.schema!==1||
    typeof d.root!=='string'||!d.root.trim()||d.root.length>1024||d.root.includes('\0')||
    !validNativeRevision(d.scope)||!validNativeRevision(d.revision)||!d.changes||typeof d.changes!=='object'||Array.isArray(d.changes))return null
  const changes:NativeDraftChanges={}
  for(const [key,value] of Object.entries(d.changes as Record<string,unknown>)){
    if(key==='resolution'&&nativeResolution(value))changes.resolution=value
    else if(key==='upscaler'&&(value==='fsr4'||value==='rockstar'||value==='native'))changes.upscaler=value
    else if(key==='renderScale'&&typeof value==='number'&&[50,59,67,77,100].includes(value))changes.renderScale=value as EngineHookOptions['renderScale']
    else if(key==='nativeTextureDetail'&&typeof value==='number'&&TEXTURE_LEVELS.includes(value as NativeTextureDetail))changes.nativeTextureDetail=value as NativeTextureDetail
    else if(key==='nativePresentMode'&&(value==='tearing'||value==='vsync'))changes.nativePresentMode=value
    else if(key==='nativeTitleAggregateEdits'){const ops=parseNativeAggregateEdits(value);if(!ops)return null;changes.nativeTitleAggregateEdits=ops}
    else if(key==='nativeFpsCap'){
      const cap=canonicalNativeFpsCap(value)
      if(cap===undefined)return null
      changes.nativeFpsCap=cap
    }else return null
  }
  if(!Object.keys(changes).length)return null
  return {schema:1,root:d.root,scope:d.scope.toLowerCase(),revision:d.revision.toLowerCase(),changes}
}
function nativeSettingsIdentity(s:EngineHookStatus|null,root:string):{root:string;scope:string;revision:string}|null{
  if(!s||s.privateMenuReview||!validNativeRevision(s.nativeSettingsScope)||!validNativeRevision(s.nativeSettingsRevision))return null
  return {root,scope:s.nativeSettingsScope.toLowerCase(),revision:s.nativeSettingsRevision.toLowerCase()}
}
function nativeDraftMatches(d:NativePendingDraft,s:EngineHookStatus|null,root:string,revision=true):boolean{
  const id=nativeSettingsIdentity(s,root)
  return !!id&&d.root===id.root&&d.scope===id.scope&&(!revision||d.revision===id.revision)
}
function nativeDraftCandidate(d:NativePendingDraft,s:EngineHookStatus,current:EngineHookOptions,requireRepresentable=true):EngineHookOptions|null{
  if(!nativeDraftMatches(d,s,current.root,false))return null
  const fields=normalNativeConfigFields(s),changes=d.changes
  if(changes.nativeTextureDetail!==undefined&&!fields.includes('texture-detail')||
    changes.nativePresentMode!==undefined&&!fields.includes('present-mode')||
    changes.nativeFpsCap!==undefined&&!fields.includes('fps-cap')||
    changes.nativeTitleAggregateEdits!==undefined&&!aggregateEditsOffered(s,changes.nativeTitleAggregateEdits))return null
  // A verified configured product is not one of the stock picker values.
  // Shared INI edits preserve it. Any graphics change away from that exact
  // provider must include an actual explicit upscaler selection in this draft.
  // Unrecognized non-product settings remain conservative as before.
  const product=configuredNativeProduct(s)
  if(product&&changes.upscaler===undefined){
    if(changes.resolution!==undefined||changes.renderScale!==undefined)return null
    return {...current,...changes}
  }
  if(requireRepresentable&&s.observedSettings&&!s.observedSettings.launcherRepresentable&&!product)return null
  const next={...current,...changes}
  if(next.upscaler==='native'&&next.renderScale!==100||next.upscaler==='rockstar'&&next.renderScale!==67)return null
  return next
}
function applyNativeDraftCandidate(d:NativePendingDraft,next:EngineHookOptions):void{
  options=next;dirtySettings=true;nativeFieldEdits.clear()
  if(d.changes.nativeTextureDetail!==undefined)nativeFieldEdits.add('texture-detail')
  if(d.changes.nativePresentMode!==undefined)nativeFieldEdits.add('present-mode')
  if(d.changes.nativeFpsCap!==undefined)nativeFieldEdits.add('fps-cap')
  for(const op of d.changes.nativeTitleAggregateEdits??[])nativeFieldEdits.add(op.kind)
  nativeDraftState='active'
}
// Record only actual explicit INI selections against the checked scope/bytes.
// The startup display preference is separately persisted and never an INI draft.
function recordNativeDraft(changes:NativeDraftChanges):boolean{
  if(!Object.keys(changes).length)return true
  if(nativeDraftState==='conflict'||nativeDraftState==='unverified')return false
  const id=nativeSettingsIdentity(status,options.root)
  if(!id)return nativePendingDraft===null&&!normalNativeConfigFields(status).length // Older backend retains session-only consent.
  if(statusKey!==inputKey()||pending)return false
  if(nativePendingDraft&&!nativeDraftMatches(nativePendingDraft,status,options.root)){
    nativeDraftState='conflict';dirtySettings=false;nativeFieldEdits.clear();remember();return false
  }
  const d=parseNativePendingDraft({schema:1,...id,changes:{...nativePendingDraft?.changes,...changes}})
  if(!d)return false
  nativePendingDraft=d;nativeDraftState='active'
  return true
}
// Never restore apply consent from a localStorage flag. A durable draft must
// match independently re-read backend scope and exact current INI revision.
// Volatile selection is bound to one explicit ordinary/candidate scope.
function candidateProfileIdentity(s:EngineHookStatus|null):ProductProfileIdentity|null{
  if(!s||s.privateMenuReview||!s.packageVerified||!s.prepared||!s.packageCommit||
    !validNativeRevision(s.nativeSettingsScope)||candidateTest!==(s.nativeCandidateTestScope===true))return null
  return {root:options.root,scope:s.nativeSettingsScope.toLowerCase(),commit:s.packageCommit,mode:candidateTest?'candidate':'production'}
}
function sameProductProfileScope(a:ProductProfileIdentity,b:ProductProfileIdentity):boolean{
  return a.root===b.root&&a.scope===b.scope&&a.commit===b.commit&&a.mode===b.mode
}
function productProfilesForScope(profiles:NativeProductProfile[],mode:NativeProductScope):NativeProductProfile[]{
  if(mode==='candidate')return profiles
  // Legacy production stays exactly P/B/Q + explicit FG. Only a typed
  // ordinary backend family-title contract can offer extended/ready-Off.
  // The mode/extent still requires an owned current probe before Play.
  return profiles.filter(p=>p.frameGenerationModes.includes('off')&&
    (!extendedNativeProductQuality(p.quality)||(p.evidencePolicy==='family-title-current-probe'||p.evidencePolicy==='experimental-matched-title-current-probe'||p.evidencePolicy==='experimental-mixed-title-current-probe')))
    .map(p=>(p.evidencePolicy==='family-title-current-probe'||p.evidencePolicy==='experimental-matched-title-current-probe'||p.evidencePolicy==='experimental-mixed-title-current-probe')?p:({...p,frameGenerationModes:p.frameGenerationModes.filter(m=>m==='off'||m==='fsr3-sdk-default-2x')}))
}
function exactCandidateProfiles(raw:NativeProductProfile[]|undefined,extended?:NativeProductLocalStatus):NativeProductProfile[]{
  if(!Array.isArray(raw))return []
  const result:NativeProductProfile[]=[]
  for(const p of raw){
    const isExtended=extendedNativeProductQuality(p?.quality)
    // Both the exact offered tuple and the separate local recipe verification
    // are required; an absent/refused extended stage never hides valid P/B/Q.
    if(isExtended&&(extended?.state!=='verifiedLocalFiles'||extended.srFilesVerified!==true))continue
    const resolution=p?.resolution??(p?.outputWidth===2560&&p?.outputHeight===1440?'1440p':undefined)
    if(!nativeResolution(resolution))return []
    const [ow,oh]=outputTuple(resolution),tuple=nativeProductTuple(p?.quality,resolution)
    if(!tuple||p.evidencePolicy!==undefined&&p.evidencePolicy!=='family-title-current-probe'&&p.evidencePolicy!=='experimental-matched-title-current-probe'&&p.evidencePolicy!=='experimental-mixed-title-current-probe'||p.upscaler!=='dlss-sr'||p.outputWidth!==ow||p.outputHeight!==oh||p.renderScalePercent!==tuple[0]||p.renderWidth!==tuple[1]||p.renderHeight!==tuple[2]||
       !Array.isArray(p.frameGenerationModes)||!p.frameGenerationModes.length||!p.frameGenerationModes.every(m=>m==='off'||m==='fsr3-sdk-default-2x'||m==='fsr3-sdk-default-2x-ready-off')||result.some(x=>x.quality===p.quality&&x.resolution===resolution))return []
    const modes=[...new Set(p.frameGenerationModes)].filter(m=>!isExtended||m==='off'||extended?.fgFilesVerified===true)
    if(modes.length)result.push({...p,resolution,frameGenerationModes:modes})
  }
  return result
}
function inspectedCandidateProfiles(s:EngineHookStatus):NativeProductProfile[]{
  const id=candidateProfileIdentity(s)
  // Ordinary readback or an older backend with no explicit inspection
  // scope never grants a selectable product mode.
  if(!id||s.nativeProductProbeScope!==id.mode)return []
  const profiles=exactCandidateProfiles(s.nativeProductProbeProfiles,s.nativeProductExtendedProvider).flatMap(p=>{
    const local=extendedNativeProductQuality(p.quality)?s.nativeProductExtendedProvider:s.nativeProductProvider
    if(local?.state!=='verifiedLocalFiles'||local.srFilesVerified!==true)return []
    const modes=p.frameGenerationModes.filter(m=>m==='off'||local.fgFilesVerified===true)
    return modes.length?[{...p,frameGenerationModes:modes}]:[]
  })
  return productProfilesForScope(profiles,id.mode)
}
function currentCandidateProfiles(s:EngineHookStatus|null):NativeProductProfile[]{
  const id=candidateProfileIdentity(s),view=candidateProfilesView
  return id&&view&&sameProductProfileScope(id,view)?productProfilesForScope(view.profiles,id.mode):[]
}
function validCandidateSelection(s:EngineHookStatus|null):boolean{
  if(!candidateSelection)return true
  if(candidateSelection.frameGeneration!=='off'&&options.nativeDisplayMode==='windowed')return false
  const id=nativeSettingsIdentity(s,options.root)
  return !!id&&currentCandidateProfiles(s).some(p=>p.quality===candidateSelection!.quality&&p.resolution===candidateSelection!.resolution&&p.frameGenerationModes.includes(candidateSelection!.frameGeneration))&&
    (candidateGraphicsRevision?candidateGraphicsRevision.root===id.root&&candidateGraphicsRevision.scope===id.scope&&candidateGraphicsRevision.revision===id.revision:
      configuredNativeProduct(s)?.quality===candidateSelection.quality&&configuredNativeProduct(s)?.resolution===candidateSelection.resolution)
}
function dlssPickerValue(s:EngineHookStatus|null):string{
  return !s?.privateMenuReview&&(dlssRequested||candidateSelection||showConfiguredNativeProduct(s))?'dlss-sr':options.upscaler
}
function dlssSelectionReady(s:EngineHookStatus|null):boolean{
  // Saved readback is not a current capability result in either scope.
  // Actual owned same-adapter probe still runs before Native Play.
  return !(dlssRequested||candidateSelection||showConfiguredNativeProduct(s))||
    !!(candidateSelection&&candidateProfileIdentity(s)&&validCandidateSelection(s))
}
function defaultCandidateFg(profile:NativeProductProfile,display:string|undefined):NativeProductFg{
  return display!=='windowed'&&profile.frameGenerationModes.includes('fsr3-sdk-default-2x-ready-off')?'fsr3-sdk-default-2x-ready-off':'off'
}
function selectedCandidateFg(profile:NativeProductProfile,display:string|undefined,previous:NativeProductFg|undefined):NativeProductFg{
  if(previous==='fsr3-sdk-default-2x'&&profile.frameGenerationModes.includes(previous)&&display!=='windowed')return previous
  return defaultCandidateFg(profile,display)
}
function providerAliasNeedsApply(s:EngineHookStatus|null,q:NativeProductQuality):boolean{
  const id=candidateProfileIdentity(s),view=candidateProfilesView
  return !!id&&!!view&&sameProductProfileScope(id,view)&&!!view.aliasNeedsApply?.[extendedNativeProductQuality(q)?'extended':'base']
}
function productResolution(s:EngineHookStatus|null):NativeResolution{return candidateSelection?.resolution??configuredNativeProduct(s)?.resolution??options.resolution}
function stageCandidateQuality(s:EngineHookStatus|null,q:NativeProductQuality,resolution:NativeResolution=productResolution(s)):boolean{
  if(!candidateProfileIdentity(s)||nativeDraftState==='conflict'||nativeDraftState==='unverified')return false
  const p=currentCandidateProfiles(s).find(v=>v.quality===q&&v.resolution===resolution&&v.frameGenerationModes.includes('off'))
  const id=nativeSettingsIdentity(s,options.root)
  if(!p||!id)return false
  const previous=candidateSelection?.frameGeneration
  const mode=selectedCandidateFg(p,options.nativeDisplayMode,previous)
  // Normal Off reserves verified standby only where genuinely offered.
  // Preserve a deliberate existing On only for the compatible new tuple.
  if(previous==='fsr3-sdk-default-2x'&&previous!==mode)setNotice(t('Frame generation')+' · '+t('Unavailable'),true)
  candidateSelection={upscaler:'dlss-sr',quality:p.quality,resolution:p.resolution,frameGeneration:mode}
  options={...options,resolution:p.resolution}
  candidateGraphicsRevision=configuredNativeProduct(s)?.quality===p.quality&&configuredNativeProduct(s)?.resolution===p.resolution&&!providerAliasNeedsApply(s,p.quality)?null:id
  dirtySettings=!!candidateGraphicsRevision||!!nativePendingDraft&&nativeDraftState==='active'
  return true
}
function clearDlssIntent():void{
  dlssRequested=false;candidateProfilesView=null;candidateInspectionText=''
  clearCandidateSelection()
}
// An intentional DLSS upscaler choice replaces only an un-applied stock
// graphics selection. Keep shared edited INI fields at the same exact
// revision; never discard a stale/conflicting draft or change saved bytes.
function replacePendingStockGraphicsForDlss(s:EngineHookStatus):boolean{
  const d=nativePendingDraft
  if(!d||!['resolution','upscaler','renderScale'].some(k=>k in d.changes))return true
  if(nativeDraftState!=='active'||!nativeDraftMatches(d,s,options.root))return false
  const changes={...d.changes}
  delete changes.resolution;delete changes.upscaler;delete changes.renderScale
  const baseline=adoptNativeSharedObserved(adoptObserved(options,s.observedSettings,false),s,new Set<NativeConfigField>())
  if(Object.keys(changes).length){
    const next=parseNativePendingDraft({...d,changes})
    const value=next?nativeDraftCandidate(next,s,baseline):null
    if(!next||!value)return false
    nativePendingDraft=next;applyNativeDraftCandidate(next,value)
  }else{
    options=baseline;nativePendingDraft=null;nativeDraftState='none';nativeDraftPersisted=false
    nativeFieldEdits.clear();dirtySettings=false
  }
  remember()
  return true
}
function requestDlssInspection():boolean{
  if(busy()||pending||!status||!candidateProfileIdentity(status)||statusKey!==inputKey()||options.privateFsrFg==='sdk-default-diagnostic-2x'||nativeDraftState==='conflict'||nativeDraftState==='unverified')return false
  if(!replacePendingStockGraphicsForDlss(status)){setNotice(t('Review previous settings'),true);return false}
  dlssRequested=true;candidateProfilesView=null;candidateInspectionText=''
  void refreshNative(true);views.updateChrome();return true
}
function clearCandidateSelection():void{
  candidateSelection=null;candidateGraphicsRevision=null
  dirtySettings=!!nativePendingDraft&&nativeDraftState==='active'
}
function endCandidateTest():void{
  queuedRestartSelection=null
  if(!candidateTest)return
  if(candidateBase)options={...candidateBase}
  candidateBase=null;candidateTest=false;candidateArchive=null;candidateProfilesView=null;candidateInspectionText='';dlssRequested=false
  nativePendingDraft=null;nativeDraftState='none';nativeFieldEdits.clear();nativeDraftPersisted=false
  clearCandidateSelection();customFpsEditing=false;sharedFieldView=null;status=null;statusKey='';++request
}
function nativeRequestOptions(s:EngineHookStatus|null,applyIntent:boolean,purpose:EngineHookAction|'status'='status'):EngineHookOptions{
  const result=nativeBackendOptions(options,s)
  const productPurpose=purpose==='status'||purpose==='play'
  const productValid=productPurpose&&candidateSelection&&candidateProfileIdentity(s)&&validCandidateSelection(s)
  if(candidateTest&&(!s?.privateMenuReview)){
    result.candidateTest=true
    if(purpose==='update'&&candidateArchive)result.localNativeCandidateArchive=candidateArchive
  }
  // Product selection never infers candidate opt-in or a stock transition.
  // The backend still checks the exact runtime and live owned probe on Play.
  if(productValid)result.productGraphics={...candidateSelection!}
  const apply=(applyIntent||!!(productValid&&candidateGraphicsRevision))&&(!nativePendingDraft||nativeDraftState==='active'&&!!s&&nativeDraftMatches(nativePendingDraft,s,options.root)&&!!nativeDraftCandidate(nativePendingDraft,s,options,false))&&
    (!candidateSelection||!!productValid)
  result.applySettings=apply
  if(purpose==='prewarm'&&savedProductPrewarm(s)){
    result.applySettings=false
    delete result.nativeTitleAggregateEdits
    result.expectedSettingsRevision=nativeSettingsIdentity(s,options.root)!.revision
    return result
  }
  if(!apply)delete result.nativeTitleAggregateEdits
  const id=nativeSettingsIdentity(s,options.root)
  if(apply&&id){
    result.expectedSettingsRevision=id.revision
    if(!result.productGraphics&&explicitStockTransition(s,nativePendingDraft,nativeDraftState))result.nativeProviderTransition='stock'
  }
  return result
}

export function nativeHotkeyOptions():EngineHookOptions{
  const result:EngineHookOptions={...nativeBackendOptions(options,status),allowLowMemorySmoke:false,applySettings:false}
  delete result.nativeTitleAggregateEdits
  // Even during an in-flight status refresh, the opted test must never fall
  // back to a real normal data-root hotkey request. The backend will refuse
  // any missing copied profile/identity.
  if(candidateTest&&!status?.privateMenuReview)result.candidateTest=true
  if(candidateSelection&&candidateProfileIdentity(status)&&validCandidateSelection(status))result.productGraphics={...candidateSelection}
  return result
}
export function nativeSelected():boolean{return chosen&&!state.config?.linux}
export function nativeReady():boolean{return nativeSelected()&&!pending&&statusKey===inputKey()&&!!status?.canPlay&&dlssSelectionReady(status)&&(!candidateTest||!!status.nativeCandidateTestScope&&validCandidateSelection(status))}
// Native prerequisites use the existing System runtime page. Never change
// the renderer choice or a private/candidate review workspace.
export function nativeBaseSetupAllowed():boolean{return !state.config?.linux&&!candidateTest&&!status?.privateMenuReview}
export function nativeBaseSetupRoot():string{return options.root}
export function nativeBaseInstalled(root:string):void{
  if(!nativeBaseSetupAllowed())return
  if(root!==options.root){
    clearDlssIntent();options={...DEFAULT,root};dirtySettings=false;nativeFieldEdits.clear()
    if(nativePendingDraft)nativeDraftState='unverified'
    customFpsEditing=false;sharedFieldView=null
  }
  ++request;status=null;pending=false;failed=false;statusKey='';remember()
}
export function nativePrepared():boolean{return nativeSelected()&&!pending&&statusKey===inputKey()&&!!status?.prepared}
export function nativeCanPrepare():boolean{return nativeSelected()&&!pending&&statusKey===inputKey()&&(status?.prepared?actionReady('prewarm'):!!status?.canPrepare&&!productBlocksStockAction('prepare',status))}
export function nativeFullKnownReady():boolean{return nativeSelected()&&!pending&&statusKey===inputKey()&&
  !dirtySettings&&!!status?.prepared&&!!status?.canPrepare&&!!status?.nativeFullKnownAvailable}
function inputKey():string{return JSON.stringify([state.config?.paths,options,dirtySettings,[...nativeFieldEdits].sort(),nativePendingDraft,nativeDraftState,candidateTest,candidateArchive,candidateSelection,candidateGraphicsRevision,dlssRequested])}
// A modal approves the exact renderer workspace/settings and the particular
// current readiness response, not any later status on a different path.
function readinessFingerprint():string|null{
  return nativeSelected()&&!pending&&statusKey===inputKey()&&status?
    JSON.stringify([statusKey,request]):null
}
export interface NativeLaunchRequest { options:EngineHookOptions; fingerprint:string }
// Current backend explicitly admits the exact compatible managed operation.
// An older backend without this field retains its original heavy canPrepare
// gate (never assumes a legacy update is verify-only). Explicit false wins.
function updateReadyStatus(s:EngineHookStatus|null):boolean{
  if(!s?.nativeUpdateAvailable)return false
  return (s.canUpdate??s.canPrepare)===true
}
function savedProductPrewarm(s:EngineHookStatus|null):boolean{
  const saved=showConfiguredNativeProduct(s)
  if(!saved||!s?.canPrewarm||candidateTest||s.nativeCandidateTestScope||dirtySettings||nativePendingDraft||candidateGraphicsRevision||!nativeSettingsIdentity(s,options.root))return false
  if(candidateSelection&&(candidateSelection.quality!==saved.quality||candidateSelection.resolution!==saved.resolution))return false
  const provider=extendedNativeProductQuality(saved.quality)?s.nativeProductExtendedProvider:s.nativeProductProvider
  const inspected=extendedNativeProductQuality(saved.quality)?candidateProfilesView?.aliasNeedsApply?.extended:candidateProfilesView?.aliasNeedsApply?.base
  return provider?.aliasNeedsApply!==true&&inspected!==true
}
function prewarmReady(s:EngineHookStatus|null):boolean{return !!s?.prepared&&(s.canPrewarm??s.canPrepare)===true}
function productBlocksStockAction(action:EngineHookAction,s:EngineHookStatus|null):boolean{
  if(action==='prewarm'&&savedProductPrewarm(s))return false
  // These operations do not admit a product profile. Refuse early rather
  // than discard a dirty typed choice or silently launch a stock operation.
  return (action==='prepare'||action==='prewarm'||action==='benchmark')&&
    !!(candidateSelection||dlssRequested||showConfiguredNativeProduct(s))
}
function actionReady(action:EngineHookAction):boolean{
  if(!status||productBlocksStockAction(action,status))return false
  if(status.privateMenuReview)return action==='play'&&!dirtySettings&&status.canPlay
  if(action!=='play'&&pendingNativeAggregate())return false
  if(action==='full-known')return nativeFullKnownReady()
  if(action==='prewarm')return prewarmReady(status)
  if(action==='update')return updateReadyStatus(status)&&!dirtySettings&&(!candidateTest||!!candidateArchive&&!!status.nativeCandidateTestAvailable)
  if(action==='prepare')return !!status.canPrepare&&!status.prepared
  return !!status.canPlay&&dlssSelectionReady(status)&&(!candidateTest||!!status.nativeCandidateTestScope&&validCandidateSelection(status))
}
// Shell rechecks *after* awaited settings persistence as well as the modal.
// Do not test busy() here: the shell owns the starting reservation then.
export function nativeLaunchMatches(confirmed:NativeLaunchRequest,action:EngineHookAction):boolean{
  return readinessFingerprint()===confirmed.fingerprint&&actionReady(action)
}
// This is a renderer selection, not a tab selection. Keep native readiness
// valid from Home and after a restart/path change or Native operation.
export function ensureNativeStatus():void{
  if(!nativeSelected()||!state.config||!state.settingsLoaded)return
  const active=!!state.process?.active
  if(active){wasActive=true;return}
  if(wasActive){wasActive=false;statusKey=''}
  if(busy())return
  if(statusKey!==inputKey()||(!status&&!pending&&!failed))void refreshNative()
}
export function nativeCheckLabel():string{
  if(pending)return t('Checking native backend.')
  if(failed||!status?.canPlay&&!!status?.blockers.length)return t('Unavailable')
  if(!dlssSelectionReady(status))return t(candidateTest?'Candidate test not ready':'Unavailable')
  if(candidateTest)return t(nativeReady()?'Validate & Start Test':'Candidate test not ready')
  return t(status?.canPlay?'Ready to play':'Native data not prepared')
}
function adoptObserved(current:EngineHookOptions,observed:EngineHookObserved|null|undefined,dirty:boolean):EngineHookOptions{
  if(dirty||!observed?.launcherRepresentable)return current
  if(!nativeResolution(observed.resolution)||
    (observed.upscaler!=='fsr4'&&observed.upscaler!=='rockstar'&&observed.upscaler!=='native')||
    ![50,59,67,77,100].includes(observed.renderScale??-1))return current
  return {...current,resolution:observed.resolution,upscaler:observed.upscaler,renderScale:observed.renderScale as EngineHookOptions['renderScale']}
}
function observedLabel(s:EngineHookObserved,product:ReturnType<typeof configuredNativeProduct>=null):string{
  const scale=product?nativeProductQualityLabel(product.quality):s.renderScale===null?s.rawRenderScale:s.renderScale+'%'
  const up=product?'NVIDIA DLSS Super Resolution':s.upscaler==='fsr4'?'FSR 4':s.upscaler==='rockstar'?'TAAU':s.upscaler==='native'?t('Native resolution'):s.upscaler
  return [s.resolution,up,scale].join(' \u00b7 ')
}
export function nativeSummary():string{
  if(status?.privateMenuReview)return status.packageVersion??t('Native runtime')
  if(candidateSelection&&candidateProfileIdentity(status)&&validCandidateSelection(status)){
    const p=currentCandidateProfiles(status).find(v=>v.quality===candidateSelection!.quality&&v.resolution===candidateSelection!.resolution)
    if(p)return ['Native','NVIDIA DLSS Super Resolution',nativeProductQualityLabel(p.quality),t('Experimental')].join(' · ')
  }
  if(dlssRequested&&!dlssSelectionReady(status))return ['Native','NVIDIA DLSS Super Resolution',t(pending?'Checking native backend.':'Unavailable')].join(' · ')
  const product=showConfiguredNativeProduct(status)
  if((!dirtySettings||product)&&status?.observedSettings)return 'Native \u00b7 '+observedLabel(status.observedSettings,product)
  return ['Native',''+options.resolution,options.upscaler==='fsr4'?'FSR 4 · '+options.renderScale+'%':options.upscaler==='rockstar'?'TAAU 67%':t('Native resolution')].join(' · ')
}
function busy():boolean{return !!state.process?.active||state.starting||state.stopping||state.runtimeBusy||!!state.runtimeAuto?.active||state.updateInstalling||!!state.benchmarkActive||!!state.setupBusy||state.editingProfile||state.modsBusy}
function gb(bytes:number):string{return Number.isFinite(bytes)?(bytes/1073741824).toFixed(1)+' GiB':'—'}
export function rendererChoice():string{
  if(state.config?.linux)return ''
  const disabled = busy() ? ' disabled' : ''
  return '<div class="renderer-choice renderer-glass" role="group" aria-labelledby="renderer-heading"><span class="nav-pill" aria-hidden="true"></span>'+
    '<button type="button" data-renderer="classic" aria-pressed="'+!chosen+'"'+disabled+'>'+tx('Classic')+'</button>'+
    '<button type="button" data-renderer="native" aria-pressed="'+chosen+'"'+disabled+'>'+tx('Native')+'</button></div>'
}
export function selectRenderer(next:'classic'|'native'):void{
  if(busy())return
  // Legacy capture belongs to the old renderer's mounted controls. Clear it
  // before replacing the pane so the next key cannot edit a hidden binding.
  state.capturingBind=null;state.capturingRemap=null
  if(next==='classic'){endCandidateTest();clearDlssIntent()}
  chosen=next==='native';status=null;pending=false;failed=false;statusKey='';customFpsEditing=false;sharedFieldView=null;++request
  if(nativePendingDraft){nativeDraftState='unverified';dirtySettings=false;nativeFieldEdits.clear()}
  remember()
  views.renderPane()
  // The freshly mounted Native page starts its own preflight.
}
async function refreshNative(inspectProductProvider=false):Promise<void>{
  if(!nativeSelected()||!state.config)return
  const requested=nativeRequestOptions(status,dirtySettings)
  const inspect=inspectProductProvider&&!status?.privateMenuReview
  if(inspect)requested.inspectProductProvider=true
  let recheckDraft=false,recheckProduct=false,recheckInspection=false
  const token=++request;const key=inputKey();statusKey=key;pending=true;failed=false;status=null;updateNativeCard()
  try{
    const value=await invoke<EngineHookStatus>('enginehook_status',{config:state.config,options:requested})
    if(token===request&&chosen&&key===inputKey()){
      status=value
      const candidateId=candidateProfileIdentity(value)
      if(inspect&&!value.privateMenuReview){
        candidateProfilesView=candidateId?{...candidateId,profiles:inspectedCandidateProfiles(value),aliasNeedsApply:{base:value.nativeProductProvider?.aliasNeedsApply===true,extended:value.nativeProductExtendedProvider?.aliasNeedsApply===true}}:null
        const baseDetail=value.nativeProductProvider?.detail??'',extendedDetail=value.nativeProductExtendedProvider?.detail??''
        candidateInspectionText=[baseDetail,extendedDetail&&extendedDetail!==baseDetail?t('Ultra Quality')+' / DLAA: '+extendedDetail:''].filter(Boolean).join(' · ')||
          (value.blockers??[]).join(' · ')||t('Unavailable')
      }else if((candidateProfilesView||candidateSelection)&&(!candidateId||!candidateProfilesView||!sameProductProfileScope(candidateId,candidateProfilesView))){
        candidateProfilesView=null;candidateInspectionText=''
        if(candidateSelection)clearCandidateSelection()
      }
      // A successful ordinary candidate adoption/import while DLSS is
      // selected also checks the new exact scope once, not every refresh.
      // A configured DLSS readback is already selected, so there may be no
      // dropdown change event when returning to Native. Inspect that exact
      // candidate scope once too, but never an explicit pending stock choice.
      if(!inspect&&(dlssRequested||!!showConfiguredNativeProduct(value))&&candidateId&&!candidateProfilesView&&!candidateSelection)recheckInspection=true
      if(value.privateMenuReview){
        // This separate local review build owns its fixed test scope. Do not
        // serialize arbitrary pending graphics changes into the supervisor.
        options={...options,root:value.root,applySettings:false}
        clearDlssIntent();dirtySettings=false;nativeFieldEdits.clear()
        if(nativePendingDraft)nativeDraftState='conflict'
        const reviewRoot=document.getElementById('eh-root') as HTMLInputElement|null
        if(reviewRoot)reviewRoot.value=options.root
      }else if(nativePendingDraft&&(nativeDraftState==='unverified'||
        nativeDraftState==='active'&&(!nativeDraftMatches(nativePendingDraft,value,options.root)||!nativeDraftCandidate(nativePendingDraft,value,options,false)))){
        const wasActive=nativeDraftState==='active'
        // First adopt the authoritative current file, never the persisted
        // preview. Only overlay explicit fields when the exact revision matches.
        options=adoptNativeSharedObserved(adoptObserved(options,value.observedSettings,false),value,new Set<NativeConfigField>())
        const candidate=!wasActive&&nativeDraftMatches(nativePendingDraft,value,options.root)?
          nativeDraftCandidate(nativePendingDraft,value,options):null
        if(candidate){applyNativeDraftCandidate(nativePendingDraft,candidate);recheckDraft=true}
        else{
          nativeDraftState='conflict';dirtySettings=false;nativeFieldEdits.clear()
          // A stale expected-revision status must be replaced with an ordinary
          // no-apply check so the user can still play current saved settings.
          recheckDraft=wasActive&&requested.applySettings===true
        }
      }else options=adoptNativeSharedObserved(adoptObserved(options,value.observedSettings,dirtySettings),value,nativeFieldEdits)
      // Native may have committed a queued startup choice (or a genuine
      // live quality change). Read back the actual saved provider/scale,
      // not the earlier launcher selection or a guessed successful apply.
      const actualSaved=showConfiguredNativeProduct(value),newSaved=actualSaved?.quality
      if(queuedRestartSelection&&(!candidateId||candidateId.scope!==queuedRestartSelection.scope||candidateId.mode!==queuedRestartSelection.mode))queuedRestartSelection=null
      const consumedSelection=queuedRestartSelection&&candidateId&&!dirtySettings&&newSaved===queuedRestartSelection.quality&&actualSaved?.resolution===queuedRestartSelection.resolution&&
        !value.nativeRestartQuality&& !value.nativeRestartQualityError?queuedRestartSelection:null
      if(consumedSelection){
        const profile=currentCandidateProfiles(value).find(p=>p.quality===consumedSelection.quality&&p.resolution===actualSaved?.resolution)
        if(profile&&profile.frameGenerationModes.includes(consumedSelection.frameGeneration)&&
          (consumedSelection.frameGeneration==='off'||options.nativeDisplayMode!=='windowed')){
          candidateSelection={upscaler:'dlss-sr',quality:consumedSelection.quality,resolution:profile.resolution,frameGeneration:consumedSelection.frameGeneration}
          candidateGraphicsRevision=null;queuedRestartSelection=null;dlssRequested=true;recheckProduct=true
        }else if(!inspect){
          clearCandidateSelection();candidateProfilesView=null;candidateInspectionText='';dlssRequested=true;recheckInspection=true
        }else{
          queuedRestartSelection=null;clearCandidateSelection()
          setNotice(t('The queued quality was applied, but the session Frame Generation selection needs reviewing.'),true)
        }
      }else if(!inspect&&candidateId&&candidateSelection&&candidateGraphicsRevision===null&&!dirtySettings&&
          newSaved&&(newSaved!==candidateSelection.quality||actualSaved?.resolution!==candidateSelection.resolution)){
        // A genuine in-game live reset may also change the saved quality.
        // Preserve an explicit compatible session FG when its actual profile
        // remains known; otherwise ask the ordinary inspection to refresh.
        if(!stageCandidateQuality(value,newSaved,actualSaved!.resolution)){
          clearCandidateSelection();candidateProfilesView=null;candidateInspectionText='';dlssRequested=true
          recheckInspection=true
        }else recheckProduct=true
      }
      if(inspect&&candidateId&&!recheckDraft){
        const profiles=currentCandidateProfiles(value),saved=showConfiguredNativeProduct(value)?.quality,savedResolution=showConfiguredNativeProduct(value)?.resolution
        const savedProfile=profiles.find(p=>p.quality===saved&&p.resolution===savedResolution&&p.frameGenerationModes.includes('off'))
        if(!candidateSelection){
          // Saved exact DLSS readback is enough to select that same offered
          // quality (no settings write), so FG can be changed immediately.
          // A fresh DLSS intent from stock may use offered Performance, but
          // never substitute another mode for saved readback that is refused.
          const preferred=saved?savedProfile:dlssRequested?
            profiles.find(p=>p.quality==='performance'&&p.resolution===options.resolution&&p.frameGenerationModes.includes('off')):undefined
          if(preferred)recheckProduct=stageCandidateQuality(value,preferred.quality,preferred.resolution)
        }else if(savedProfile&&candidateGraphicsRevision===null&&candidateSelection.quality===saved&&candidateSelection.resolution===savedResolution&&
          (!savedProfile.frameGenerationModes.includes(candidateSelection.frameGeneration)||
            candidateSelection.frameGeneration!=='off'&&options.nativeDisplayMode==='windowed'||
            candidateSelection.frameGeneration!=='fsr3-sdk-default-2x'&&candidateSelection.frameGeneration!==defaultCandidateFg(savedProfile,options.nativeDisplayMode))){
          // Same saved quality only: preserve an explicitly selected valid
          // FG intent; otherwise stage Off with the existing visible notice.
          // Never re-authorize a changed/stale pending graphics revision here.
          recheckProduct=stageCandidateQuality(value,savedProfile.quality,savedProfile.resolution)
        }
      }
      statusKey=recheckDraft||recheckProduct||recheckInspection?'':inputKey();remember()
      const controls:[string,string][]=[['eh-resolution',dlssPickerValue(value)==='dlss-sr'?productResolution(value):options.resolution],['eh-upscaler',dlssPickerValue(value)]]
      for(const [id,v] of controls){const el=document.getElementById(id) as HTMLSelectElement|null;if(el)el.value=v}
    }else if(token===request)statusKey=''
  }catch(error){if(token===request&&chosen){if(key===inputKey()){
    failed=true
    if(inspect){candidateProfilesView=null;candidateInspectionText=String(error||t('Unavailable'))}
  }else statusKey=''}}
  finally{if(token===request){pending=false;if(recheckDraft||recheckProduct||recheckInspection){void refreshNative(recheckInspection&&!recheckDraft&&!recheckProduct);return}updateNativeCard();views.updateChrome()}}
}
function option(value:string,label:string,selected:string|number):string{return '<option value="'+esc(value)+'"'+(String(selected)===value?' selected':'')+'>'+tx(label)+'</option>'}
// The private FG diagnostic pins real DLSS SR; the disabled selection's
// value still represents the ordinary profile and must never be changed.
// One Render scale picker, two distinct value domains. DLSS quality names
// are typed product requests, never coerced into the stock percentage enum.
function stockRenderScaleOptions(value:NativeProductScale):string{
  return option('50','Performance (50%)',value)+option('59','Balanced (59%)',value)+option('67','Quality (67%)',value)+option('77','Ultra Quality (77%)',value)+option('100','100%',value)
}
function productRenderScaleValue(s:EngineHookStatus|null):NativeProductQuality|''{
  return candidateSelection?.quality??configuredNativeProduct(s)?.quality??''
}
function productRenderScaleOptions(s:EngineHookStatus|null):string{
  const profiles=currentCandidateProfiles(s).filter(p=>p.resolution===productResolution(s)&&p.frameGenerationModes.includes('off'))
  const selected=productRenderScaleValue(s)
  const label=(q:NativeProductQuality)=>nativeProductQualityLabel(q)+(q==='quality-custom-77'?' (77% · '+t('Custom')+')':'')
  let html=''
  if(!selected)html='<option value="" selected disabled>'+tx(pending?'Checking native backend.':profiles.length?'Render scale':'Unavailable')+'</option>'
  if(selected&&!profiles.some(p=>p.quality===selected))html+='<option value="'+esc(selected)+'" selected disabled>'+esc(label(selected))+'</option>'
  for(const p of profiles){
    html+='<option value="'+esc(p.quality)+'"'+(p.quality===selected?' selected':'')+'>'+esc(label(p.quality)+' · '+p.renderWidth+' × '+p.renderHeight)+'</option>'
  }
  return html
}
function nativeRenderScaleAvailable(s:EngineHookStatus|null,dlss:boolean):boolean{
  if(!dlss)return options.upscaler==='fsr4'
  return !!candidateProfileIdentity(s)&&currentCandidateProfiles(s).some(p=>p.resolution===productResolution(s)&&p.frameGenerationModes.includes('off'))
}
function syncNativeRenderScale(el:HTMLSelectElement,s:EngineHookStatus|null):void{
  const dlss=dlssPickerValue(s)==='dlss-sr'
  const value=dlss?productRenderScaleValue(s):String(s?.privateMenuReview?50:options.renderScale)
  const html=dlss?productRenderScaleOptions(s):stockRenderScaleOptions((s?.privateMenuReview?50:options.renderScale))
  const signature=(dlss?'dlss:':'stock:')+html
  if(el.dataset.scaleChoices!==signature){el.innerHTML=html;el.dataset.scaleChoices=signature}
  if(el.value!==value)el.value=value
}
function privateFgUpscalerLabel(value:string,selected:string,fixed:boolean):string{
  if(fixed&&value===selected)return 'NVIDIA DLSS Super Resolution'
  return value==='fsr4'?'AMD FSR 4':value==='rockstar'?t('Game upscaler'):value==='native'?t('Native resolution'):value
}
export function nativeHome(showHeader=true):string{
  const heading = showHeader ? '<header class="lens native-renderer"><h1 id="renderer-heading">'+tx('Switch renderer')+'</h1>'+rendererChoice()+
    '<p>'+tx('This selects the renderer used by Play throughout the launcher. Classic settings are kept separate.')+'</p>'+
    '<ul class="native-warnings"><li role="note"><strong>'+tx('Native')+': </strong>'+tx('Highly experimental. Expect bugs, graphical glitches and possible crashes. Use Classic for a more stable experience.')+'</li></ul></header>' : ''
  if(!nativeSelected())return '<section class="native-workspace">'+heading+'</section>'
  const upscalerPicker=dlssPickerValue(status)
  return '<section class="native-workspace">'+heading+'<div class="enginehook-grid">'+
    '<section class="lens native-card" data-native-card="graphics"><header><h2>'+tx(showHeader?'Quick settings':'Graphics')+'</h2><p>'+tx('Native configuration')+'</p></header>'+
      '<label class="native-field" data-native-setting="display">'+tx('Resolution')+'<select id="eh-resolution">'+option('1440p','1440p (2560 × 1440)',options.resolution)+option('1080p','1080p (1920 × 1080)',options.resolution)+option('2160p','2160p (3840 × 2160)',options.resolution)+'</select></label>'+
      '<label class="native-field" id="eh-native-display-row" data-native-setting="display" data-native-config="display-mode" hidden>'+tx('Display mode')+'<select id="eh-native-display" aria-describedby="eh-native-shared-note">'+option('borderless','Borderless',options.nativeDisplayMode??'borderless')+option('windowed','Windowed',options.nativeDisplayMode??'borderless')+'</select></label>'+
      '<label class="native-field" id="eh-native-present-row" data-native-setting="display" data-native-config="present-mode" hidden>'+tx('VSync')+'<select id="eh-native-present" aria-describedby="eh-native-shared-note">'+option('','Unavailable',options.nativePresentMode??'')+option('tearing','Off',options.nativePresentMode??'')+option('vsync','On',options.nativePresentMode??'')+'</select></label>'+
      '<label class="native-field" id="eh-native-fps-row" data-native-setting="display" data-native-config="fps-cap" hidden>'+tx('FPS cap')+'<select id="eh-native-fps" aria-describedby="eh-native-shared-note">'+option('','Unavailable','')+option('auto','Auto','')+option('uncapped','Unlimited','')+
        ['30','60','75','90','100','120','144','165','180','240'].map(n=>option(n,n,'')).join('')+option('custom','Custom','')+'</select></label>'+
      '<label class="native-field" id="eh-native-fps-custom-row" data-native-setting="display" data-native-config="fps-cap" hidden>'+tx('Custom')+'<input id="eh-native-fps-custom" aria-describedby="eh-native-shared-note" type="number" min="20" max="1000" step="0.001" inputmode="decimal" aria-label="'+tx('FPS cap')+'"></label>'+
      '<label class="native-field" data-native-setting="graphics">'+tx('Upscaling')+'<select id="eh-upscaler">'+option('fsr4','AMD FSR 4',upscalerPicker)+option('rockstar','Game upscaler',upscalerPicker)+option('native','Native resolution',upscalerPicker)+(status?.privateMenuReview?'<option value="dlss-sr" hidden disabled>NVIDIA DLSS Super Resolution</option>':option('dlss-sr','NVIDIA DLSS Super Resolution',upscalerPicker))+'</select></label>'+
      '<label class="native-field" id="eh-native-console-profile-row" data-native-setting="graphics" data-native-config="console-profile" hidden>'+tx('Console profile')+'<select id="eh-native-console-profile" aria-describedby="eh-native-shared-note">'+option('','Unavailable','')+'<option value="custom" disabled>'+tx('Custom')+'</option>'+option('series-s','Xbox Series S','')+option('series-x','Xbox Series X','')+option('ps5','PS5','')+option('ps5-pro','PS5 Pro','')+'</select></label>'+
      '<label class="native-field" id="eh-native-graphics-preset-row" data-native-setting="graphics" data-native-config="graphics-preset" hidden>'+tx('Graphics preset')+'<select id="eh-native-graphics-preset" aria-describedby="eh-native-shared-note">'+option('','Unavailable','')+'<option value="custom" disabled>'+tx('Custom')+'</option>'+option('title','Default','')+option('low','Low','')+option('medium','Medium','')+option('high','High','')+option('ultra','Ultra','')+'</select></label>'+
      '<label class="native-field" id="eh-native-texture-row" data-native-setting="graphics" data-native-config="texture-detail" hidden>'+tx('Texture detail')+'<select id="eh-native-texture" aria-describedby="eh-native-shared-note">'+option('','Unavailable',options.nativeTextureDetail??'')+
        [50,60,70,80,90,100].map(n=>option(String(n),n+'%',options.nativeTextureDetail??'')).join('')+'</select></label>'+
      '<label id="eh-ordinary-scale-row" class="native-field" data-native-setting="graphics">'+tx('Render scale')+'<select id="eh-scale">'+option('50','Performance (50%)',options.renderScale)+option('59','Balanced (59%)',options.renderScale)+option('67','Quality (67%)',options.renderScale)+option('77','Ultra Quality (77%)',options.renderScale)+option('100','100%',options.renderScale)+'</select></label>'+
      '<p class="native-muted" id="eh-native-shared-note" hidden role="status"></p>'+
      '<p class="native-muted" id="eh-native-restart-quality-note" hidden role="status" data-native-setting="graphics"></p>'+
      '<div id="eh-private-fg" hidden>'+
      '<label class="native-field" data-native-setting="graphics">'+tx('Frame generation')+'<select id="eh-fg-mode">'+option('off','Off',options.privateFsrFg??'off')+
        option('sdk-default-diagnostic-2x',"Experimental FSR FG 2× (SDK default camera scale)",options.privateFsrFg??'off')+'</select></label>'+
      '<label id="eh-fg-quality-row" class="native-field" data-native-setting="graphics" hidden>'+tx('Render scale')+'<select id="eh-fg-quality">'+
        option('performance','Performance (50%)',options.privateFgQuality??'performance')+option('balanced','Balanced (59%)',options.privateFgQuality??'performance')+
        option('quality','Quality (67%)',options.privateFgQuality??'performance')+'</select></label>'+
      '<label class="native-field" data-native-setting="display">'+tx('Display mode')+'<select id="eh-fg-display">'+option('preserve','Default',options.privateFgDisplay??privateFgDisplayPreference)+
        option('windowed','Windowed',options.privateFgDisplay??privateFgDisplayPreference)+option('borderless','Borderless',options.privateFgDisplay??privateFgDisplayPreference)+'</select></label>'+
      '<p class="native-muted">'+tx("FSR 3.1.6 can be intermittent. Camera scale 0 uses the SDK default, not a verified metric scale. Restart required. Choose Borderless for the tested startup extent, or Off to keep your existing display mode. This test has F10 only.")+'</p></div>'+
      '<div class="native-muted" id="eh-pending-draft" hidden role="status"><p id="eh-pending-draft-note"></p>'+
      '<div><button type="button" class="btn sm" id="eh-review-draft" hidden>'+tx('Review previous settings')+'</button> '+
      '<button type="button" class="btn sm" id="eh-discard-draft" hidden>'+tx('Discard and refresh')+'</button></div></div>'+
      '<div id="eh-product-candidate" data-native-setting="graphics" hidden>'+
      '<p id="eh-candidate-provider-note" class="native-muted" role="status"></p>'+
      '<p id="eh-candidate-extended-note" class="native-muted" hidden>'+tx("Ultra Quality uses 77% custom DLSS Quality scaling because the native Ultra Quality SDK mode was not supported by the tested driver. DLAA renders at native resolution. Restart required.")+'</p>'+
      '<label class="native-field">'+tx('Frame generation')+'<select id="eh-candidate-framegen">'+option('off','Off','off')+option('fsr3-sdk-default-2x','Experimental FSR FG 2× (SDK default camera scale)','off')+'</select></label>'+
      '<button type="button" class="btn primary" id="eh-candidate-validate">'+tx('Validate & Start Test')+'</button></div>'+
      '<p class="native-muted" id="eh-saved-settings"></p><details class="native-compatibility" data-native-setting="graphics"><summary>'+tx('Native feature compatibility')+'</summary><div id="eh-capabilities"></div></details></section>'+
    (showHeader?'':nativeTitleCatalogMarkup())+
    '<section class="lens native-card" data-native-card="data"><header><h2>'+tx('Native data')+'</h2><p>'+tx('Storage & preparation')+'</p></header>'+
      '<label for="eh-root">'+tx('Native data folder')+'</label><div class="native-path"><input id="eh-root" type="text" value="'+esc(options.root)+'" spellcheck="false">'+
      '<button class="btn" type="button" id="eh-browse">'+tx('Browse')+'</button></div><dl id="eh-storage"></dl>'+
      '<button class="btn" type="button" id="eh-refresh">'+tx('Refresh')+'</button>'+
      '<button class="btn" type="button" id="eh-prerequisites" data-tab="Runtimes" hidden>'+tx('Install Native prerequisites')+'</button>'+
      '<div id="eh-candidate-panel" hidden>'+
      '<label class="native-low-memory"><input id="eh-candidate-opt" type="checkbox">'+tx('Test local Native candidate')+'</label>'+
      '<button type="button" class="btn" id="eh-candidate-archive">'+tx('Import local candidate')+'</button>'+
      '<p class="native-muted">'+tx('Candidate test only. Local GPU validation runs before starting; this is not release approval.')+'</p></div>'+
      '<p class="native-prepared" id="eh-prepared" role="status"></p>'+
      '<p class="native-muted">'+tx('Native uses its own settings and isolated player data.')+'</p>'+
      '<button class="btn primary" type="button" id="eh-prepare" hidden>'+tx('Prepare native data')+'</button>'+
      '<button class="btn primary" type="button" id="eh-prewarm" hidden>'+tx('Prewarm shaders & pipelines (standard)')+'</button>'+
      '<button class="btn" type="button" id="eh-full-known" hidden>'+tx('Precompile all known shaders & pipelines')+'</button>'+
      '<p class="native-muted" id="eh-full-known-note" hidden role="status"></p>'+
      '<button class="btn primary" type="button" id="eh-update" hidden>'+tx('Update Native renderer')+'</button>'+
      '<button class="btn" type="button" id="eh-rollback" hidden>'+tx('Restore previous Native renderer')+'</button></section>'+
    '<section class="lens native-card" data-native-card="readiness"><header><h2>'+tx('Native readiness')+'</h2><p>'+tx('System check')+'</p></header>'+
      '<div id="eh-readiness" role="status"></div>'+
      '<label class="native-low-memory"><input id="eh-memory" type="checkbox"'+(options.allowLowMemorySmoke?' checked':'')+'>'+tx('Allow monitored low-memory preview')+'</label>'+
      '<p class="native-muted">'+tx('32 GB RAM recommended. Conversion uses one worker and requires approximately 190 GiB of additional disk space.')+'</p></section></div></section>'
}
export function mountRendererChoice():void{
  for(const nav of document.querySelectorAll<HTMLElement>('.renderer-choice.renderer-glass'))mountRendererNavigation(nav)
  for(const button of document.querySelectorAll<HTMLButtonElement>('.renderer-choice [data-renderer]')){
    button.onclick=()=>{
      if(button.getAttribute('aria-pressed')==='true'||busy())return
      const next = button.dataset.renderer==='native' ? 'native' : 'classic'
      rememberRendererSwitch(next==='native'?'classic':'native')
      selectRenderer(next)
      document.querySelector<HTMLButtonElement>('.renderer-choice [aria-pressed="true"]')?.focus({preventScroll:true})
    }
  }
}

function canEditNativeField(field:NativeConfigField):boolean{
  return nativeSelected()&&!busy()&&!pending&&statusKey===inputKey()&&normalNativeConfigFields(status).includes(field)&&
    (field==='display-mode'||!!nativeSettingsIdentity(status,options.root)&&nativeDraftState!=='conflict'&&nativeDraftState!=='unverified'&&
      (!status?.observedSettings||status.observedSettings.launcherRepresentable||!!configuredNativeProduct(status)||
        !!nativePendingDraft&&nativeDraftState==='active'&&['resolution','upscaler','renderScale'].some(key=>key in nativePendingDraft!.changes)))
}
function recordNativeAggregateEdit(op:NativeTitleAggregateEdit):void{
  if(!status||!canEditNativeField(op.kind)||!aggregateEditsOffered(status,[op]))return
  const prior=nativePendingDraft?.changes.nativeTitleAggregateEdits??[]
  // A later explicit edit of the same knob overwrites its former operation.
  // Keep the newer position relative to console/preset operations.
  const retained=op.kind==='title-knob'?prior.filter(e=>e.kind!=='title-knob'||e.value.key!==op.value.key):prior
  const edits=parseNativeAggregateEdits([...retained,op])
  if(!edits){setNotice(t('Apply pending graphics choices separately first.'),true);return}
  if(!recordNativeDraft({nativeTitleAggregateEdits:edits}))return
  options={...options,nativeTitleAggregateEdits:edits};nativeFieldEdits.add(op.kind);dirtySettings=true
  remember();void refreshNative()
}
function mountNativeSharedControls():void{
  const select=(id:string)=>document.getElementById(id) as HTMLSelectElement|null
  const display=select('eh-native-display'),present=select('eh-native-present'),texture=select('eh-native-texture'),fps=select('eh-native-fps')
  const consoleProfile=select('eh-native-console-profile'),preset=select('eh-native-graphics-preset')
  if(consoleProfile)consoleProfile.onchange=()=>{const value=consoleProfile.value as NativeConsoleProfile;if(NATIVE_CONSOLE_KEYS.includes(value))recordNativeAggregateEdit({kind:'console-profile',value})}
  if(preset)preset.onchange=()=>{const value=preset.value as NativeGraphicsPreset;if(NATIVE_PRESET_KEYS.includes(value))recordNativeAggregateEdit({kind:'graphics-preset',value})}
  const custom=document.getElementById('eh-native-fps-custom') as HTMLInputElement|null
  if(display)display.onchange=()=>{
    if(!canEditNativeField('display-mode')||(display.value!=='borderless'&&display.value!=='windowed'))return
    options={...options,nativeDisplayMode:display.value}
    if(display.value==='windowed'&&candidateSelection&&candidateSelection.frameGeneration!=='off'){
      // Windowed cannot keep FG owner. This explicit change is session-only.
      candidateSelection={...candidateSelection,frameGeneration:'off'}
      setNotice(t('Choose Borderless for experimental frame generation.'),true)
    }
    remember();void refreshNative()
  }
  if(present)present.onchange=()=>{
    if(!canEditNativeField('present-mode')||(present.value!=='tearing'&&present.value!=='vsync'))return
    if(!recordNativeDraft({nativePresentMode:present.value}))return
    options={...options,nativePresentMode:present.value};nativeFieldEdits.add('present-mode');dirtySettings=true
    remember();void refreshNative()
  }
  if(texture)texture.onchange=()=>{
    const level=Number(texture.value) as NativeTextureDetail
    if(!canEditNativeField('texture-detail')||!TEXTURE_LEVELS.includes(level))return
    if(!recordNativeDraft({nativeTextureDetail:level}))return
    options={...options,nativeTextureDetail:level};nativeFieldEdits.add('texture-detail');dirtySettings=true
    remember();void refreshNative()
  }
  if(fps)fps.onchange=()=>{
    if(!canEditNativeField('fps-cap'))return
    if(fps.value==='custom'){customFpsEditing=true;updateNativeSharedControls();custom?.focus();return}
    const cap=canonicalNativeFpsCap(fps.value)
    if(cap===undefined)return
    if(!recordNativeDraft({nativeFpsCap:cap}))return
    customFpsEditing=false;options={...options,nativeFpsCap:cap};nativeFieldEdits.add('fps-cap');dirtySettings=true
    remember();void refreshNative()
  }
  if(custom)custom.onchange=()=>{
    const existing=canonicalNativeFpsCap(options.nativeFpsCap)
    const wasCustom=existing!==undefined&&existing!=='auto'&&existing!=='uncapped'&&!NATIVE_FPS_PRESETS.includes(existing)
    if(!canEditNativeField('fps-cap')||(!customFpsEditing&&!wasCustom))return
    if(!custom.reportValidity())return
    const cap=canonicalNativeFpsCap(custom.value)
    if(cap===undefined||cap==='auto'||cap==='uncapped'){setNotice(t('Enter a valid number for {0}.',t('FPS cap')),true);return}
    if(!recordNativeDraft({nativeFpsCap:cap}))return
    customFpsEditing=false;options={...options,nativeFpsCap:cap};nativeFieldEdits.add('fps-cap');dirtySettings=true
    remember();void refreshNative()
  }
}
// Keep the existing normal controls visible while checks run or fail. A
// visible disabled row does not grant a capability: only the current backend
// field offer and exact revision can enable it or include it in a request.
function nativeSharedDisabledReason(field:NativeConfigField):string{
  if(canEditNativeField(field))return ''
  if(pending)return t('Checking native backend.')
  if(failed)return t('Native backend is unavailable in this build. Classic remains available.')
  if(!status)return t('Native backend has not been checked.')
  if(busy())return t('Changes apply on the next game launch.')
  if(nativeDraftState==='conflict'||nativeDraftState==='unverified')return t('Saved Native choices no longer match the current settings. Review or discard them before applying.')
  if(statusKey!==inputKey())return t('Checking native backend.')
  const blocker=status.blockers?.[0]
  return blocker?t('Unavailable')+' · '+blocker:t('Unavailable')
}
function updateNativeSharedControls():void{
  const fields=normalNativeConfigFields(status)
  if(status)sharedFieldView={root:options.root,fields,privateReview:!!status.privateMenuReview,observed:status.observedSettings??null,aggregate:status.nativeTitleAggregate??null}
  else if(!pending)sharedFieldView=null
  const last=pending&&sharedFieldView?.root===options.root?sharedFieldView:null
  // The private fixed-profile route has a different display/FG owner. Never
  // present ordinary controls in that verified route, even during a refresh.
  const show=!(status?.privateMenuReview||last?.privateReview||options.privateFsrFg==='sdk-default-diagnostic-2x')
  const aggregate=status?.nativeTitleAggregate??last?.aggregate
  const reasons=new Set<string>()
  const reasonFor=(field:NativeConfigField)=>show?nativeSharedDisabledReason(field):''
  for(const field of NATIVE_CONFIG_FIELDS.filter(f=>f!=='title-knob')){
    const rowShow=show&&(!(field==='console-profile'||field==='graphics-preset')||!!aggregate)
    const reason=rowShow?reasonFor(field):''
    if(reason)reasons.add(reason)
    for(const row of document.querySelectorAll<HTMLElement>('[data-native-config="'+field+'"]')){
      row.hidden=!rowShow;row.style.display=rowShow?'':'none'
      for(const input of row.querySelectorAll<HTMLInputElement|HTMLSelectElement>('select,input')){
        input.disabled=!rowShow||!!reason;input.title=reason
      }
    }
  }
  const nextNote=document.getElementById('eh-native-restart-quality-note')
  if(nextNote){
    const queued=status?.nativeRestartQuality
    const message=status?.nativeRestartQualityError??(queued?
      t('Queued for next Native start')+': '+nativeProductQualityLabel(queued.quality)+' · '+
      t(queued.valid?'Review on Play; the running quality has not changed.':queued.canRevalidate?'Saved settings changed; review the current revision on Play.':'Workspace or provider changed; discard and queue the quality again.'):'')
    nextNote.hidden=!message;nextNote.textContent=message
  }
  const note=document.getElementById('eh-native-shared-note')
  if(note){note.hidden=!show||!reasons.size;note.style.display=note.hidden?'none':'';note.textContent=[...reasons].join(' · ')}
  // Use the actual scoped readback even when the backend withholds writes.
  // Local preferences cannot stand in for an unknown saved INI value.
  const observed=status?.observedSettings??last?.observed
  const edited=(field:NativeConfigField)=>nativeDraftState==='active'&&nativeFieldEdits.has(field)
  const actualTexture=observed&&TEXTURE_LEVELS.includes(Number(observed.textureDetail) as NativeTextureDetail)&&String(Number(observed.textureDetail))===observed.textureDetail?observed.textureDetail:''
  const actualPresent=observed?.presentMode==='tearing'||observed?.presentMode==='vsync'?observed.presentMode:''
  const actualCap=canonicalNativeFpsCap(observed?.fpsCap)??''
  const value=(id:string,text:string)=>{const field=document.getElementById(id) as HTMLSelectElement|null;if(field)field.value=text}
  value('eh-native-display',options.nativeDisplayMode??'borderless')
  value('eh-native-present',edited('present-mode')?options.nativePresentMode??'':actualPresent)
  value('eh-native-texture',edited('texture-detail')?String(options.nativeTextureDetail??''):actualTexture)
  const snapshot=aggregate&&(pendingNativeAggregate()&&aggregate.preview?aggregate.preview:aggregate.saved)
  const requested=(kind:'console-profile'|'graphics-preset')=>{
    if(!pending||!pendingNativeAggregate())return undefined
    const last=nativePendingDraft?.changes.nativeTitleAggregateEdits?.filter(op=>op.kind===kind).slice(-1)[0]
    return last&&last.kind!=='title-knob'?last.value:undefined
  }
  const consoleValue=requested('console-profile')??(snapshot?snapshot.consoleProfile??'custom':'')
  const presetValue=requested('graphics-preset')??(snapshot?snapshot.graphicsPreset??'custom':'')
  const consoleSelect=document.getElementById('eh-native-console-profile') as HTMLSelectElement|null
  const presetSelect=document.getElementById('eh-native-graphics-preset') as HTMLSelectElement|null
  if(consoleSelect){for(const item of Array.from(consoleSelect.options)){item.disabled=!aggregate?.consoleProfiles.includes(item.value as NativeConsoleProfile);item.hidden=item.disabled&&item.value!=='custom'&&item.value!==consoleValue}consoleSelect.value=consoleValue}
  if(presetSelect){for(const item of Array.from(presetSelect.options))item.disabled=!NATIVE_PRESET_KEYS.includes(item.value as NativeGraphicsPreset);presetSelect.value=presetValue}
  updateNativeTitleCatalog(show,aggregate??null)
  const cap=edited('fps-cap')?options.nativeFpsCap??'':actualCap
  const customSelected=customFpsEditing||!!cap&&cap!=='auto'&&cap!=='uncapped'&&!NATIVE_FPS_PRESETS.includes(cap)
  value('eh-native-fps',customSelected?'custom':cap)
  const customRow=document.getElementById('eh-native-fps-custom-row')
  const custom=document.getElementById('eh-native-fps-custom') as HTMLInputElement|null
  const showCustom=show&&customSelected
  if(customRow){customRow.hidden=!showCustom;customRow.style.display=showCustom?'':'none'}
  if(custom){
    custom.disabled=!showCustom||!canEditNativeField('fps-cap');custom.title=reasonFor('fps-cap')
    if(document.activeElement!==custom&&!customFpsEditing)custom.value=customSelected?cap:''
    if(customFpsEditing&&!custom.value&&cap!=='auto'&&cap!=='uncapped')custom.value=cap
  }
}


// The exact Native title catalog is only on Main Graphics/Advanced. During a
// check, the prior root's readback is display-only; no unsupported values are
// injected and no separate graphics form or launcher profile is created.
function nativeTitleCatalogMarkup():string{
  return ['graphics','advanced'].map(section=>'<section class="lens native-card native-title-catalog" data-native-card="title-'+section+'"><header><h2>'+tx(section==='graphics'?'Title graphics':'Advanced title graphics')+'</h2><p>'+tx('Changes apply on the next game launch.')+'</p></header><p class="native-muted" id="eh-title-'+section+'-status" role="status"></p><div id="eh-title-'+section+'-rows"></div></section>').join('')
}
function titleCatalogChoiceLabel(choice:string,row?:NativeKnobRow):string{return row?.choices.find(c=>c.key===choice)?.label??choice}
function updateNativeTitleCatalog(show:boolean,view:NativeAggregateView|null):void{
  const snapshot=view&&(pendingNativeAggregate()&&view.preview?view.preview:view.saved)
  const all=view?.titleKnobs??[]
  for(const section of ['graphics','advanced'] as const){
    const panel=document.getElementById('eh-title-'+section+'-rows'),note=document.getElementById('eh-title-'+section+'-status')
    if(!panel||!note)continue
    const card=panel.closest<HTMLElement>('[data-native-card]');if(card)card.hidden=!show
    if(!show){panel.innerHTML='';delete panel.dataset.catalogSignature;continue}
    const rows=all.filter(row=>row.section===section)
    const reason=nativeSharedDisabledReason('title-knob')
    note.textContent=!rows.length?(reason||t('Unavailable')):reason
    note.hidden=!!rows.length&&!reason
    const signature=JSON.stringify(rows)
    if(panel.dataset.catalogSignature!==signature){
      const groups=new Map<string,NativeKnobRow[]>()
      for(const row of rows){const existing=groups.get(row.group)??[];existing.push(row);groups.set(row.group,existing)}
      panel.innerHTML=[...groups].map(([group,items],i)=>'<details class="native-title-group"'+(section==='graphics'&&i<2?' open':'')+'><summary>'+esc(t(group))+' <span class="native-title-count">'+items.length+'</span></summary>'+items.map(row=>'<label class="native-field native-title-row"><span>'+esc(t(row.label))+(row.about?'<small class="native-title-about">'+esc(t(row.about))+'</small>':'')+(row.risk?'<small class="native-title-risk">'+esc(t(row.risk))+'</small>':'')+(row.hardwareDependent?'<small class="native-title-risk">'+tx('Positive hardware-dependent values require verification.')+'</small>':'')+'</span><select data-native-title-key="'+esc(row.key)+'" aria-label="'+esc(t(row.label))+'"><option value="" disabled>'+tx('Unavailable')+'</option>'+row.choices.map(c=>'<option value="'+esc(c.key)+'"'+(c.writable?'':' disabled')+'>'+esc(t(c.label))+'</option>').join('')+'</select></label>').join('')+'</details>').join('')
      panel.dataset.catalogSignature=signature
    }
    for(const select of panel.querySelectorAll<HTMLSelectElement>('select[data-native-title-key]')){
      const row=rows.find(r=>r.key===select.dataset.nativeTitleKey)
      if(!row){select.disabled=true;continue}
      const last=pending&&pendingNativeAggregate()?nativePendingDraft?.changes.nativeTitleAggregateEdits?.at(-1):undefined
      const requested=last?.kind==='title-knob'&&last.value.key===row.key?last.value.choice:undefined
      const value=requested??snapshot?.titleValues?.[row.key]??''
      select.value=row.choices.some(c=>c.key===value)?value:''
      select.disabled=!!reason||!row.choices.some(c=>c.writable)
      select.title=reason||row.risk||row.about||''
      select.onchange=()=>{
        const choice=select.value
        if(!row.choices.some(c=>c.key===choice&&c.writable)||!canEditNativeField('title-knob'))return
        recordNativeAggregateEdit({kind:'title-knob',value:{key:row.key,choice}})
      }
    }
  }
}


const NATIVE_DRAFT_FIELD_LABELS:Record<keyof NativeDraftChanges,string>={
  resolution:'Resolution',upscaler:'Upscaling',renderScale:'Render scale',nativeTextureDetail:'Texture detail',
  nativePresentMode:'VSync',nativeFpsCap:'FPS cap',nativeTitleAggregateEdits:'Title graphics',
}
function nativeAggregateLabel(value:NativeConsoleProfile|NativeGraphicsPreset|null):string{
  return value===null?t('Custom'):value==='series-s'?'Xbox Series S':value==='series-x'?'Xbox Series X':value==='ps5'?'PS5':value==='ps5-pro'?'PS5 Pro':value==='title'?t('Default'):value==='low'?t('Low'):value==='medium'?t('Medium'):value==='high'?t('High'):t('Ultra')
}
function nativeDraftValue(key:keyof NativeDraftChanges,value:unknown):string{
  if(value===undefined||value===null)return t('Default')
  if(key==='nativeTitleAggregateEdits')return (parseNativeAggregateEdits(value)??[]).map(op=>{
    if(op.kind==='title-knob'){
      const row=status?.nativeTitleAggregate?.titleKnobs?.find(r=>r.key===op.value.key)
      return (row?t(row.label):op.value.key)+': '+t(titleCatalogChoiceLabel(op.value.choice,row))
    }
    return (op.kind==='console-profile'?t('Console profile'):t('Graphics preset'))+': '+nativeAggregateLabel(op.value)
  }).join(' → ')
  if(key==='nativePresentMode')return t(value==='vsync'?'On':'Off')
  if(key==='nativeFpsCap')return value==='auto'?t('Auto'):value==='uncapped'?t('Unlimited'):String(value)
  if(key==='nativeTextureDetail'||key==='renderScale')return String(value)+'%'
  if(key==='upscaler')return value==='fsr4'?'AMD FSR 4':value==='rockstar'?t('Game upscaler'):t('Native resolution')
  return String(value)
}
function mountNativeDraftControls():void{
  const review=document.getElementById('eh-review-draft') as HTMLButtonElement|null
  const discard=document.getElementById('eh-discard-draft') as HTMLButtonElement|null
  if(review)review.onclick=async()=>{
    const draft=nativePendingDraft,checked=status
    if(!draft||!checked||nativeDraftState!=='conflict'||busy()||pending||statusKey!==inputKey()||
      !nativeDraftMatches(draft,checked,options.root,false))return
    const candidate=nativeDraftCandidate(draft,checked,options),id=nativeSettingsIdentity(checked,options.root)
    if(!candidate||!id)return
    const list=Object.keys(draft.changes).map(k=>{
      const key=k as keyof NativeDraftChanges
      if(key==='nativeTitleAggregateEdits'){
        const saved=checked.nativeTitleAggregate?.saved
        const old=saved?t('Console profile')+': '+nativeAggregateLabel(saved.consoleProfile)+' · '+t('Graphics preset')+': '+nativeAggregateLabel(saved.graphicsPreset):t('Unavailable')
        const detail=(draft.changes.nativeTitleAggregateEdits??[]).filter((op):op is Extract<NativeTitleAggregateEdit,{kind:'title-knob'}>=>op.kind==='title-knob').map(op=>{
          const row=checked.nativeTitleAggregate?.titleKnobs?.find(r=>r.key===op.value.key)
          const before=saved?.titleValues?.[op.value.key]
          return (row?t(row.label):op.value.key)+': '+(before?t(titleCatalogChoiceLabel(before,row)):t('Unavailable'))
        }).join(' · ')
        return '<li>'+esc([old,detail].filter(Boolean).join(' · '))+' → '+esc(nativeDraftValue(key,draft.changes[key]))+'</li>'
      }
      const product=configuredNativeProduct(checked)
      const old=product&&key==='upscaler'?'NVIDIA DLSS Super Resolution':
        nativeDraftValue(key,product&&key==='renderScale'?product.renderScale:product&&key==='resolution'?product.resolution:options[key])
      return '<li>'+tx(NATIVE_DRAFT_FIELD_LABELS[key])+': '+esc(old)+' → '+esc(nativeDraftValue(key,draft.changes[key]))+'</li>'
    }).join('')
    if(!await confirmAction(t('Review previous settings'),'<ul>'+list+'</ul><p>'+tx('Changes apply on the next game launch.')+'</p>',t('Apply anyway')))return
    if(busy()||pending||status!==checked||statusKey!==inputKey()||nativePendingDraft!==draft||nativeDraftState!=='conflict')return
    nativePendingDraft={...draft,...id};applyNativeDraftCandidate(nativePendingDraft,candidate)
    remember();void refreshNative()
  }
  if(discard)discard.onclick=async()=>{
    const draft=nativePendingDraft,checked=status
    if(!draft||busy()||pending)return
    if(!await confirmAction(t('Discard and refresh'),'<p>'+tx('Refresh will reload the saved profile.')+'</p>',t('Discard and refresh')))return
    if(busy()||pending||status!==checked||nativePendingDraft!==draft)return
    nativePendingDraft=null;nativeDraftState='none';dirtySettings=false;nativeFieldEdits.clear();customFpsEditing=false;delete options.nativeTitleAggregateEdits
    remember();void refreshNative()
  }
}
function updateNativeDraftControls():void{
  const panel=document.getElementById('eh-pending-draft'),note=document.getElementById('eh-pending-draft-note')
  const review=document.getElementById('eh-review-draft') as HTMLButtonElement|null
  const discard=document.getElementById('eh-discard-draft') as HTMLButtonElement|null
  if(!panel||!note||!review||!discard)return
  const draft=nativePendingDraft
  panel.hidden=!draft;panel.style.display=draft?'':'none'
  if(!draft)return
  const conflict=nativeDraftState==='conflict'
  const reviewable=conflict&&!!status&&nativeDraftMatches(draft,status,options.root,false)&&!!nativeDraftCandidate(draft,status,options)
  if(conflict)note.textContent=reviewable?t('Saved Native choices no longer match the current settings. Review or discard them before applying.'):
    t('Saved Native choices cannot be verified for this runtime. Switch back or discard the draft.')
  else if(nativeDraftState==='active')note.textContent=nativeDraftPersisted?t('Saved. Changes apply on the next game launch.'):
    t('Save failed')+' · '+t('Graphics choices will be applied on the next Native start.')
  else note.textContent=t('Checking native backend.')
  review.hidden=!reviewable;review.disabled=!reviewable||busy()||pending
  discard.hidden=false;discard.disabled=busy()||pending
}

function mountNativeCandidateControls():void{
  const opt=document.getElementById('eh-candidate-opt') as HTMLInputElement|null
  const archive=document.getElementById('eh-candidate-archive') as HTMLButtonElement|null
  const fg=document.getElementById('eh-candidate-framegen') as HTMLSelectElement|null
  const validate=document.getElementById('eh-candidate-validate') as HTMLButtonElement|null
  if(opt)opt.onchange=()=>{
    if(busy()||pending||(!candidateTest&&(!status?.nativeCandidateTestAvailable||status.privateMenuReview||dirtySettings||nativePendingDraft))){opt.checked=candidateTest;return}
    if(opt.checked&&!candidateTest){candidateBase={...options};clearDlssIntent();queuedRestartSelection=null;candidateTest=true;candidateArchive=null}
    else if(!opt.checked)endCandidateTest()
    void refreshNative(dlssRequested);views.updateChrome()
  }
  if(archive)archive.onclick=async()=>{
    if(!candidateTest||busy()||pending||!status?.nativeCandidateTestAvailable||!updateReadyStatus(status)||dirtySettings)return
    const fingerprint=readinessFingerprint();if(!fingerprint)return
    const selected=await open({directory:false,multiple:false,filters:[{name:'Zip',extensions:['zip']}]})
    if(typeof selected!=='string'||!selected||busy()||readinessFingerprint()!==fingerprint)return
    candidateArchive=selected
    // The path is sent only to an explicit Update/import; ordinary status
    // checks do not hash arbitrary archives. The backend validates exact pin.
    statusKey=inputKey()
    void nativeStart?.('update')
  }
  if(fg)fg.onchange=()=>{
    if(!candidateSelection||!candidateProfileIdentity(status)||busy()||pending||statusKey!==inputKey()||!validCandidateSelection(status))return
    const profile=currentCandidateProfiles(status).find(p=>p.quality===candidateSelection!.quality&&p.resolution===candidateSelection!.resolution)
    if(!profile)return
    const mode:NativeProductFg=fg.value==='off'?defaultCandidateFg(profile,options.nativeDisplayMode):
      fg.value==='fsr3-sdk-default-2x'?'fsr3-sdk-default-2x':'off'
    if(fg.value!=='off'&&fg.value!=='fsr3-sdk-default-2x'||!profile.frameGenerationModes.includes(mode))return
    if(mode!=='off'&&options.nativeDisplayMode==='windowed'){setNotice(t('Choose Borderless for experimental frame generation.'),true);return}
    candidateSelection={...candidateSelection,frameGeneration:mode};void refreshNative();views.updateChrome()
  }
  if(validate)validate.onclick=()=>{if(candidateTest&&nativeReady())void nativeStart?.('play')}
}
function updateNativeCandidateControls():void{
  const panel=document.getElementById('eh-candidate-panel'),product=document.getElementById('eh-product-candidate')
  const opt=document.getElementById('eh-candidate-opt') as HTMLInputElement|null
  const archive=document.getElementById('eh-candidate-archive') as HTMLButtonElement|null
  const fg=document.getElementById('eh-candidate-framegen') as HTMLSelectElement|null
  const validate=document.getElementById('eh-candidate-validate') as HTMLButtonElement|null
  const providerNote=document.getElementById('eh-candidate-provider-note')
  const available=!!status?.nativeCandidateTestAvailable&&!status.privateMenuReview
  const scope=candidateTest&&!!status?.nativeCandidateTestScope&&!status.privateMenuReview
  const productScope=!!candidateProfileIdentity(status)
  const blocked=busy()||pending||statusKey!==inputKey()
  if(panel)panel.hidden=!(available||candidateTest)
  if(opt){opt.checked=candidateTest;opt.disabled=busy()||pending||(!candidateTest&&(blocked||!available||dirtySettings||!!nativePendingDraft))}
  if(archive){archive.hidden=!candidateTest;archive.disabled=blocked||!available||!updateReadyStatus(status)||dirtySettings;archive.title=candidateArchive??''}
  const requested=dlssPickerValue(status)==='dlss-sr'
  if(product)product.hidden=!requested||!!status?.privateMenuReview
  const profiles=currentCandidateProfiles(status)
  const selected=profiles.find(p=>p.quality===candidateSelection?.quality&&p.resolution===candidateSelection?.resolution)
  const extendedNote=document.getElementById('eh-candidate-extended-note')
  if(extendedNote)extendedNote.hidden=!scope||!profiles.some(p=>extendedNativeProductQuality(p.quality)&&p.frameGenerationModes.includes('off'))
  if(fg){
    const standby=!!selected?.frameGenerationModes.includes('fsr3-sdk-default-2x-ready-off')&&options.nativeDisplayMode!=='windowed'
    for(const choice of Array.from(fg.options)){
      choice.disabled=!selected?.frameGenerationModes.includes(choice.value as NativeProductFg)||choice.value!=='off'&&options.nativeDisplayMode==='windowed'
      choice.hidden=choice.disabled
    }
    if(!pending)fg.value=candidateSelection?.frameGeneration==='fsr3-sdk-default-2x'?'fsr3-sdk-default-2x':'off'
    fg.disabled=blocked||!productScope||!selected||!validCandidateSelection(status)
    fg.title=t(standby?'Off keeps verified frame generation ready for in-game toggling and uses extra memory.':
      'Frame generation cannot be made ready on this configuration. Off uses no frame-generation resources; enabling requires restarting.')
  }
  if(providerNote)providerNote.textContent=pending?t('Checking native backend.'):
    [candidateInspectionText||t(candidateTest?'Candidate test only. Local GPU validation runs before starting; this is not release approval.':'Local GPU validation runs before starting.'),
      requested&&!productScope?t(candidateTest?'Test local Native candidate':'Unavailable'):requested&&!profiles.length?t('Unavailable'):''].filter(Boolean).join(' · ')
  if(validate){validate.hidden=!scope;validate.disabled=blocked||!scope||!nativeReady()}
}
export function mountNativeHome():void{
  if(!chosen)return
  const root=document.getElementById('eh-root') as HTMLInputElement|null
  if(!root)return
  mountNativeSharedControls();mountNativeDraftControls();mountNativeCandidateControls()
  const res=document.getElementById('eh-resolution') as HTMLSelectElement,up=document.getElementById('eh-upscaler') as HTMLSelectElement,
    scale=document.getElementById('eh-scale') as HTMLSelectElement, low=document.getElementById('eh-memory') as HTMLInputElement
  const changeGraphics=()=>{
    if(busy()||pending||!status?.packageVerified||statusKey!==inputKey()||status.privateMenuReview||options.privateFsrFg==='sdk-default-diagnostic-2x'||nativeDraftState==='conflict'||nativeDraftState==='unverified'||candidateSelection||dlssRequested)return
    // Only ordinary stock choices reach the legacy upscaler enum.
    // A deliberate stock choice can leave the exact configured product.
    const leavingProduct=!!showConfiguredNativeProduct(status)
    if(up.value!=='fsr4'&&up.value!=='rockstar'&&up.value!=='native')return
    const next:EngineHookOptions={...options,resolution:res.value as EngineHookOptions['resolution'],
      upscaler:up.value as EngineHookOptions['upscaler'],
      renderScale:up.value==='rockstar'?67:up.value==='native'?100:Number(scale.value) as EngineHookOptions['renderScale']}
    const changes:NativeDraftChanges={}
    if(leavingProduct||next.resolution!==options.resolution)changes.resolution=next.resolution
    if(leavingProduct||next.upscaler!==options.upscaler)changes.upscaler=next.upscaler
    if(leavingProduct||next.renderScale!==options.renderScale)changes.renderScale=next.renderScale
    if(!Object.keys(changes).length||!recordNativeDraft(changes))return
    dirtySettings=true;options=next
    scale.value=String(options.renderScale);scale.disabled=up.value!=='fsr4';remember();void refreshNative()
  }
  const changeUpscaler=()=>{
    if(busy()||pending){up.value=dlssPickerValue(status);return}
    const current=!!status?.packageVerified&&statusKey===inputKey()&&!status.privateMenuReview&&options.privateFsrFg!=='sdk-default-diagnostic-2x'&&nativeDraftState!=='conflict'&&nativeDraftState!=='unverified'
    if(up.value==='dlss-sr'){
      if(!requestDlssInspection())up.value=dlssPickerValue(status)
      return
    }
    if(up.value!=='fsr4'&&up.value!=='rockstar'&&up.value!=='native'){up.value=dlssPickerValue(status);return}
    if(!dlssRequested&&!candidateSelection){changeGraphics();return}
    // Cancel an unsaved DLSS intent/typed selection even if inspection refused.
    // A real change to the saved stock profile still needs its current revision.
    if(!current){clearDlssIntent();void refreshNative();views.updateChrome();return}
    const leavingProduct=!!showConfiguredNativeProduct(status),value=up.value
    const next:EngineHookOptions={...options,upscaler:value,renderScale:value==='rockstar'?67:value==='native'?100:options.renderScale}
    const changes:NativeDraftChanges={}
    if(leavingProduct||next.resolution!==options.resolution)changes.resolution=next.resolution
    if(leavingProduct||next.upscaler!==options.upscaler)changes.upscaler=next.upscaler
    if(leavingProduct||next.renderScale!==options.renderScale)changes.renderScale=next.renderScale
    if(Object.keys(changes).length&&!recordNativeDraft(changes)){up.value=dlssPickerValue(status);return}
    clearDlssIntent()
    if(Object.keys(changes).length){options=next;dirtySettings=true}
    res.value=options.resolution;scale.value=String(options.renderScale);scale.disabled=options.upscaler!=='fsr4'
    remember();void refreshNative();views.updateChrome()
  }
  root.onchange=()=>{
    if(busy()||candidateTest){root.value=options.root;return}
    const next=root.value.trim()
    if(next!==options.root){clearDlssIntent();options={...DEFAULT,root:next};dirtySettings=false;nativeFieldEdits.clear();if(nativePendingDraft)nativeDraftState='unverified';customFpsEditing=false;sharedFieldView=null;low.checked=false;res.value=options.resolution;up.value=options.upscaler;scale.value=String(options.renderScale)}
    remember();void refreshNative()
  }
  low.onchange=()=>{if(busy())return;options={...options,allowLowMemorySmoke:low.checked};void refreshNative()}
  const changeResolution=async()=>{
    if(dlssPickerValue(status)!=='dlss-sr'){changeGraphics();return}
    const wanted=res.value as EngineHookOptions['resolution']
    const currentResolution=productResolution(status),q=productRenderScaleValue(status);res.value=currentResolution
    if(wanted===currentResolution||busy()||pending||!status?.packageVerified||statusKey!==inputKey()||
      nativeDraftState==='conflict'||nativeDraftState==='unverified')return
    if(q&&nativeResolution(wanted)&&stageCandidateQuality(status,q,wanted)){dlssRequested=true;remember();void refreshNative();views.updateChrome();return}
    const before=readinessFingerprint(),wasCandidate=candidateTest
    if(!await confirmAction(t('Change resolution'),'<p>'+
      tx('This verified DLSS profile does not offer the selected output. To use another resolution now, switch to the stock upscaler. This does not change any saved settings until Play.')+'</p>'+
      (wasCandidate?'<p>'+tx('This leaves the isolated candidate test.')+'</p>':''),t('Use stock upscaler')))return
    if(busy()||pending||readinessFingerprint()!==before)return
    if(wasCandidate){
      endCandidateTest();remember();void refreshNative();views.renderPane()
      setNotice(t('Candidate test ended. Select the resolution and stock upscaler in ordinary Native settings.'))
      return
    }
    const changes:NativeDraftChanges={resolution:wanted,upscaler:'fsr4',renderScale:50}
    if(!recordNativeDraft(changes))return
    clearDlssIntent();options={...options,resolution:wanted,upscaler:'fsr4',renderScale:50};dirtySettings=true
    res.value=wanted;up.value='fsr4';scale.value='50';remember();void refreshNative();views.updateChrome()
  }
  res.onchange=changeResolution;up.onchange=changeUpscaler
  scale.onchange=()=>{
    if(dlssPickerValue(status)!=='dlss-sr'){changeGraphics();return}
    if(busy()||pending||statusKey!==inputKey()||!nativeRenderScaleAvailable(status,true)||
      !stageCandidateQuality(status,scale.value as NativeProductQuality)){syncNativeRenderScale(scale,status);return}
    dlssRequested=true;void refreshNative();views.updateChrome()
  }
  const privateFg=document.getElementById('eh-fg-mode') as HTMLSelectElement|null
  const privateDisplay=document.getElementById('eh-fg-display') as HTMLSelectElement|null
  const privateQuality=document.getElementById('eh-fg-quality') as HTMLSelectElement|null
  if(privateFg)privateFg.onchange=()=>{
    if(busy()||pending||!status?.privateMenuReview)return
    if(privateFg.value==='off'){
      // Off is the exact existing menu profile; never override its mode.
      delete options.privateFsrFg;delete options.privateFgDisplay;delete options.privateFgQuality
    }else if(privateFg.value==='sdk-default-diagnostic-2x'&&status.privateFsrFgReviewAvailable&&!!status.privateFsrFgQualityProfiles?.length){
      options={...options,privateFsrFg:'sdk-default-diagnostic-2x',privateFgDisplay:privateFgDisplayPreference,privateFgQuality:privateFgQualityPreference}
    }else return
    if(privateDisplay)privateDisplay.value=options.privateFgDisplay??privateFgDisplayPreference
    if(privateQuality)privateQuality.value=options.privateFgQuality??privateFgQualityPreference
    void refreshNative();views.updateChrome()
  }
  if(privateQuality)privateQuality.onchange=()=>{
    if(busy()||pending||!status?.privateMenuReview||!status.privateFsrFgReviewAvailable||options.privateFsrFg!=='sdk-default-diagnostic-2x')return
    const value=privateQuality.value as PrivateFgQuality
    if(!status.privateFsrFgQualityProfiles?.some(x=>x.quality===value))return
    // Explicit next-start choice, not a live resize or ordinary settings write.
    privateFgQualityPreference=value;options={...options,privateFgQuality:value}
    remember();void refreshNative();views.updateChrome()
  }
  if(privateDisplay)privateDisplay.onchange=()=>{
    if(busy()||pending||!status?.privateMenuReview||options.privateFsrFg!=='sdk-default-diagnostic-2x')return
    const value=privateDisplay.value
    if(value!=='preserve'&&value!=='windowed'&&value!=='borderless')return
    privateFgDisplayPreference=value
    options={...options,privateFgDisplay:value}
    remember();void refreshNative();views.updateChrome()
  }
  document.getElementById('eh-browse')!.onclick=async()=>{
    if(busy())return
    try{
      const folder=await open({directory:true,multiple:false,defaultPath:root.value||undefined})
      if(typeof folder==='string'&&root.isConnected&&!busy()){
        root.value=folder
        root.dispatchEvent(new Event('change'))
      }
    }catch(error){setNotice(String(error),true)}
  }
  document.getElementById('eh-refresh')!.onclick=()=>void refreshNative(dlssRequested)
  document.getElementById('eh-prepare')!.onclick=()=>void nativeStart?.('prepare')
  document.getElementById('eh-prewarm')!.onclick=()=>void nativeStart?.('prewarm')
  document.getElementById('eh-full-known')!.onclick=()=>void nativeStart?.('full-known')
  document.getElementById('eh-update')!.onclick=()=>void nativeStart?.('update')
  document.getElementById('eh-rollback')!.onclick=async()=>{
    const fingerprint=readinessFingerprint()
    if(!fingerprint||busy()||!status?.nativeRollbackAvailable)return
    if(!await confirmAction(t('Restore previous Native renderer'),'<p>'+tx('Restore the previous verified renderer. Converted data, saves and settings are kept.')+'</p>',t('Restore')))return
    if(busy()||readinessFingerprint()!==fingerprint||!status?.nativeRollbackAvailable){ensureNativeStatus();return}
    state.starting=true;views.updateChrome()
    try{await invoke<void>('rollback_enginehook',{config:state.config,options:{...nativeBackendOptions(options,status),applySettings:false}});setNotice(t('Previous Native renderer restored'),false)}
    catch(error){setNotice(String(error),true)}
    finally{state.starting=false;await refreshNative();views.updateChrome()}
  }
  syncNativeRenderScale(scale,status)
  ensureNativeStatus();updateNativeCard()
}
export function updateNativeCard():void{
  for(const button of document.querySelectorAll<HTMLButtonElement>('[data-renderer]'))button.disabled=busy()
  if(!chosen)return
  const board=document.getElementById('eh-readiness'), caps=document.getElementById('eh-capabilities')
  if(!board||!caps)return
  updateNativeSharedControls();updateNativeDraftControls();updateNativeCandidateControls()
  const prepare=document.getElementById('eh-prepare') as HTMLButtonElement
  const prepared=document.getElementById('eh-prepared')!
  const storage=document.getElementById('eh-storage')!
  const isBusy=busy()||pending
  const privateReview=!!status?.privateMenuReview
  const prerequisites=document.getElementById('eh-prerequisites') as HTMLButtonElement|null
  if(prerequisites){prerequisites.hidden=!nativeBaseSetupAllowed()||!!status?.packageVerified;prerequisites.disabled=isBusy}
  const fgRequested=options.privateFsrFg==='sdk-default-diagnostic-2x'
  const fgAvailable=privateReview&&!!status?.privateFsrFgReviewAvailable&&!!status.privateFsrFgQualityProfiles?.length
  const upscaler=document.getElementById('eh-upscaler') as HTMLSelectElement|null
  const product=showConfiguredNativeProduct(status)
  for(const choice of Array.from(upscaler?.options??[])){
    if(choice.value==='dlss-sr'){
      // Visible before inspection on normal Native. The private route keeps
      // its own fixed DLSS label and never receives this synthetic value.
      choice.hidden=privateReview
      choice.disabled=privateReview||busy()||pending
      continue
    }
    choice.textContent=privateFgUpscalerLabel(choice.value,options.upscaler,privateReview)
  }
  if(upscaler)upscaler.value=dlssPickerValue(status)
  const fgPanel=document.getElementById('eh-private-fg')
  const fgMode=document.getElementById('eh-fg-mode') as HTMLSelectElement|null
  const fgDisplay=document.getElementById('eh-fg-display') as HTMLSelectElement|null
  if(fgPanel)fgPanel.hidden=!(fgAvailable||fgRequested)
  if(fgMode){fgMode.value=options.privateFsrFg??'off';fgMode.disabled=isBusy||(!fgAvailable&&!fgRequested)}
  if(fgDisplay){fgDisplay.value=options.privateFgDisplay??privateFgDisplayPreference;fgDisplay.disabled=isBusy||!fgRequested||!fgAvailable}
  const ordinaryScaleRow=document.getElementById('eh-ordinary-scale-row')
  const qualityRow=document.getElementById('eh-fg-quality-row')
  const fgQuality=document.getElementById('eh-fg-quality') as HTMLSelectElement|null
  const resolution=document.getElementById('eh-resolution') as HTMLSelectElement|null
  const ordinaryScale=document.getElementById('eh-scale') as HTMLSelectElement|null
  // Explicit display as well as hidden avoids author display rules exposing two scale rows.
  const dlssVisible=!privateReview&&dlssPickerValue(status)==='dlss-sr'
  if(ordinaryScaleRow){ordinaryScaleRow.hidden=fgRequested;if(ordinaryScaleRow.style)ordinaryScaleRow.style.display=fgRequested?'none':''}
  if(qualityRow){qualityRow.hidden=!fgRequested;if(qualityRow.style)qualityRow.style.display=fgRequested?'':'none'}
  if(resolution&&!pending){
    resolution.value=(privateReview||fgRequested)?'1440p':dlssVisible?productResolution(status):options.resolution
    // Keep output choices selectable; the handler checks exact profiles before staging.
  }
  // The independently verified private Off route is still Performance-only.
  // Show its real profile, not the unrelated persisted ordinary AMD settings.
  if(ordinaryScale&&!fgRequested)syncNativeRenderScale(ordinaryScale,status)
  if(fgQuality){
    fgQuality.value=options.privateFgQuality??privateFgQualityPreference
    fgQuality.disabled=isBusy||!fgRequested||!fgAvailable
    const profiles=fgAvailable?status?.privateFsrFgQualityProfiles??[]:[]
    for(const choice of Array.from(fgQuality.options??[])){
      const profile=profiles.find(x=>x.quality===choice.value)
      const label=choice.value==='performance'?t('Performance (50%)'):choice.value==='balanced'?t('Balanced (59%)'):t('Quality (67%)')
      choice.disabled=!profile;choice.hidden=!profile&&choice.value!==fgQuality.value
      choice.textContent=profile?label+' · '+profile.renderWidth+' × '+profile.renderHeight:label+' · '+t('Unavailable')
    }
  }
  prepare.disabled=isBusy||!status?.canPrepare||productBlocksStockAction('prepare',status)
  prepare.hidden=!status?.canPrepare||!!status?.prepared
  const prewarm=document.getElementById('eh-prewarm') as HTMLButtonElement
  prewarm.hidden=!status?.prepared
  prewarm.disabled=isBusy||!readinessFingerprint()||!actionReady('prewarm')
  const fullKnown=document.getElementById('eh-full-known') as HTMLButtonElement
  const fullNote=document.getElementById('eh-full-known-note')!
  // Missing capability is false, including responses from an older backend.
  // While status is stale/refreshing, no control can use a cached approval.
  const fullOffered=!pending&&statusKey===inputKey()&&!!status?.prepared&&!!status?.nativeFullKnownAvailable
  fullKnown.hidden=!fullOffered
  fullKnown.disabled=isBusy||!nativeFullKnownReady()
  fullNote.hidden=!fullOffered
  fullNote.textContent=fullOffered?t(dirtySettings?'Apply pending graphics choices separately first.':
    'Optional comprehensive known-shader and pipeline pass. Verifies existing converted data without rebuilding it; future dynamic combinations may still compile.'):''
  const update=document.getElementById('eh-update') as HTMLButtonElement
  const rollback=document.getElementById('eh-rollback') as HTMLButtonElement
  const current=!!readinessFingerprint()
  update.hidden=candidateTest||!current||!status?.nativeUpdateAvailable
  update.disabled=!current||isBusy||dirtySettings||!updateReadyStatus(status)
  rollback.hidden=!current||!status?.nativeRollbackAvailable
  rollback.disabled=!current||isBusy
  for(const id of ['eh-root','eh-resolution','eh-upscaler','eh-scale','eh-memory','eh-refresh','eh-browse']){
    const el=document.getElementById(id) as HTMLInputElement|HTMLSelectElement|HTMLButtonElement|null
    if(el)el.disabled=busy()||(candidateTest&&(id==='eh-root'||id==='eh-browse'))||((privateReview||fgRequested)&&id!=='eh-refresh')||(id==='eh-scale'&&!nativeRenderScaleAvailable(status,dlssVisible))||
      (['eh-resolution','eh-upscaler','eh-scale'].includes(id)&&(pending||!status?.packageVerified||statusKey!==inputKey()||nativeDraftState==='conflict'||nativeDraftState==='unverified')&&!(id==='eh-upscaler'&&!pending&&!privateReview&&(dlssRequested||candidateSelection)))
  }
  if(pending){board.textContent=t('Checking native backend.');prepared.textContent='';return}
  if(failed){board.textContent=t('Native backend is unavailable in this build. Classic remains available.');caps.textContent='';storage.textContent='';prepared.textContent='';return}
  if(!status){board.textContent=t('Native backend has not been checked.');return}
  const s=status
  const note=document.getElementById('eh-saved-settings')
  if(note)note.textContent=dirtySettings&&!nativePendingDraft?t('Graphics choices will be applied on the next Native start.'):
    s.observedSettings?t('Saved Native settings')+': '+observedLabel(s.observedSettings,configuredNativeProduct(s)):''
  storage.innerHTML='<dt>'+tx('Free disk space')+'</dt><dd>'+gb(s.freeDiskBytes)+'</dd><dt>'+tx('Conversion required')+'</dt><dd>'+gb(s.requiredConversionBytes)+'</dd>'
  prepared.textContent=privateReview?(s.packageVersion??t('Native runtime')):t(s.prepared?'Native data prepared':'Native data not prepared')
  prepared.dataset.ready=String(s.prepared)
  board.innerHTML='<dl><dt>'+tx('Package')+'</dt><dd>'+esc(s.packageVersion??t('Unavailable'))+(s.packageVerified?' ✓':'')+'</dd><dt>RAM</dt><dd>'+gb(s.freeRamBytes)+' / '+gb(s.systemRamBytes)+'</dd>'+
    '<dt>GPU</dt><dd>'+esc(s.gpuName??t('Unknown'))+'</dd><dt>VRAM</dt><dd>'+gb(s.vramBytes)+'</dd></dl>'+
    (s.blockers.length?'<ul class="native-blockers">'+s.blockers.map(m=>'<li>'+esc(m)+'</li>').join('')+'</ul>':'')+
    (s.warnings.length?'<ul class="native-warnings">'+s.warnings.map(m=>'<li>'+esc(m)+'</li>').join('')+'</ul>':'')
  caps.innerHTML=s.capabilities.map(c=>'<div class="native-cap"><strong>'+esc(c.feature)+'</strong><span>'+esc(c.status)+'</span><small>'+esc(c.detail)+'</small></div>').join('')
}
type RestartQualityDecision='apply'|'revalidate'|'discard'
function chooseRestartQuality(queued:NonNullable<EngineHookStatus['nativeRestartQuality']>,canApply:boolean,
    targetFg:NativeProductFg,fgUnavailable:boolean):Promise<RestartQualityDecision|null>{
  const dialog=document.createElement('dialog')
  dialog.className='save-confirm'
  dialog.setAttribute('aria-labelledby','restart-quality-heading')
  dialog.setAttribute('aria-describedby','restart-quality-body')
  dialog.innerHTML=`<h2 id="restart-quality-heading">${esc(t('Queued Native DLSS quality'))}: ${esc(nativeProductQualityLabel(queued.quality))}</h2>
    <div id="restart-quality-body"><p>${esc(t(canApply?(queued.valid?'The in-game menu requested this quality for the next start.':'Saved settings changed after the in-game request. Apply against the currently reviewed revision instead, without modifying any other settings.')+' '+t('The launcher will validate the exact licensed provider and GPU mode before changing saved quality. Other saved settings stay unchanged.'):'The request belongs to a different workspace/provider or you have other pending graphics edits. Discard it and queue a fresh choice after these edits, or go back and keep it.'))}</p>
    ${canApply?'<p>'+esc(t(fgUnavailable?'The currently selected Frame Generation mode is unavailable for this target or display mode. Apply only if you accept starting with FG Off; otherwise go back.':targetFg==='off'?'Frame Generation: Off.':targetFg==='fsr3-sdk-default-2x-ready-off'?'Frame Generation remains Off; the supported ready context can be enabled in game.':'The currently selected supported Frame Generation mode will be kept and revalidated.'))+'</p>':''}
    ${queued.quality==='quality-custom-77'?'<p>'+esc(t('Ultra Quality uses custom 77% DLSS Quality; not a separate NVIDIA preset.'))+'</p>':''}</div>
    <form method="dialog" class="version-actions">
      <button class="btn sm" value="cancel" autofocus>${esc(t('Back'))}</button>
      <button class="btn sm" value="discard">${esc(t('Discard request & play'))}</button>
      ${canApply?'<button class="btn sm primary" value="'+(queued.valid?'apply':'revalidate')+'">'+esc(t(fgUnavailable?'Validate & apply with FG Off':queued.valid?'Validate & apply on start':'Revalidate current settings & apply'))+'</button>':''}
    </form>`
  dialog.onkeydown=event=>{if(event.repeat&&(event.key==='Enter'||event.key===' '))event.preventDefault()}
  document.body.append(dialog)
  return new Promise(resolve=>{dialog.addEventListener('close',()=>{
    const choice=dialog.returnValue;dialog.remove()
    resolve(choice==='apply'||choice==='revalidate'||choice==='discard'?choice:null)
  },{once:true});dialog.showModal()})
}
type SharedSaveChoice='keep-classic'|'use-native'
function chooseSharedSaveConflict(candidate:boolean):Promise<SharedSaveChoice|null>{
  const dialog=document.createElement('dialog')
  dialog.className='save-confirm'
  dialog.setAttribute('aria-labelledby','shared-save-heading')
  dialog.setAttribute('aria-describedby','shared-save-body')
  dialog.innerHTML=`<h2 id="shared-save-heading">${esc(t('Choose which saves to share'))}</h2>
    <div id="shared-save-body"><p>${esc(t(candidate?'Your copied Classic and Native test profiles contain different saves. This only affects the independent test copies.':'Classic and Native contain different saves. Choose which complete progress will be shared by both renderers.'))}</p>
    <p>${esc(t('Keep Classic uses the existing Classic progress and preserves the Native saves separately. Use Native backs up Classic and replaces its active save set with an independent copy of the Native saves. No original save set is deleted.'))}</p></div>
    <form method="dialog" class="version-actions">
      <button class="btn sm" value="cancel" autofocus>${esc(t('Cancel'))}</button>
      <button class="btn sm" value="use-native">${esc(t('Use Native saves'))}</button>
      <button class="btn sm primary" value="keep-classic">${esc(t('Keep Classic saves'))}</button>
    </form>`
  dialog.onkeydown=event=>{if(event.repeat&&(event.key==='Enter'||event.key===' '))event.preventDefault()}
  document.body.append(dialog)
  return new Promise(resolve=>{
    dialog.addEventListener('close',()=>{
      const choice=dialog.returnValue
      dialog.remove()
      resolve(choice==='keep-classic'||choice==='use-native'?choice:null)
    },{once:true})
    dialog.showModal()
  })
}
export async function preflightNative(action:EngineHookAction):Promise<NativeLaunchRequest|null>{
  const fingerprint=readinessFingerprint()
  if(!fingerprint||busy()){ensureNativeStatus();return null}
  if(productBlocksStockAction(action,status))return null
  if(dirtySettings&&nativePendingDraft&&(!status||!nativeDraftMatches(nativePendingDraft,status,options.root)||!nativeDraftCandidate(nativePendingDraft,status,options,false))){ensureNativeStatus();return null}
  if(status?.privateMenuReview){
    if(action!=='play'||!status.canPlay||dirtySettings)return null
  }else if(action==='full-known'){
    if(!nativeFullKnownReady())return null
    if(!await confirmAction(t('Precompile all known shaders & pipelines'),'<p>'+
      tx('This optional longer pass verifies your existing converted data without rebuilding or changing your graphics settings, then warms all known static shaders and applicable recorded pipelines for this verified renderer. It reports actual complete or partial coverage. You can stop it and keep successful cached work; future dynamic combinations can still compile.')+'</p>',t('Start full-known precompile')))return null
  }else if(action==='prewarm'){
    if(!prewarmReady(status)||!status)return null
    const saved=savedProductPrewarm(status)&&status.observedSettings?'<p>'+tx('Saved Native settings')+': '+esc(observedLabel(status.observedSettings,configuredNativeProduct(status)))+'</p>':''
    const memory=status.canPrewarm&&status.systemRamBytes<30*1024**3&&!options.allowLowMemorySmoke?'<p>'+tx('Allow monitored low-memory preview')+'</p>':''
    if(!await confirmAction(t('Prewarm shaders & pipelines (standard)'),'<p>'+tx('Applies any explicitly changed Native graphics choices, checks and reuses prepared data, then precompiles known shaders and pipelines with the selected renderer. Ordinary prewarm can repair stale converted data. New combinations can still compile during gameplay.')+'</p>'+saved+memory,t('Prewarm')))return null
  }else if(action==='update'){
    if(!updateReadyStatus(status)||dirtySettings||candidateTest&&(!candidateArchive||!status?.nativeCandidateTestAvailable))return null
    if(candidateTest){
      if(!await confirmAction(t('Import local candidate'),'<p>'+tx('Candidate test only. Local GPU validation runs before starting; this is not release approval.')+'</p><p>'+esc(candidateArchive??'')+'</p>',t('Import local candidate')))return null
    }else if(!await confirmAction(t('Update Native renderer'),'<p>'+tx('The verified runtime is installed alongside your current one. Existing converted data is verified read-only; stale stores refuse this update instead of being rebuilt. Shaders may need to warm up again. Your existing runtime remains selected until verification succeeds.')+'</p>',t('Update Native renderer')))return null
  }else if(action==='prepare'){
    if(!status?.canPrepare||status.prepared)return null
    if(!await confirmAction(t('Prepare native data'),'<p>'+tx('Conversion creates up to 190 GiB of local files and can take a long time. Your Classic data and saves will not be changed.')+'</p><p>'+tx('Known pipeline precompilation runs by default after required Native conversion and shader preparation. Once the launcher announces the optional phase, use Stop in the separate preparation window to skip the rest and complete data setup. Stop before that phase, or Cancel in the launcher, stops setup. A later Play may offer precompilation again while the cache is cold.')+'</p>',t('Prepare native data')))return null
  }else if(!status?.canPlay){setNotice(t('Native data not prepared'),true);return null}
  if(action==='play'&&candidateTest){
    if(!status?.nativeCandidateTestScope||!validCandidateSelection(status)||!dlssSelectionReady(status))return null
    if(!await confirmAction(t('Validate & Start Test'),'<p>'+tx('Candidate test only. Local GPU validation runs before starting; this is not release approval.')+'</p>',t('Validate & Start Test')))return null
  }
  if(busy()||readinessFingerprint()!==fingerprint||!actionReady(action)){ensureNativeStatus();return null}
  const requested=nativeRequestOptions(status,action==='update'||action==='full-known'?false:dirtySettings,action)
  // Consent belongs to this confirmed supervised prewarm, not persistent preferences.
  if(action==='prewarm'&&status?.canPrewarm)requested.allowLowMemorySmoke=true
  if(action==='play'&&requested.productGraphics&&providerAliasNeedsApply(status,requested.productGraphics.quality)){
    if(!requested.applySettings||!requested.expectedSettingsRevision){setNotice(t('Review previous settings'),true);return null}
    if(!await confirmAction(t('Apply verified Native provider'),'<p>'+
      tx('Your saved DLSS provider needs to be switched to the verified local provider. Only the explicitly selected settings will be applied. Existing provider files and saves are kept.')+'</p>',t('Apply and play')))return null
    if(busy()||readinessFingerprint()!==fingerprint||!actionReady(action))return null
  }
  if(action==='play'&&status?.nativeRestartQualityError){setNotice(status.nativeRestartQualityError,true);return null}
  if(action==='play'&&status?.nativeRestartQuality){
    const queued=status.nativeRestartQuality
    const id=nativeSettingsIdentity(status,options.root)
    if(!id||!validNativeRevision(queued.requestSha256)){setNotice(t('Queued Native DLSS request is unavailable.'),true);return null}
    const currentFg=candidateSelection?.frameGeneration??'off'
    const target=currentCandidateProfiles(status).find(profile=>profile.quality===queued.quality&&profile.resolution===productResolution(status))
    const offer=!!target?.frameGenerationModes.includes('off')&&(queued.valid||queued.canRevalidate)&&!dirtySettings&&!requested.applySettings&&!requested.nativeProviderTransition
    const currentFgOffered=currentFg==='off'||!!target?.frameGenerationModes.includes(currentFg)&&
      options.nativeDisplayMode!=='windowed'
    // No silently disabled FG: explicitly label Apply with FG Off if the
    // existing session intent cannot be offered for this target. Do not
    // fabricate a persisted FG preference from saved INI/profile.
    const targetFg:NativeProductFg=currentFgOffered?(currentFg==='off'&&target?defaultCandidateFg(target,options.nativeDisplayMode):currentFg):'off'
    const choice=await chooseRestartQuality(queued,offer,targetFg,!currentFgOffered)
    if(!choice)return null
    if(busy()||readinessFingerprint()!==fingerprint||!actionReady(action)||status?.nativeRestartQuality?.requestSha256!==queued.requestSha256){
      ensureNativeStatus();return null
    }
    if(choice!=='discard'&&!offer)return null
    requested.nativeRestartQualityChoice={decision:choice,requestSha256:queued.requestSha256,...(choice==='discard'?{}:{frameGeneration:targetFg})}
    requested.expectedSettingsRevision=id.revision
    if(choice!=='discard')requested.applySettings=false
  }
  // Read-only actual save comparison only once as part of Play preflight.
  // No choice is stored in options, the candidate profile or localStorage.
  if(action==='play'&&status?.nativeSharedSaveAvailable){
    let inspected:EngineHookStatus
    const wasScope=status.nativeSettingsScope,wasRevision=status.nativeSettingsRevision
    try{
      inspected=await invoke<EngineHookStatus>('enginehook_status',{config:state.config,
        options:{...requested,inspectSharedSaveConflict:true}})
    }catch(error){setNotice(String(error),true);return null}
    if(busy()||readinessFingerprint()!==fingerprint||!actionReady(action)||
      inspected.nativeSettingsScope!==wasScope||inspected.nativeSettingsRevision!==wasRevision){
      ensureNativeStatus();return null
    }
    if(inspected.nativeSharedSaveConflictError||!inspected.nativeSharedSaveConflict){
      setNotice(inspected.nativeSharedSaveConflictError??t('Shared save validation is unavailable.'),true);return null
    }
    const comparison=inspected.nativeSharedSaveConflict
    if(comparison.state==='conflict'){
      if(!validNativeRevision(comparison.revision)){setNotice(t('Shared save comparison is unavailable.'),true);return null}
      const choice=await chooseSharedSaveConflict(candidateTest)
      if(!choice)return null
      if(busy()||readinessFingerprint()!==fingerprint||!actionReady(action)){ensureNativeStatus();return null}
      requested.nativeSharedSaveResolution=choice
      requested.nativeSharedSaveResolutionRevision=comparison.revision
    }else if(comparison.state!=='none'&&comparison.state!=='bound'){
      setNotice(t('Shared save validation is unavailable.'),true);return null
    }
  }
  // Backend rechecks exact comparison identity under the real lease before
  // backup/launch; a changed conflict requires a fresh user choice.
  const restartChoice=requested.nativeRestartQualityChoice,queued=status?.nativeRestartQuality
  if(restartChoice?.decision==='discard')queuedRestartSelection=null
  else if(restartChoice&&queued&&restartChoice.frameGeneration){
    const id=candidateProfileIdentity(status)
    if(id)queuedRestartSelection={requestSha256:queued.requestSha256,scope:id.scope,mode:id.mode,
      quality:queued.quality,resolution:productResolution(status),frameGeneration:restartChoice.frameGeneration}
  }
  return {fingerprint,options:requested}
}
export function nativeSettingsApplied():void{
  if(dirtySettings&&nativeDraftState==='active'){nativePendingDraft=null;nativeDraftState='none'}
  dirtySettings=false;nativeFieldEdits.clear();delete options.nativeTitleAggregateEdits
  if(candidateSelection)candidateGraphicsRevision=null
  if(candidateTest)candidateArchive=null
  remember()
}

export const nativePage = {
  render: nativeHome,
  mounted() { mountRendererChoice(); mountNativeHome() },
  update: updateNativeCard,
}
