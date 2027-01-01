import assert from 'node:assert/strict'
import test from 'node:test'
import { runInNewContext } from 'node:vm'
import ts from 'typescript'
import { launcherScript, statements } from './launcher-source.mjs'
import { t } from '../src/i18n.ts'

const names = ['esc', 'tx', 'renderSetup', 'renderHardware', 'renderSetupRow', 'renderRuntimeRow', 'renderRuntimes',
  'renderRuntimeBadgeHtml', 'runtimeDot', 'renderNativeBaseInstall', 'installNativeBase', 'nativeRuntimeTargetNote', 'resolveNativeRuntimeRoot', 'renderNativeSrOrdinary', 'prepareNativeSrOrdinary', 'refreshNativeSrOrdinary', 'runSetupAction', 'applySetupFix', 'reviewSetupChange', 'applyAllSetupFixes', 'compactGpuName', 'formatBytes', 'larpRootDir',
  'isBulkSetupFix', 'confirmSaveImport', 'confirmUseFolder', 'confirmSaveRestore', 'slotCount', 'saveDate']
const functions = statements.filter(n => ts.isFunctionDeclaration(n) && names.includes(n.name.text))
assert.equal(functions.length, names.length)
const script = launcherScript(functions.map(n => n.getText().replace(/^export /, '')).join('\n'))

function fixture() {
  const pkg = (id, status) => ({ id, title: id, detail: id, status, missing: [], mismatched: [] })
  const packages = [pkg('core', 'Verified'), pkg('fx', 'Installed'), pkg('extra', 'Missing')]
  const check = (status, id) => ({ status, id, title: id, detail: 'Details' })
  const s = {
    config: { paths: { larpExe: '/install/vodka-reborn.exe' } },
    packages, runtimesChecked: true,
    hardware: { logicalCores: 12, os: 'Example OS', vramBytes: 8 * 2 ** 30, gpu: 'Example GPU' },
    setupChecks: [check('ok', 'passed'), check('info', 'note'),
      { ...check('warn', 'driver'), detail: 'Version 550.12. Older than 555.55: update.', fix: 'Update' },
      { ...check('bad', 'problem'), admin: true, reboot: true, fix: 'Fix' }],
    nativeSrOrdinary: undefined, nativeSrChecking: false, isBusyProcess: () => false,
    nativeBaseSetupAllowed: () => true, nativeBaseSetupRoot: () => '', nativeBaseInstalled: () => {}, flushPendingWrites: async () => {},
    setupResults: {}, icons: { search: '<i-search>', revert: '<i-revert>', refresh: '<i-refresh>' }, backendText: String, getLanguage: () => 'en',
    renderSetupGuide: check => check.guide ? `<details class="setup-guide" data-guide="${check.guide}"></details>` : '',
    t,
    selectedRuntimes: () => ({ recommended: packages.slice(0, 1), optional: packages.slice(1), verified: 1, pending: [] }),
    confirmChange: (heading, body, action) => ({ heading, body, action }),
    confirmAction: (heading, body, action) => ({ heading, body, action }),
  }
  runInNewContext(script, s)
  return s
}

test('System puts failures first, keeps info visible and collapses only successful checks', () => {
  const s = fixture()
  const html = s.renderSetup()
  assert.match(html, /problem<[^]*Admin<[^]*Restart<[^]*data-fix="problem"[^]*driver<[^]*note<[^]*<details id="passed-checks">[^]*1 check passed[^]*>passed</)
  assert.match(html, /Example GPU[^]*8 GB[^]*550\.12[^]*12 threads[^]*Example OS/)
  assert.doesNotMatch(s.renderHardware(), /555\.55/)
  s.hardware = undefined
  s.setupChecks = []
  assert.doesNotMatch(s.renderHardware(), /Example|threads|550\.12|undefined/)
  assert.match(s.renderHardware(), /Not reported/)
})

