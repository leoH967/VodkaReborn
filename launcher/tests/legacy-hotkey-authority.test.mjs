import assert from 'node:assert/strict'
import test from 'node:test'
import { Script } from 'node:vm'
import ts from 'typescript'
import { launcherScript, modules } from './launcher-source.mjs'

const file = modules.find(m => m.fileName.endsWith('settings/legacy-shortcuts.ts'))
assert.ok(file)
const body = file.statements.filter(n => !ts.isImportDeclaration(n)).map(n => n.getText().replace(/^export /, '')).join('\n')
const script = new Script(launcherScript(body + '\nglobalThis.legacy={legacyShortcutScope,legacyShortcutState,rememberClassicShortcutSnapshot,refreshLegacyShortcutAuthority}'))
const saved = (active = true, verified = true) => ({
  renderer: 'classic', revision: 'proof', runtimeVerified: verified, profileActive: active, warning: null,
})
function fixture() {
  const calls = []
  const state = {
    config: { paths: { dataDir: 'profile-A', larpExe: 'renderer-A', bindings: 'bindings', gameDir: 'game' } },
    invoke(command, args) {
      assert.equal(command, 'get_hotkeys')
      assert.equal(args.renderer, 'classic')
      assert.equal(args.nativeOptions, null)
      return new Promise((resolve, reject) => calls.push({resolve,reject}))
    },
  }
  script.runInNewContext(state)
  return { state, calls, api: state.legacy }
}

test('verified active sidecar manages only legacy shortcut keys; unverified runtime restores editor', async () => {
  const { api, state, calls } = fixture()
  assert.equal(api.legacyShortcutState('panel_key'), 'checking')
  assert.equal(api.legacyShortcutState('frame_rate'), 'legacy')
  let pending = api.refreshLegacyShortcutAuthority()
  await Promise.resolve(); calls[0].resolve(saved())
  assert.equal(await pending, 'managed')
  assert.equal(api.legacyShortcutState('first_person_key'), 'managed')
  state.config.paths.larpExe = 'older-renderer'
  assert.equal(api.legacyShortcutState('panel_key'), 'checking')
  pending = api.refreshLegacyShortcutAuthority()
  await Promise.resolve(); calls[1].resolve({ ...saved(false, false), warning: 'Saved profile inactive' })
  assert.equal(await pending, 'legacy')
  state.config.paths.larpExe = 'renderer-A'
  pending = api.refreshLegacyShortcutAuthority()
  await Promise.resolve(); calls[2].resolve(saved())
  assert.equal(await pending, 'managed')
})

test('unresolved and failed reads stay unavailable, not falsely managed or editable', async () => {
  const { api, calls } = fixture()
  let pending = api.refreshLegacyShortcutAuthority()
  await Promise.resolve(); calls[0].resolve({ ...saved(false, false), revision: '' })
  assert.equal(await pending, 'unavailable')
  pending = api.refreshLegacyShortcutAuthority(true)
  await Promise.resolve(); calls[1].reject(new Error('read failed'))
  assert.equal(await pending, 'unavailable')
  pending = api.refreshLegacyShortcutAuthority(true)
  await Promise.resolve(); calls[2].resolve(saved(false, false))
  assert.equal(await pending, 'legacy')
})

test('a delayed response for a different scope cannot replace newer renderer state', async () => {
  const { api, state, calls } = fixture()
  const older = api.refreshLegacyShortcutAuthority()
  await Promise.resolve()
  state.config.paths.dataDir = 'profile-B'
  const newer = api.refreshLegacyShortcutAuthority()
  await Promise.resolve()
  calls[1].resolve(saved(false, false)); assert.equal(await newer, 'legacy')
  calls[0].resolve(saved()); await older
  assert.equal(api.legacyShortcutState('panel_key'), 'legacy')
})

test('a real hotkey save supersedes an older read and refreshes are deduplicated', async () => {
  const { api, calls } = fixture()
  const check = api.refreshLegacyShortcutAuthority()
  assert.equal(api.refreshLegacyShortcutAuthority(), check)
  await Promise.resolve()
  api.rememberClassicShortcutSnapshot(api.legacyShortcutScope(), saved())
  calls[0].resolve(saved(false, false)); await check
  assert.equal(api.legacyShortcutState('panel_key'), 'managed')
  assert.equal(await api.refreshLegacyShortcutAuthority(), 'managed')
  assert.equal(calls.length, 1)
})
