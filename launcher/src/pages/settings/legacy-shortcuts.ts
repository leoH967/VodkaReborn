import { invoke } from '@tauri-apps/api/core'
import { state } from '../../state'
import { bindingKeyId } from './bindings'

export type LegacyShortcutState = 'checking' | 'legacy' | 'managed' | 'unavailable'
type ClassicSnapshot = { renderer: string; revision: string; runtimeVerified: boolean; profileActive: boolean; warning: string | null; writable?: boolean; classicHotkeyTestScope?: boolean; ownerTestedCompatibility?: boolean;
  rows?: { supported: boolean; configuredKey: string | null }[] }
let classicCache: { scope: string; status: LegacyShortcutState } | null = null
let classicPending: { scope: string; request: number; promise: Promise<LegacyShortcutState> } | null = null
let classicRequest = 0

// Same scoped paths as the actual Classic renderer hotkey editor. No renderer
// proof, user path, or writable state is invented on the frontend.
export function legacyShortcutScope(): string | null {
  const p = state.config?.paths
  return p?.dataDir && p.larpExe ? JSON.stringify(['classic', p.dataDir, p.larpExe, p.bindings, p.gameDir]) : null
}
export function legacyShortcutState(key: string): LegacyShortcutState {
  if (key !== 'panel_key' && key !== 'first_person_key') return 'legacy'
  const scope = legacyShortcutScope()
  if (scope === null) return 'legacy'
  return classicCache?.scope === scope ? classicCache.status : 'checking'
}
function classicSnapshotStatus(snapshot: ClassicSnapshot): LegacyShortcutState {
  if (snapshot.renderer !== 'classic' || !snapshot.revision) return 'unavailable'
  return (snapshot.runtimeVerified || (snapshot.classicHotkeyTestScope===true||snapshot.ownerTestedCompatibility===true)&&snapshot.writable===true) && snapshot.profileActive && !snapshot.warning ? 'managed' : 'legacy'
}
// A fresh successful hotkey read/save supersedes an older in-flight Display
// check. An old executable's inactive sidecar must never hide the legacy UI.
export function rememberClassicShortcutSnapshot(scope: string, snapshot: ClassicSnapshot): void {
  if (scope !== legacyShortcutScope() || snapshot.renderer !== 'classic') return
  ++classicRequest
  classicPending = null
  classicCache = { scope, status: classicSnapshotStatus(snapshot) }
}
export function refreshLegacyShortcutAuthority(force = false): Promise<LegacyShortcutState> {
  const scope = legacyShortcutScope()
  if (scope === null) return Promise.resolve('legacy')
  if (classicPending?.scope === scope) return classicPending.promise
  if (!force && classicCache?.scope === scope) return Promise.resolve(classicCache.status)
  const request = ++classicRequest
  const promise = Promise.resolve().then(() => invoke<ClassicSnapshot>('get_hotkeys', { renderer: 'classic', nativeOptions: null }))
    .then(snapshot => {
      if (request === classicRequest && scope === legacyShortcutScope()) classicCache = { scope, status: classicSnapshotStatus(snapshot) }
      return legacyShortcutState('panel_key')
    }, () => {
      if (request === classicRequest && scope === legacyShortcutScope()) classicCache = { scope, status: 'unavailable' }
      return legacyShortcutState('panel_key')
    })
    .finally(() => { if (classicPending?.request === request) classicPending = null })
  classicPending = { scope, request, promise }
  return promise
}

// Title binding checks read the same effective Classic map on every newly
// selected physical shortcut, without importing the page/flush dependency cycle.
export async function authoritativeClassicConflict(token: string): Promise<boolean | undefined> {
  const scope = legacyShortcutScope()
  if (scope === null) return undefined
  try {
    const s = await invoke<ClassicSnapshot>('get_hotkeys', { renderer: 'classic', nativeOptions: null })
    if (scope !== legacyShortcutScope() || classicSnapshotStatus(s) !== 'managed' || !Array.isArray(s.rows)) return undefined
    const vk = bindingKeyId(token)
    return s.rows.some(r => r.supported && r.configuredKey !== null && bindingKeyId(r.configuredKey) === vk)
  } catch { return undefined }
}