test('reviewed PC Setup changes get their own Review and Restore buttons and never join bulk fixes', () => {
  const s = fixture()
  s.setupChecks = [
    { status: 'bad', id: 'pagefile', title: 'Pagefile', detail: 'Tight', admin: true, reboot: true, review: 'Review fix', restore: true, guide: 'pagefile-manual' },
    { status: 'warn', id: 'dxr', title: 'Ray tracing (DXR)', detail: 'Off', admin: true, review: 'Review fix' },
    { status: 'ok', id: 'pagefile2', title: 'Restarted', detail: 'Pending', pendingRestart: true, restore: true },
    { status: 'bad', id: 'hags', title: 'HAGS', detail: 'Off', fix: 'Fix', admin: true, reboot: true },
  ]
  const html = s.renderSetup()
  assert.match(html, /id="setup-review-pagefile" data-action="setup-review" data-fix="pagefile"[^]*<i-search>[^]*Review fix/)
  assert.match(html, /id="setup-restore-pagefile" data-action="setup-restore" data-fix="pagefile"[^]*<i-revert>[^]*Restore previous/)
  assert.match(html, /data-guide="pagefile-manual"/)
  assert.match(html, /id="setup-review-dxr"/)
  assert.doesNotMatch(html, /id="setup-restore-dxr"/)
  assert.match(html, /Restarted<[^]*Restart needed/)
  assert.doesNotMatch(html, /data-action="setup-fix" data-fix="(pagefile|dxr)"/)
  assert.deepEqual(s.setupChecks.filter(s.isBulkSetupFix).map(c => c.id), ['hags'])
  // Even if an older backend still offers a direct fix, the reviewed checks stay out of "Apply all".
  assert.equal(s.isBulkSetupFix({ id: 'pagefile', fix: 'Fix' }), false)
  assert.equal(s.isBulkSetupFix({ id: 'dxr', fix: 'Fix' }), false)
  s.setupBusy = 'dxr'
  assert.match(s.renderSetup(), /id="setup-review-dxr"[^>]*disabled[^]*Checking/)
})

test('System shows the preferred adapter driver even without an NVIDIA setup check', () => {
  const s = fixture()
  s.hardware.driverVersion = '32.0.15.7242 (NVIDIA 572.42)'
  assert.match(s.renderHardware(), /32\.0\.15\.7242 \(NVIDIA 572\.42\)/)
  assert.doesNotMatch(s.renderHardware(), /550\.12|555\.55/)
  s.setupChecks = []
  s.hardware.driverVersion = '32.0.21001.9024'
  assert.match(s.renderHardware(), /32\.0\.21001\.9024/)
})

test('components group by plan and preserve each secondary action and inline progress', () => {
  const s = fixture()
  const html = s.renderRuntimes()
  assert.match(html, /id="runtime-section"[^]*Recommended for your GPU[^]*package-core[^]*Optional[^]*package-fx[^]*Needs repair[^]*Repair[^]*package-extra[^]*Not installed[^]*Install/)
  assert.doesNotMatch(html, /data-runtime="core"|data-runtime="all"|All recommended runtimes are verified/)
  assert.equal(html.match(/data-action="refresh-runtimes"/g)?.length, 1)
  assert.match(html, /class="card-head"[^]*data-action="refresh-runtimes"[^]*Verify all runtimes[^]*Recommended for your GPU/)
  for (const { id } of s.packages) {
    const row = html.split('id="package-' + id + '"')[1].split('</article>')[0]
    assert.ok(row.includes('id="progress-' + id + '"'))
    assert.match(row, /popover="auto"[^]*data-runtime="import"[^]*data-open-runtime-folder[^]*Open folder/)
    assert.doesNotMatch(row, /refresh-runtimes|Verify again/)
  }
  s.runtimeBusy = true
  assert.match(s.renderRuntimes(), /data-action="refresh-runtimes" disabled/)
})

test('Recheck all refreshes both inventories and never wipes a save result', async () => {
  const s = fixture()
  const calls = []
  s.refreshPcChecks = () => calls.push('pc')
  s.refreshRuntimes = () => calls.push('components')
  s.setupResults = { problem: 'previous', 'saves:one': 'imported' }
  s.setupBusy = 'saves-backup'
  await s.runSetupAction('setup-recheck')
  assert.deepEqual(calls, [])
  s.setupBusy = null
  await s.runSetupAction('setup-recheck')
  assert.deepEqual(calls, ['pc', 'components'])
  assert.deepEqual(s.setupResults, { 'saves:one': 'imported' })
})

