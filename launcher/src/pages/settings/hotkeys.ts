import { invoke } from '@tauri-apps/api/core'
import { state } from '../../state'
import { esc } from '../../ui'
import { t } from '../../i18n'
import { confirmAction } from '../../confirm'
import { flushPendingWrites } from '../../flush'
import { nativeHotkeyOptions } from '../enginehook'
import { rememberClassicShortcutSnapshot } from './legacy-shortcuts'
import './hotkeys.css'

type Renderer = 'classic' | 'native'
type Row = { id: string; configuredKey: string | null; defaultKey: string | null; supported: boolean;
  available: boolean | null; locked: boolean; privateUnverified?: boolean; conflicts: string[]; knownTitleBindingOverlap: boolean | null; choices: string[] }
type Snapshot = { renderer: Renderer; revision: string; rows: Row[]; warning: string | null; writable: boolean;
  runtimeVerified: boolean; appliesNextLaunch: boolean; profileActive: boolean; knownTitleKeys: string[] | null; privateScope?: 'fg-on' | 'fg-off'; productHotkeyScope?: 'candidate-test'|'reviewed'|'unreviewed'|'owner-tested'; classicHotkeyTestScope?: boolean; ownerTestedCompatibility?: boolean }
type Draft = { snapshot: Snapshot | null; edits: Map<string, string | null>; loading: boolean; pending: boolean; notice: string }
let renderer: Renderer = 'classic'
let fixedRenderer: Renderer | null = null
let lastPaintScope = '', lastPaintAllowed = false
let lastPaintRuntimeBusy = false, lastPaintUpdateRevision = -1
const drafts = new Map<string, Draft>()
let root: HTMLElement | null = null
type CaptureSession = { controller: AbortController; draft: Draft; renderer: Renderer; scope: string; revision: string; rowId: string; button: HTMLButtonElement; prompt: string; token: string | null; timeout: number | null }
let browserCaptureQueue:Promise<void>=Promise.resolve()
let capture: CaptureSession | null = null
const labels: Record<string, string> = {
  panel_key: 'Performance overlay', menu_key: 'Renderer settings menu', fullscreen_key: 'Toggle fullscreen',
  frame_log_key: 'Frame timing log', first_person_key: 'First person', pt_toggle_key: 'Path tracing',
  pt_split_key: 'Path tracing comparison', force_on_foot_key: 'Force on-foot input', cursor_capture_key: 'Mouse capture',
  vehicle_auto_center_key: 'Vehicle camera auto-centre', sensitivity_down_key: 'Decrease mouse sensitivity',
  sensitivity_up_key: 'Increase mouse sensitivity', advisor_dismiss_key: 'Dismiss performance advisory',
  diagnostic_capture_key: 'Diagnostic capture', diagnostic_pass_recorder_key: 'Diagnostic pass recorder',
}
const label = (id: string) => t(labels[id] ?? id)
const h = (v: string) => esc(v)
const tx = (v: string) => h(t(v))
const scope = (r: Renderer) => {
  if(r==='classic')return JSON.stringify([r,state.config?.paths.dataDir,state.config?.paths.larpExe,state.config?.paths.bindings,state.config?.paths.gameDir])
  const o=nativeHotkeyOptions()
  // Test-copy drafts are never reused for the real normal Native data root.
  return JSON.stringify([r,o.root,state.config?.paths.gameDir,o.privateFsrFg??'off',o.candidateTest===true,
    o.productGraphics?.quality??null,o.productGraphics?.frameGeneration??null])
}
function draft(r = renderer): Draft {
  const k = scope(r)
  let d = drafts.get(k)
  if (!d) { d = { snapshot: null, edits: new Map(), loading: false, pending: false, notice: '' }; drafts.set(k, d) }
  return d
}
function hotkeyRuntimeBusy(): boolean {
  return !!(state.process?.active||state.starting||state.stopping||state.updateInstalling||state.benchmarkActive||state.runtimeBusy||state.runtimeAuto?.active)
}
function allowed(d: Draft): boolean {
  return !!d.snapshot?.writable && !d.loading && !d.pending && !hotkeyRuntimeBusy()
}
function idleHotkeyRefreshNeeded(d: Draft): boolean {
  return !hotkeyRuntimeBusy()&&!d.edits.size&&!d.loading&&!d.pending&&
    (lastPaintRuntimeBusy||lastPaintUpdateRevision!==state.updateRevision||lastPaintScope!==scope(renderer))
}
const args = (r: Renderer) => ({ renderer: r, nativeOptions: r === 'native' ? nativeHotkeyOptions() : null })
async function read(r: Renderer, d: Draft): Promise<void> {
  if (d.loading || d.pending) return
  const k = scope(r)
  d.loading = true; d.notice = ''; paint()
  try {
    const s = await invoke<Snapshot>('get_hotkeys', args(r))
    if (s.renderer !== r || scope(r) !== k) return
    d.snapshot = s
    if (r === 'classic') rememberClassicShortcutSnapshot(k, s)
  } catch (e) { d.snapshot = null; d.notice = String(e) }
  finally {
    d.loading = false
    // An old provider/renderer result cannot paint over or strand the current
    // scope. A fresh scoped read is still required before editing there.
    if(root?.isConnected&&(renderer!==r||scope(r)!==k)){
      const next=draft()
      if(!next.edits.size&&!next.loading&&!next.pending&&!hotkeyRuntimeBusy()){void read(renderer,next);return}
    }
    paint()
  }
}
function key(d: Draft, row: Row): string | null {
  return d.edits.has(row.id) ? d.edits.get(row.id)! : row.configuredKey
}
function productHotkeyChoices(d:Draft,row:Row):string[]{
  // Normal product F10 is a development shortcut, not user-facing release UI.
  // Leave its backend reservation/conflict record intact until independently proved.
  return d.snapshot?.productHotkeyScope?row.choices.filter(k=>k!=='F10'):row.choices
}
function set(d: Draft, row: Row, value: string | null): void {
  if (!allowed(d) || row.locked || !row.supported || d.snapshot?.productHotkeyScope&&row.id==='menu_key' || value !== null && !productHotkeyChoices(d,row).includes(value)) return
  if (value === row.configuredKey) d.edits.delete(row.id)
  else d.edits.set(row.id, value)
  d.notice = ''
}
function conflictRows(d: Draft, row: Row): Row[] {
  const value = key(d, row)
  if (!value) return []
  return (d.snapshot?.rows ?? []).filter(other => {
    if (other.id === row.id || !other.supported || key(d, other) !== value) return false
    // Runtime's only intended diagnostics sharing pairs, at exact default keys.
    const pair = [row.id, other.id].sort().join(':')
    return !(renderer === 'classic' && (value === 'F6' && pair === 'cursor_capture_key:diagnostic_capture_key' ||
      value === 'F8' && pair === 'diagnostic_pass_recorder_key:vehicle_auto_center_key'))
  })
}
function changedCoreConflicts(d: Draft): boolean {
  return !!d.snapshot?.rows.some(row => conflictRows(d, row).some(other =>
    key(d, row) !== row.configuredKey || key(d, other) !== other.configuredKey))
}
function titleOverlap(d: Draft, row: Row): boolean {
  const value = key(d, row)
  return !!value && !!d.snapshot?.knownTitleKeys?.includes(value)
}
function unavailableTitleCheck(d: Draft): boolean {
  return d.snapshot?.knownTitleKeys === null && [...d.edits.values()].some(v => v !== null)
}
function privateFreeUnavailable(d: Draft): boolean {
  const snapshot=d.snapshot
  return !!snapshot&&!!(snapshot.privateScope||snapshot.productHotkeyScope)&&snapshot.rows.some(row=>row.supported&&row.locked&&/^F([1-8]|11|12)$/.test(key(d,row)??''))
}
const disabled = (v: boolean) => v ? ' disabled' : ''
function hotkeyRow(d: Draft, row: Row): string {
  const ready = allowed(d) && !row.locked && row.supported
  const value = key(d, row)
  const conflicts = conflictRows(d, row)
  const info = [
    row.privateUnverified ? tx('Unavailable') : row.locked ? tx('Fixed by a launch override') : '',
    !row.privateUnverified && row.available === null ? tx('Requires the corresponding feature in game') : '',
    conflicts.length ? tx('Also assigned to') + ' ' + h(conflicts.map(r => label(r.id)).join(', ')) : '',
    titleOverlap(d, row) ? tx('Also used by a game binding') : '',
    d.edits.has(row.id) ? tx('Unsaved change') : '',
  ].filter(Boolean)
  return '<div class="hotkey-row' + (d.edits.has(row.id) ? ' is-edited' : '') + '">' +
    '<div><span class="setting-label">' + h(label(row.id)) + '</span>' +
    '<p class="setting-desc">' + tx('Default') + ': ' + h(row.defaultKey ?? t('Unassigned')) + '</p>' +
    (info.length ? '<p class="hk-row-note">' + info.join(' &middot; ') + '</p>' : '') + '</div>' +
    '<div class="hk-input"><span class="hk-current-key' + (value===null?' is-unassigned':'') + '" id="hk-current-' + h(row.id) + '" data-hk-current="' + h(row.id) + '">' + h(value??t('Unassigned')) + '</span>' +
    '<button class="btn sm ghost" type="button" id="hk-' + h(row.id) + '" data-hk-record="' + h(row.id) + '"' + disabled(!ready) +
    ' aria-label="' + h(t('Record key') + ': ' + label(row.id)) + '" aria-describedby="hk-current-' + h(row.id) + '" title="' + h(t('Record key')+' · '+productHotkeyChoices(d,row).join(', ')) + '">' + tx('Record') + '</button>' +
    '<button class="btn sm ghost" type="button" data-hk-unassign="' + h(row.id) + '"' + disabled(!ready||value===null) +
    ' aria-label="' + h(t('Unassign') + ': ' + label(row.id)) + '" aria-describedby="hk-current-' + h(row.id) + '">' + tx('Unassign') + '</button></div></div>'
}
function paint(focus?: string): void {
  if (!root?.isConnected) { cancelCapture(); return }
  if(capture&&!captureRow(capture))cancelCapture()
  const d = draft(), s = d.snapshot
  const ready = allowed(d)
  const freeBlocked = privateFreeUnavailable(d)
  lastPaintScope = scope(renderer); lastPaintAllowed = ready
  lastPaintRuntimeBusy=hotkeyRuntimeBusy();lastPaintUpdateRevision=state.updateRevision
  root.innerHTML = '<header class="hk-header"><div><h2>' + tx('Renderer hotkeys') + '</h2>' +
    '<p class="setting-desc">' + tx('Change or disable Reborn shortcuts separately for each renderer. Game key bindings are not changed.') + '</p></div>' +
    (fixedRenderer ? '' : '<div class="hk-switch" role="group" aria-label="' + tx('Hotkey profile') + '">' +
    (['classic','native'] as const).map(r => '<button type="button" class="btn sm" data-hk-renderer="' + r + '" aria-pressed="' + (r === renderer) + '"' +
      disabled(d.pending || (r === 'native' && !!state.config?.linux)) + '>' + (r === 'classic' ? tx('Classic') : tx('Native'))  + '</button>').join('') + '</div>') + '</header>' +
    (s?.privateScope ? '<p class="setting-desc">' + tx('Native') + ' &middot; ' + tx('Frame generation') + ': ' + (s.privateScope==='fg-on'?tx('On'):tx('Off')) + '</p>' : '') +
    (d.loading ? '<p role="status">' + tx('Reading renderer hotkeys...') + '</p>' : '') +
    (!s && !d.loading ? '<p class="hk-warning" role="status">' + tx('Unable to read hotkeys. Refresh to retry.') + '</p>' : '') +
    (s?.productHotkeyScope==='candidate-test'||s?.classicHotkeyTestScope ? '<p class="hk-warning" role="status">'+tx('Test-only copied hotkey profile. Not release approved.')+'</p>' : '') +
    (s?.ownerTestedCompatibility&&s.writable ? '<p class="setting-desc" role="status">'+tx('Owner-tested compatibility; independent live input parity is not verified.')+'</p>' : '') +
    (s && !s.runtimeVerified && !((s.productHotkeyScope==='candidate-test'||s.classicHotkeyTestScope||s.ownerTestedCompatibility)&&s.writable) ? '<p class="hk-warning" role="status">' + tx('Read-only preview. Hotkey changes require a verified compatible renderer build.') + '</p>' : '') +
    (s?.warning ? '<p class="hk-warning" role="alert">' + h(s.warning) + '</p>' : '') +
    (s && s.revision === '' ? '<p class="setting-desc">' + tx('Showing reference defaults only. No active profile could be read.') + '</p>' : '') +
    (s?.knownTitleKeys === null && s.writable ? '<p class="hk-warning">' + tx('Game bindings could not be read. Disabling keys is allowed; new assignments require a conflict check.') + '</p>' : '') +
    (s ? '<div class="hk-list">' + s.rows.filter(r => r.supported&&!(s.productHotkeyScope&&r.id==='menu_key')).map(r => hotkeyRow(d,r)).join('') + '</div>' +
      '<p class="setting-desc">' + tx('Only actions implemented for this renderer are listed. Availability also depends on runtime features.') + '</p>' : '') +
    '<div class="hk-footer"><div class="hk-footer-actions"><button class="btn sm ghost" type="button" data-hk-action="refresh"' + disabled(d.loading || d.pending) + '>' + tx('Refresh') + '</button>' +
    '<button class="btn sm ghost" type="button" data-hk-action="reset"' + disabled(!ready) + '>' + tx('Reset defaults') + '</button>' +
    '<button class="btn sm ghost" type="button" data-hk-action="free"' + disabled(!ready||freeBlocked) + '>' + tx('Free F1-F8 and F11-F12') + '</button></div>' +
    '<div class="hk-footer-actions"><button class="btn sm primary" type="button" data-hk-action="apply"' + disabled(!ready || !d.edits.size || changedCoreConflicts(d) || unavailableTitleCheck(d)) + '>' +
    tx('Apply') + (d.edits.size ? ' (' + d.edits.size + ')' : '') + '</button></div>' +
    (freeBlocked ? '<p class="setting-desc">' + tx('Some shortcuts cannot be freed until they are verified for this renderer.') + '</p>' : '') +
    '<p class="setting-desc" role="status">' + h(d.notice || (changedCoreConflicts(d) ? t('Resolve overlapping Reborn shortcuts before applying.') : d.edits.size ? t('Changes apply on the next game launch.') : '')) + '</p></div>'
  // A same-scope status/UI redraw replaces the button, not the user's
  // in-progress capture. Move the prompt and focus to the current DOM node.
  if(capture){
    const current=root.querySelector<HTMLButtonElement>('button[data-hk-record="'+CSS.escape(capture.rowId)+'"]')
    if(!current||current.disabled)cancelCapture()
    else {capture.button=current;current.textContent=capture.prompt;current.setAttribute('aria-pressed','true');current.focus({preventScroll:true})}
  }
  if (focus && !capture) root.querySelector<HTMLElement>('#hk-' + CSS.escape(focus))?.focus({ preventScroll: true })
}
function browserCapture(session:CaptureSession,active:boolean):void{
  if(state.config?.linux||!session.token)return // Linux/downlevel WebView uses the ordinary DOM path.
  // Serialize start/end requests; an old queued active request must never
  // reactivate a cancelled session or capture a later page/scope's keys.
  browserCaptureQueue=browserCaptureQueue.catch(()=>{}).then(async()=>{
    if(active&&capture!==session)return
    const armed=await invoke<boolean>('hotkey_record_browser_accelerators',{token:session.token,active})
    if(active&&capture!==session&&armed)await invoke<boolean>('hotkey_record_browser_accelerators',{token:session.token,active:false})
  }).catch(()=>{}) // Downlevel WebView2 keeps the existing DOM path.
}
function cancelCapture(): void {
  const previous=capture;capture=null
  if(previous){
    previous.controller.abort()
    if(previous.timeout!==null)window.clearTimeout(previous.timeout)
    browserCapture(previous,false)
    if(previous.button.isConnected){previous.button.textContent=t('Record');previous.button.removeAttribute('aria-pressed')}
  }
}
function captureRow(session:CaptureSession):Row|undefined{
  if(!root?.isConnected||session.renderer!==renderer||session.scope!==scope(renderer)||session.draft!==draft()||
    !allowed(session.draft)||session.draft.snapshot?.revision!==session.revision)return
  const row=session.draft.snapshot.rows.find(r=>r.id===session.rowId)
  if(row?.supported&&!row.locked&&!(session.draft.snapshot.productHotkeyScope&&row.id==='menu_key'))return row
}
function capturedKey(e: KeyboardEvent): string | null {
  // Physical function keys may arrive via key, code or the actual Win32 VK
  // in an embedded WebView. Never map a modifier/chord to another key.
  const functionKey=(value:string|undefined)=>typeof value==='string'&&/^F([1-9]|1[0-9]|2[0-4])$/i.test(value)?value.toUpperCase():null
  const fn=functionKey(e.key)??functionKey(e.code)
  if(fn)return fn
  if(Number.isInteger(e.keyCode)&&e.keyCode>=0x70&&e.keyCode<=0x87)return 'F'+(e.keyCode-0x6f)
  // OEM punctuation is virtual-key/physical-code based, not US key text.
  if(e.keyCode===0xdb||e.code==='BracketLeft')return 'LBracket'
  if(e.keyCode===0xdd||e.code==='BracketRight')return 'RBracket'
  const named=['Insert','Home','End','PageUp','PageDown','Pause','ScrollLock','PrintScreen']
  if(named.includes(e.key))return e.key
  if(named.includes(e.code))return e.code
  const vk:Record<number,string>={0x2d:'Insert',0x24:'Home',0x23:'End',0x21:'PageUp',0x22:'PageDown',0x13:'Pause',0x91:'ScrollLock',0x2c:'PrintScreen'}
  return vk[e.keyCode]??null
}
function record(d: Draft,row: Row,button: HTMLButtonElement): void {
  if(!allowed(d)||!d.snapshot||row.locked||!row.supported||d.snapshot.productHotkeyScope&&row.id==='menu_key')return
  cancelCapture()
  const controller=new AbortController(), session:CaptureSession={controller,draft:d,renderer,scope:scope(renderer),revision:d.snapshot.revision,rowId:row.id,button,prompt:t('Press key (Esc cancels)'),token:window.crypto?.randomUUID?.()??null,timeout:null}
  capture=session
  button.textContent=session.prompt;button.setAttribute('aria-pressed','true');button.focus({preventScroll:true})
  const end=(restoreFocus=true)=>{if(capture!==session)return;cancelCapture();paint(restoreFocus?row.id:undefined)}
  // Bound the UI recording state as well; no browser-global settings are changed.
  session.timeout=window.setTimeout(()=>end(false),25000)
  browserCapture(session,true)
  window.addEventListener('keydown', e => {
    if(capture!==session)return
    const current=captureRow(session)
    if(!current){end(false);return}
    e.preventDefault();e.stopImmediatePropagation()
    if(e.repeat||e.isComposing)return
    if(e.key==='Escape'||e.code==='Escape'||e.keyCode===0x1b){end();return}
    // Chords are not an encoding supported by the runtime profile.
    if(e.shiftKey||e.ctrlKey||e.altKey||e.metaKey)return
    const k=capturedKey(e)
    if(k&&productHotkeyChoices(session.draft,current).includes(k)){set(session.draft,current,k);end()}
    else {session.prompt=t('Choose a supported key (Esc cancels)');session.button.textContent=session.prompt}
  },{capture:true,signal:controller.signal})
  // Actual app focus loss/navigation cancels; never leave a global listener.
  window.addEventListener('blur',()=>end(false),{once:true,signal:controller.signal})
}
async function preset(d: Draft, mode: 'free'|'reset'): Promise<void> {
  if (!allowed(d) || !d.snapshot) return
  if (mode==='free' && privateFreeUnavailable(d)) { d.notice=t('Some shortcuts cannot be freed until they are verified for this renderer.'); paint(); return }
  const r = renderer, k = scope(r)
  const targets = d.snapshot.rows.filter(row => row.supported && !(d.snapshot?.productHotkeyScope&&row.id==='menu_key') &&
    (mode === 'reset' ? key(d,row) !== row.defaultKey : /^F([1-8]|11|12)$/.test(key(d,row) ?? '')))
  const locked = targets.filter(row => row.locked)
  const changes = targets.filter(row => !row.locked)
  if (!changes.length) { d.notice = locked.length ? d.snapshot.productHotkeyScope?t('Unavailable'):t('The selected keys are fixed by a launch override.') : t('No changes needed.'); paint(); return }
  const heading = mode === 'free' ? t('Free gameplay function keys') : t('Reset renderer hotkeys')
  const list = '<ul>' + changes.map(row => '<li>' + h(label(row.id)) + ': ' + h(key(d,row) ?? t('Unassigned')) + ' &rarr; ' +
    h(mode === 'free' ? t('Unassigned') : row.defaultKey ?? t('Unassigned')) + '</li>').join('') + '</ul>'
  const warning = locked.length ? '<p>' + (d.snapshot.productHotkeyScope?tx('Unavailable')+':':tx('Launch overrides are preserved:')) + ' ' + h(locked.map(row => label(row.id)).join(', ')) + '</p>' : ''
  if (!await confirmAction(heading,list + warning, t('Stage changes'))) return
  if (r !== renderer || k !== scope(r) || d !== draft() || !allowed(d)) return
  changes.forEach(row => set(d,row,mode === 'free' ? null : row.defaultKey)); paint()
}
async function apply(d: Draft): Promise<void> {
  if (!allowed(d) || !d.snapshot || !d.edits.size || changedCoreConflicts(d) || unavailableTitleCheck(d)) return
  const s = d.snapshot, r = renderer, scopeKey = scope(r)
  const edits = [...d.edits].map(([id,key]) => ({id,key}))
  const overlap = s.rows.filter(row => d.edits.has(row.id)&&titleOverlap(d,row))
  let confirmed = false
  if (overlap.length) {
    confirmed = await confirmAction(t('Game binding overlap'),'<p>' + tx('These shortcuts may intercept game actions using the same key:') + '</p><ul>' +
      overlap.map(row => '<li>' + h(label(row.id) + ': ' + key(d,row)) + '</li>').join('') + '</ul>',t('Apply anyway'))
    if (!confirmed) return
  }
  if (r !== renderer || scopeKey !== scope(r) || d !== draft() || !allowed(d) || d.snapshot !== s ||
      JSON.stringify(edits) !== JSON.stringify([...d.edits].map(([id,key])=>({id,key})))) return
  d.pending = true; d.notice = ''; paint()
  try {
    await flushPendingWrites()
    if (scopeKey !== scope(r)) throw new Error(t('Renderer profile changed; refresh and retry.'))
    const result = await invoke<Snapshot>('save_hotkeys', { ...args(r), expectedRevision:s.revision, change:{operation:'edit',edits}, confirmGameConflicts:confirmed })
    if (result.renderer !== r || scopeKey !== scope(r)) throw new Error(t('Renderer profile changed; refresh and retry.'))
    d.snapshot = result; d.edits.clear(); d.notice = t('Saved. Changes apply on the next game launch.')
    if (r === 'classic') rememberClassicShortcutSnapshot(scopeKey, result)
  } catch (e) { d.notice = String(e) }
  finally { d.pending = false; paint() }
}
export function renderHotkeysPage(): string { return '<div class="hotkeys-page"></div>' }
export function mountHotkeys(host: HTMLElement, selected?: Renderer): void {
  const next = host.querySelector<HTMLElement>('.hotkeys-page')
  if (!next) { unmountHotkeys(); return }
  if ((selected??null)!==fixedRenderer || selected&&selected!==renderer) cancelCapture()
  fixedRenderer = selected ?? null
  if (fixedRenderer) renderer = fixedRenderer
  root = next
  if(capture&&!captureRow(capture))cancelCapture()
  // Renderer hotkeys no longer present a redundant dropdown. Only an
  // explicit Record or Unassign action stages a binding change.
  root.onchange = null
  root.onclick = async e => {
    const button = (e.target as Element).closest<HTMLButtonElement>('button')
    if (!button || button.disabled) return
    cancelCapture()
    const d = draft()
    if (button.dataset.hkRenderer) {
      if (fixedRenderer) return
      renderer = button.dataset.hkRenderer as Renderer
      const other = draft(); paint(); if (!other.edits.size) void read(renderer,other)
    } else if (button.dataset.hkRecord) {
      const row = d.snapshot?.rows.find(row => row.id === button.dataset.hkRecord)
      if (row) record(d,row,button)
    } else if (button.dataset.hkUnassign) {
      const row = d.snapshot?.rows.find(row => row.id === button.dataset.hkUnassign)
      if (row) { set(d,row,null); paint(row.id) }
    } else if (button.dataset.hkAction === 'refresh') {
      if (d.edits.size && !await confirmAction(t('Discard unsaved hotkeys?'),'<p>' + tx('Refresh will reload the saved profile.') + '</p>',t('Discard and refresh'))) return
      if (d !== draft()) return
      d.edits.clear(); void read(renderer,d)
    } else if (button.dataset.hkAction === 'free' || button.dataset.hkAction === 'reset') {
      void preset(d,button.dataset.hkAction)
    } else if (button.dataset.hkAction === 'apply') void apply(d)
  }
  const d = draft()
  const refresh=idleHotkeyRefreshNeeded(d)
  paint()
  if (refresh||(!d.snapshot&&!d.loading&&!d.notice&&!d.pending)) void read(renderer,d)
}
export function refreshMountedHotkeys(): void {
  if (!root?.isConnected) return
  const d = draft()
  // Re-read after actual route/operation/update transitions, never poll or
  // discard a pending/dirty user edit. The backend still rechecks revisions.
  if (idleHotkeyRefreshNeeded(d)) { void read(renderer,d); return }
  if (scope(renderer)===lastPaintScope&&allowed(d)===lastPaintAllowed&&
      hotkeyRuntimeBusy()===lastPaintRuntimeBusy&&state.updateRevision===lastPaintUpdateRevision) return
  paint()
  if (!d.snapshot&&!d.loading&&!d.notice&&!d.pending&&!hotkeyRuntimeBusy()) void read(renderer,d)
}
export function unmountHotkeys(): void { cancelCapture(); root = null; fixedRenderer = null }