test('confirmation shows exact slot identities, age, escaping and the scope of restore', () => {
  const s = fixture()
  const preview = { slots: 3, source: 'A & B', newest: 1712345000, currentNewest: 1712345500, older: true,
    replacedSlots: [{ profile: '<user>', title: 'game', name: 'slot-2' }] }
  const { body } = s.confirmSaveImport(preview)
  assert.match(body, /A &amp; B[^]*3 slots[^]*older than yours[^]*&lt;user&gt; \/ game \/ slot-2/)
  assert.ok(body.includes(s.saveDate(preview.newest)))
  assert.ok(body.includes(s.saveDate(preview.currentNewest)))
  const fresh = s.confirmSaveImport({ ...preview, older: false, replacedSlots: [] })
  assert.doesNotMatch(fresh.body, /older than yours/)
  assert.match(fresh.body, /No current slots will be replaced/)
  const restore = s.confirmSaveRestore({ slots: 1, created: 1, id: 'restore & undo' })
  assert.match(restore.body, /1 slot[^]*restore &amp; undo[^]*replaces all current saves/)
  const use = s.confirmUseFolder('C & D', { slots: 1, newest: 1712345500 }, { dataDir: '<other>', slots: 2, newest: 1712345000 })
  assert.match(use.body, /In use now[^]*C &amp; D[^]*1 slot[^]*After switching[^]*&lt;other&gt;[^]*2 slots[^]*Nothing is copied or moved/)
  assert.ok(use.body.includes(s.saveDate(1712345500)) && use.body.includes(s.saveDate(1712345000)))
  assert.match(s.confirmUseFolder('C', undefined, { dataDir: 'D', slots: 2, newest: 1 }).body, /In use now[^]*After switching/)
  for (const text of [body, fresh.body, restore.body]) {
    assert.doesNotMatch(text, /<user>/)
  }
})

test('PC Setup helper outcomes for a refused approval or a held lock are explained, never an unknown error', async () => {
  // The page imports browser modules; evaluate only this function.
  const { readFileSync } = await import('node:fs')
  const source = readFileSync(new URL('../src/pages/setup-review.ts', import.meta.url), 'utf8')
  const file = ts.createSourceFile('setup-review.ts', source, ts.ScriptTarget.Latest, true)
  const fn = file.statements.find(n => ts.isFunctionDeclaration(n) && n.name?.text === 'setupOutcomeText')
  assert.ok(fn, 'setupOutcomeText')
  const js = ts.transpileModule(fn.getText().replace(/^export /, ''), { compilerOptions: { target: ts.ScriptTarget.ES2022 } }).outputText
  const evaluated = runInNewContext(js + '\nsetupOutcomeText', { t, String })
  const setupOutcomeText = (...args) => ({ ...evaluated(...args) })
  const stale = setupOutcomeText('dxr', false, { outcome: 'stale', code: null })
  assert.deepEqual(setupOutcomeText('dxr', false, { outcome: 'notApproved', code: null }), stale)
  assert.deepEqual(setupOutcomeText('pagefile', true, { outcome: 'notApproved', code: null }), stale)
  const busy = setupOutcomeText('pagefile', false, { outcome: 'busy', code: null })
  assert.deepEqual(busy, { text: t('Another launcher operation is in progress'), error: true })
  for (const outcome of ['busy', 'notApproved']) {
    assert.doesNotMatch(setupOutcomeText('pagefile', false, { outcome, code: null }).text, /could not be started/)
  }
})

test('the shader folder fix only clears the setting and says the old folder was kept', async () => {
  const s = fixture()
  const calls = []
  s.invoke = async cmd => { calls.push(cmd) }
  s.refreshPcChecks = () => {}
  s.updateChrome = () => {}
  s.setNotice = text => calls.push(text)
  s.setupResults = {}
  s.setupChecks = [{ id: 'shader-folder', status: 'bad', fix: 'Use bundled shaders' }]
  s.changePath = async (key, value) => { calls.push([key, value].join('=')); return true }
  await s.runSetupAction('setup-apply-all')
  assert.ok(!calls.includes('shaderReplace='), 'never part of the bulk fix')
  calls.length = 0
  await s.runSetupAction('setup-shader-folder')
  await s.runSetupAction('setup-fix', { dataset: { fix: 'shader-folder' } })
  assert.equal(calls.length, 6)
  for (const start of [0, 3]) {
    assert.equal(calls.slice(start, start + 2).join(), 'check_bundled_shaders,shaderReplace=')
    assert.match(calls[start + 2], /old folder was kept/)
  }
  // The pack is checked again at the click, before the setting changes.
  calls.length = 0
  s.setupResults = {}
  s.invoke = async () => { throw 'The bundled shaders are not complete.' }
  await s.runSetupAction('setup-shader-folder')
  assert.deepEqual(calls, ['The bundled shaders are not complete.'])
  // A failed write says so, with its reason.
  calls.length = 0
  s.setupResults = {}
  s.invoke = async () => {}
  s.changePath = async () => { s.notice = { text: 'Disk full' }; return false }
  await s.runSetupAction('setup-shader-folder')
  assert.deepEqual(calls, ['The shader folder setting was not changed. Disk full'])
})

test('PC fixes wait for automatic install cleanup only when taking the installation lock', async () => {
  const s = fixture()
  const calls = []
  s.runtimeAuto = { async stop() { await Promise.resolve(); calls.push('stopped ' + s.setupBusy) }, settled() {} }
  s.invoke = async (cmd, args) => { calls.push(cmd + ' ' + args.id); return {} }
  s.refreshPcChecks = s.setNotice = s.updateChrome = s.el = () => {}
  s.setupChecks = ['gpupref', 'nvprofile', 'shaders', 'hags'].map(id => ({ id, fix: 'Fix' }))
  await s.runSetupAction('setup-apply-all')
  assert.deepEqual(calls.splice(0), ['stopped gpupref', 'pc_fix gpupref', 'stopped nvprofile', 'pc_fix nvprofile',
    'pc_fix hags'])
  await s.runSetupAction('setup-fix', { dataset: { fix: 'shaders' } })
  assert.deepEqual(calls.splice(0), ['stopped shaders', 'pc_fix shaders'])
  s.setupOutcomeText = () => ({ text: 'Done', error: false })
  s.confirmSetupPreview = () => false
  await s.reviewSetupChange('dxr', false)
  assert.deepEqual(calls.splice(0), ['pc_setup_preview dxr'])
  s.confirmSetupPreview = () => true
  for (const restore of [false, true]) {
    await s.reviewSetupChange('dxr', restore)
    assert.deepEqual(calls.splice(0), ['pc_setup_preview dxr', 'stopped dxr', 'pc_setup_apply dxr'])
  }
  await s.reviewSetupChange('pagefile', false)
  assert.deepEqual(calls, ['pc_setup_preview pagefile', 'pc_setup_apply pagefile'])
})


test('Native base install stays in existing System > Runtimes, uses explicit folder and backend consent', async () => {
  const s = fixture()
  assert.match(s.renderNativeBaseInstall(), /data-action="install-native-base"[^>]*disabled/)
  s.config.paths.gameDir = 'D:/Game'
  assert.doesNotMatch(s.renderNativeBaseInstall(), /data-action="install-native-base"[^>]*disabled/)
  assert.match(s.renderNativeBaseInstall(), /data-link="native-base-agility-license"/)
  assert.match(s.renderNativeBaseInstall(), /data-link="native-base-storage-license"/)
  assert.match(s.renderNativeBaseInstall(), /data-link="native-sr-amd-license"/)
  assert.match(s.renderRuntimes(), /Native prerequisites/)
  assert.doesNotMatch(s.renderNativeBaseInstall(), /data-process=|data-runtime=/)
  const calls = [], adopted = []
  s.updateChrome = s.renderPane = s.setNotice = () => {}
  s.open = async () => 'E:/Native'
  s.invoke = async (cmd, args) => {
    calls.push([cmd, JSON.parse(JSON.stringify(args))])
    return {root:'E:/Native',alreadyInstalled:false}
  }
  s.nativeBaseInstalled = root => adopted.push(root)
  s.setupBusy = 'other'
  await s.installNativeBase()
  assert.equal(calls.length, 0)
  s.setupBusy = null
  await s.runSetupAction('install-native-base')
  assert.deepEqual(calls, [['install_native_base', {root:'E:/Native'}]])
  assert.deepEqual(adopted, ['E:/Native'])
  assert.equal(s.setupBusy, null)
  assert.equal(s.runtimeProgress, undefined)
  // Backend OS dialog canceled: never adopt folder or persist acceptance.
  s.invoke = async () => null
  await s.installNativeBase()
  assert.deepEqual(adopted, ['E:/Native'])
  s.open = async () => null
  s.invoke = async () => { throw new Error('unexpected IPC') }
  await s.installNativeBase()
  assert.deepEqual(adopted, ['E:/Native'])
  s.nativeBaseSetupAllowed = () => false
  assert.match(s.renderNativeBaseInstall(), /data-action="install-native-base"[^>]*disabled/)
})

test('ordinary Native SR setup stays opt-in and sends no licence acceptance or input path through IPC', async () => {
  const s = fixture()
  assert.match(s.renderNativeSrOrdinary(), /data-action="prepare-native-sr-ordinary"[^>]*disabled/)
  assert.match(s.renderNativeSrOrdinary(), /data-link="native-sr-nvidia-license"/)
  assert.match(s.renderNativeSrOrdinary(), /data-link="native-sr-amd-license"/)
  assert.match(s.renderNativeSrOrdinary(), /data-link="native-provider-powershell7"/)
  s.config.paths.gameDir = 'D:/Game'
  s.nativeSrOrdinary = { setupEnabled: true, phase: 'review', managedProviderApproved: false, detail: 'Review personally' }
  assert.doesNotMatch(s.renderNativeSrOrdinary(), /data-action="prepare-native-sr-ordinary"[^>]*disabled/)
  assert.match(s.renderRuntimes(), /Local provider setup/)
  assert.equal((s.renderRuntimes().match(/data-action="prepare-native-sr-ordinary"/g) ?? []).length, 4)
  const calls = []
  s.updateChrome = s.renderPane = s.setNotice = () => {}
  s.open = async () => 'E:/PreparedNative'
  s.invoke = async (cmd, args) => {
    calls.push([cmd, JSON.parse(JSON.stringify(args))])
    return { setupEnabled: true, phase: 'prepared', detail: 'Exact local fixture only', managedProviderApproved: false }
  }
  s.runtimeBusy = true
  await s.prepareNativeSrOrdinary(false)
  assert.equal(calls.length, 0)
  s.runtimeBusy = false
  await s.prepareNativeSrOrdinary(false)
  assert.deepEqual(calls, [['prepare_native_sr_ordinary', { root: 'E:/PreparedNative', includeFsr2x: false }]])
  s.open = async () => null
  await s.prepareNativeSrOrdinary(true)
  assert.equal(calls.length, 1)
  assert.equal(s.setupBusy, null)
  s.open = async () => 'E:/PreparedNative'
  await s.runSetupAction('prepare-native-sr-ordinary', { dataset: { includeFsr: 'true' } })
  assert.deepEqual(calls[1], ['prepare_native_sr_ordinary', { root: 'E:/PreparedNative', includeFsr2x: true }])
  assert.equal(s.setupBusy, null)
  assert.equal(s.nativeSrOrdinary.managedProviderApproved, false)
  await s.runSetupAction('prepare-native-sr-ordinary', { dataset: { includeFsr: 'true', recipe: 'extendedDynamic' } })
  assert.deepEqual(calls[2], ['prepare_native_sr_ordinary', { root: 'E:/PreparedNative', includeFsr2x: true, recipe: 'extendedDynamic' }])
  assert.equal(s.nativeSrOrdinary.managedProviderApproved, false)
  const html = s.renderNativeSrOrdinary()
  assert.match(html, /Exact local files verified/)
  assert.doesNotMatch(html, /data-runtime=|data-process=/)
  s.nativeBaseSetupAllowed = () => false
  assert.match(s.renderNativeSrOrdinary(), /data-action="prepare-native-sr-ordinary"[^>]*disabled/)
  await s.prepareNativeSrOrdinary(true)
  assert.equal(calls.length, 3)
})

test('the two Native runtime actions reuse one selected root without opening a picker', async () => {
  const s = fixture()
  s.config.paths.gameDir = 'D:/Game'
  s.nativeSrOrdinary = { setupEnabled:true, phase:'review', detail:'Ready',managedProviderApproved:false }
  const calls = [], adopted = []
  let root = 'D:/Native', picks = 0
  s.nativeBaseSetupRoot = () => root
  s.nativeBaseInstalled = value => { adopted.push(value); root = value }
  s.updateChrome = s.renderPane = s.setNotice = () => {}
  s.open = async () => { picks++; return 'E:/Wrong' }
  s.invoke = async (cmd,args) => {
    calls.push([cmd, JSON.parse(JSON.stringify(args))])
    return cmd === 'install_native_base' ? {root:args.root,alreadyInstalled:true} :
      {setupEnabled:true,phase:'prepared',detail:'Prepared',managedProviderApproved:false}
  }
  assert.match(s.renderNativeBaseInstall(), /D:\/Native/)
  assert.match(s.renderNativeSrOrdinary(), /D:\/Native/)
  await s.installNativeBase()
  await s.prepareNativeSrOrdinary(true)
  assert.equal(picks,0)
  assert.deepEqual(calls,[['install_native_base',{root:'D:/Native'}],['prepare_native_sr_ordinary',{root:'D:/Native',includeFsr2x:true}]])
  assert.deepEqual(adopted,['D:/Native'])
  s.flushPendingWrites = async () => { root='E:/Different' }
  await s.prepareNativeSrOrdinary(true)
  assert.equal(calls.length,2,'cancel stale workspace rather than retarget')
  root=''
  s.flushPendingWrites = async () => {}
  s.open = async () => { picks++; return null }
  await s.installNativeBase()
  assert.equal(calls.length,2,'cancel selection before IPC')
  s.open = async () => { picks++; return 'F:/New' }
  await s.installNativeBase()
  await s.prepareNativeSrOrdinary(false)
  assert.equal(picks,2,'choose initial root once')
  assert.deepEqual(calls.slice(2),[['install_native_base',{root:'F:/New'}],['prepare_native_sr_ordinary',{root:'F:/New',includeFsr2x:false}]])
})