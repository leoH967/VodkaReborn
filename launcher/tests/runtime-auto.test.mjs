import assert from 'node:assert/strict'
import test from 'node:test'
import { Script } from 'node:vm'
import ts from 'typescript'
import { runtimeHighlights, segmentedTitleControls } from '../src/controls.ts'
import { runtimePlan } from '../src/runtimePlan.ts'
import { launcherScript, statements } from './launcher-source.mjs'

// Exercise the real plan, scheduler, status/install IPC handlers and Play path.
// No launcher, network, file writes or wall-clock timers are used.
const names = ['eligible', 'candidates', 'automaticRuntimeIds', 'createRuntimeAuto', 'selectedRuntimes', 'settingValue',
  'isNvidiaGpu', 'vendor', 'installRuntimeIds', 'finishRuntimeInstall', 'refreshRuntimes', 'runRuntimeAction',
  'launchProcess', 'isBusyProcess', 'requiredSetupFailure', 'saveConfig', 'isLaunchModified']
const functions = statements.filter(node => ts.isFunctionDeclaration(node) && names.includes(node.name?.text))
assert.equal(functions.length, names.length)
const script = new Script(launcherScript(functions.map(node => node.getText().replace(/^export /, '')).join('\n')))
const tick = () => new Promise(resolve => setImmediate(resolve))

function fixture(missing = ['streamline']) {
  const timers = new Map()
  let serial = 0
  const launch = { dlssInt8: 'off', useMfgUnlocker: true, mfgUnlocker: '', autoRuntimes: true }
  const s = {
    nativeSelected:()=>false,
    calls: [], warnings: [], progress: [], batches: [], runtimeBusy: false, backendText: String, runtimeHighlights, runtimePlan,
    config: { launch, paths: { larpExe: 'fixture.exe' }, activeProfile: 'Default' },
    boot: { defaultLaunch: { ...launch }, platform: { agility: true, core: 'fixture.exe', runtimeDir: 'fixture' } },
    hardware: { vendorId: 0x10de, arch: 'ada' }, hardwarePending: false,
    runtimesChecked: true, runtimeRequest: 0, tab: 'Play', settingsLoaded: true,
    packages: ['classic-menu', 'agility', 'sdl', 'dlss', 'dlss-rr', 'dlss-latewarp', 'dlss-int8', 'dlss-nr', 'dlss-nr-compat',
      'fsr', 'xess', 'streamline', 'mfg'].map(id => ({ id, title: id, status: missing.includes(id) ? 'Missing' : 'Verified' })),
    values: { frame_generation: '2x' }, pendingSettingWrites: {}, configQueue: Promise.resolve(), savingCount: 0,
    structuredClone, updateSyncPill() {}, pathsReady: () => true, flushPendingWrites: async () => {}, telemetry: {},
    updateChrome() { s.progress.push(s.runtimeProgress?.id) },
    drawRuntimeProgress() {}, updateQuickGraphics() {}, updateFactsBar() {},
    t: (key, value) => key.replace('{0}', value),
    setNotice(text, error) {
      s.notice = text && { text, error }
      if (error) s.warnings.push(text)
    },
    window: {
      clearTimeout(id) { timers.delete(id) },
      setTimeout(fn, delay) { assert.ok(delay >= 1000 && delay <= 30000); timers.set(++serial, fn); return serial },
    },
    async fire() {
      assert.ok(timers.size <= 1)
      for (const [id, fn] of [...timers]) { timers.delete(id); fn() }
      await tick()
    },
    async invoke(command, args) {
      if (command === 'begin_runtime_batch') {
        assert.equal(args.automatic, !s.runtimeBusy)
        return ++serial
      }
      if (command === 'cancel_runtime_batch') {
        assert.equal(args.batch, s.batches.at(-1))
        s.cancel?.()
        return
      }
      s.calls.push(command === 'install_runtimes' ? args.id : command)
      if (command === 'runtime_status') return { packages: s.packages, mismatch: null }
      if (command === 'install_runtimes') {
        assert.equal(s.runtimeBusy, !args.automatic)
        if (args.automatic) {
          assert.ok(s.runtimeAuto.active)
          assert.ok(args.batch > 0)
          s.batches.push(args.batch)
        }
        assert.equal(s.runtimeProgress.id, args.id)
        await s.download?.(args)
        return s.packages.map(pkg => pkg.id === args.id ? { ...pkg, status: 'Verified' } : pkg)
      }
      if (command === 'save_config') { s.saved = args.config; return }
      assert.equal(command, 'start_process')
      assert.equal(s.runtimeBusy, false)
    },
  }
  script.runInNewContext(s)
  s.runtimeAuto = s.createRuntimeAuto()
  s.start = async () => { s.runtimeAuto.start(Promise.resolve()); await tick() }
  s.ids = trigger => Array.from(s.automaticRuntimeIds(trigger, s, s.selectedRuntimes().pending))
  return s
}

test('a pending build choice blocks startup and Play installs until the selection is confirmed', async () => {
  const s = fixture()
  s.coreMismatch = { launcherBuild: 'current', selectedBuild: 'older' }
  await s.start()
  await s.runtimeAuto.beforePlay()
  assert.deepEqual(s.calls, [])
  s.coreMismatch = undefined
  s.runtimeAuto.changed()
  await s.fire()
  assert.deepEqual(s.calls, ['streamline'])
})

test('all triggers preload applicable runtimes; NR and plugin variants remain hardware and opt-in scoped', () => {
  const s = fixture()
  s.packages.forEach(pkg => { pkg.status = 'Missing' })
  const ordinary = ['classic-menu','agility','sdl','dlss','dlss-rr','dlss-latewarp','fsr','xess','streamline']
  for (const trigger of ['startup','change','play']) assert.deepEqual(s.ids(trigger), [...ordinary,'mfg'])
  s.config.launch.useMfgUnlocker = false
  assert.deepEqual(s.ids('play'), ordinary)
  s.config.launch.mfgUnlocker = 'custom.dll'
  s.config.launch.useMfgUnlocker = true
  assert.deepEqual(s.ids('play'), ordinary)
  s.hardware.arch = 'ampere'
  assert.deepEqual(s.ids('play'), ordinary)
  s.values.neural_rendering = 'on'
  assert.ok(s.ids('play').includes('dlss-nr-compat'))
  assert.ok(!s.ids('play').includes('dlss-nr'))
  s.config.launch.dlssInt8 = 'm-int8'
  assert.ok(s.ids('play').includes('dlss-int8'))
  s.hardware.arch = 'blackwell'
  assert.ok(s.ids('play').includes('dlss-nr'))
  assert.ok(!s.ids('play').includes('dlss-nr-compat'))
  assert.ok(!s.ids('play').includes('dlss-int8'))
  s.hardware = { vendorId: 0x1002, arch: 'rdna3' }
  assert.deepEqual(s.ids('play'), ['classic-menu','agility','sdl','fsr','xess'])
  s.hardware = { vendorId: 0x8086, arch: 'arc' }
  assert.deepEqual(s.ids('play'), ['classic-menu','agility','sdl','fsr','xess'])
  s.config.linux = { fsr: '/custom' }
  s.boot.platform.agility = false
  assert.deepEqual(s.ids('startup'), ['classic-menu','sdl','xess'])
})

test('suppresses busy, unchecked and unavailable installs, including shader and game processes', () => {
  for (const guard of [{ runtimeBusy: true }, { setupBusy: 'checking' }, { updateInstalling: true },
    { runtimesChecked: false }, { runtimeLoading: true }, { hardwarePending: true }, { hardware: undefined },
    ...['play', 'shaders'].map(kind => ({ process: { active: true, kind } }))]) {
    const s = Object.assign(fixture(), guard)
    for (const trigger of ['startup', 'change', 'play']) assert.deepEqual(s.ids(trigger), [])
  }
  const s = fixture()
  s.starting = true
  assert.deepEqual(s.ids('startup'), [])
  assert.deepEqual(s.ids('play'), ['streamline'])
  s.config.paths.larpExe = ''
  assert.deepEqual(s.ids('play'), [])
})

test('startup waits for the selection, tracks progress and skips verified packages', async () => {
  const s = fixture(['dlss', 'streamline'])
  let release
  s.runtimeAuto.start(new Promise(resolve => { release = resolve }))
  await tick()
  assert.deepEqual(s.calls, [])
  release()
  await tick()
  assert.deepEqual(s.calls, ['dlss', 'streamline'])
  assert.deepEqual(s.progress, ['dlss', 'streamline', undefined])
  assert.equal(s.batches.length, 2)
  assert.equal(new Set(s.batches).size, 1)
  assert.deepEqual(s.ids('play'), [])
  assert.equal(s.notice, undefined)
})

test('the launcher-wide opt-out neither forks Default nor installs, and re-enabling schedules pending IDs', async () => {
  const s = fixture()
  s.config.launch.autoRuntimes = false
  await s.start()
  await s.saveConfig()
  assert.equal(s.saved.activeProfile, 'Default')
  assert.equal(s.saved.launch.autoRuntimes, false)
  await s.fire()
  await s.launchProcess('play')
  assert.deepEqual(s.calls, ['save_config', 'start_process'])
  s.config.launch.autoRuntimes = true
  await s.saveConfig()
  await s.fire()
  assert.deepEqual(s.calls.slice(-2), ['save_config', 'streamline'])
})

test('rapid edits coalesce, stale selections are skipped and one change can land mid-install', async () => {
  const s = fixture(['dlss-nr-compat', 'dlss-int8'])
  s.values.neural_rendering = 'off'
  await s.start()
  s.values.neural_rendering = 'on'
  s.runtimeAuto.changed()
  s.values.neural_rendering = 'on'
  s.runtimeAuto.changed()
  let release
  s.download = ({ id }) => id === 'dlss-nr-compat' && new Promise(resolve => { release = resolve })
  await s.fire()
  assert.deepEqual(s.calls, ['dlss-nr-compat'])
  s.hardware.arch = 'ampere'
  s.runtimeAuto.changed()
  s.config.launch.dlssInt8 = 'auto-precision'
  s.runtimeAuto.changed()
  await s.fire()
  release()
  await tick()
  assert.deepEqual(s.calls, ['dlss-nr-compat', 'dlss-int8'])
  assert.equal(s.runtimeBusy, false)
})

test('offline failure includes the reason and suppresses automatic retries until selection changes', async () => {
  const s = fixture()
  s.download = () => { throw new Error('offline') }
  await s.start()
  assert.deepEqual(s.calls, ['streamline', 'runtime_status'])
  assert.equal(s.warnings.length, 1)
  assert.match(s.warnings[0], /DLSS Frame Gen.*System.*offline/)
  assert.equal(s.runtimeAuto.manages('streamline'), false)
  s.values.gamma = '1.1'
  s.runtimeAuto.changed()
  await s.fire()
  assert.equal(s.calls.length, 2)
  await s.launchProcess('play')
  await s.launchProcess('play')
  assert.deepEqual(s.calls.slice(2), ['start_process', 'start_process'])
  assert.equal(s.warnings.length, 1)
  s.hardware.gpu = 'RTX 4080'
  s.runtimeAuto.changed()
  await s.fire()
  assert.deepEqual(s.calls.slice(4), ['streamline', 'runtime_status'])
  s.download = undefined
  await s.runRuntimeAction('streamline')
  assert.equal(s.calls.at(-1), 'streamline')
  assert.deepEqual(s.ids('play'), [])
})

test('Play drains the debounce before launch and respects a setup failure arriving during download', async () => {
  for (const failed of [false, true]) {
    const s = fixture(['dlss-nr-compat'])
    s.values.neural_rendering = 'off'
    s.boot.platform.requiredChecks = ['setup']
    s.setupChecks = []
    await s.start()
    s.values.neural_rendering = 'on'
    s.runtimeAuto.changed()
    let release
    s.download = () => new Promise(resolve => { release = resolve })
    const play = s.launchProcess('play')
    await tick()
    assert.deepEqual(s.calls, ['dlss-nr-compat'])
    if (failed) s.setupChecks.push({ id: 'setup', status: 'bad' })
    release()
    await play
    await s.fire()
    assert.deepEqual(s.calls, failed ? ['dlss-nr-compat'] : ['dlss-nr-compat', 'start_process'])
  }
})

test('Play joins a background download and does not retry the same failure', async () => {
  const s = fixture()
  let reject
  s.download = () => new Promise((_, fail) => { reject = fail })
  await s.start()
  const play = s.launchProcess('play')
  await tick()
  assert.deepEqual(s.calls, ['streamline'])
  reject(new Error('offline'))
  await play
  assert.deepEqual(s.calls, ['streamline', 'runtime_status', 'start_process'])
  assert.equal(s.warnings.length, 1)
  assert.equal(s.runtimeBusy, false)
})

test('an edit during a long Play download installs the new selection once before starting', async () => {
  const s = fixture(['dlss-nr-compat', 'dlss-int8'])
  s.values.neural_rendering = 'off'
  await s.start()
  s.values.neural_rendering = 'on'
  let release
  s.download = ({ id }) => id === 'dlss-nr-compat' && new Promise(resolve => { release = resolve })
  const play = s.launchProcess('play')
  await tick()
  s.hardware.arch = 'ampere'; s.config.launch.dlssInt8 = 'auto-precision'
  s.runtimeAuto.changed()
  await s.fire()
  release()
  await play
  assert.deepEqual(s.calls, ['dlss-nr-compat', 'dlss-int8', 'start_process'])
})

test('manual installs remain available after opt-out and a late reply cannot replace a new folder’s status', async () => {
  const s = fixture(['streamline', 'dlss-nr'])
  s.config.launch.autoRuntimes = false
  await s.start()
  let release
  s.download = ({ automatic }) => {
    assert.equal(automatic, false)
    return new Promise(resolve => { release = resolve })
  }
  const manual = s.runRuntimeAction('dlss-nr')
  s.config.paths.larpExe = 'another.exe'
  s.runtimeRequest++
  release()
  await manual
  assert.deepEqual(s.calls, ['dlss-nr'])
  assert.equal(s.packages.find(pkg => pkg.id === 'dlss-nr').status, 'Missing')
  assert.equal(s.runtimeProgress, undefined)
})

test('a package the player replaced (installed but unverified) is never installed automatically', async () => {
  const s = fixture([])
  s.packages.find(pkg => pkg.id === 'streamline').status = 'Installed'
  for (const trigger of ['startup', 'change', 'play']) assert.deepEqual(s.ids(trigger), [])
  await s.start()
  await s.runtimeAuto.beforePlay()
  assert.ok(!s.calls.includes('streamline'))
})

test('a verification result that lands before the save does not swallow the settings change', async () => {
  const s = fixture([])
  s.values.neural_rendering = 'off'
  await s.start()
  s.packages.find(pkg => pkg.id === 'dlss-nr-compat').status = 'Missing'
  s.values.neural_rendering = 'on'
  s.runtimeAuto.settled()
  s.runtimeAuto.changed()
  await s.fire()
  assert.deepEqual(s.calls.filter(id => id === 'dlss-nr-compat'), ['dlss-nr-compat'])
})

test('a change made while the game runs waits and installs once the game exits', async () => {
  const s = fixture([])
  s.values.neural_rendering = 'off'
  await s.start()
  s.process = { active: true, kind: 'play' }
  s.packages.find(pkg => pkg.id === 'dlss-nr-compat').status = 'Missing'
  s.values.neural_rendering = 'on'
  s.runtimeAuto.changed()
  await s.fire()
  assert.ok(!s.calls.includes('dlss-nr-compat'))
  s.process = { active: false, kind: 'play' }
  s.runtimeAuto.settled()
  await tick()
  await tick()
  assert.deepEqual(s.calls.filter(id => id === 'dlss-nr-compat'), ['dlss-nr-compat'])
})

test('a change made during a PC fix, mod action or profile edit waits and installs once it ends', async () => {
  for (const busy of ['setupBusy', 'modsBusy', 'editingProfile']) {
    const s = fixture([])
    s.values.neural_rendering = 'off'
    await s.start()
    s[busy] = busy === 'setupBusy' ? 'nvprofile' : true
    s.packages.find(pkg => pkg.id === 'dlss-nr-compat').status = 'Missing'
    s.values.neural_rendering = 'on'
    s.runtimeAuto.changed()
    await s.fire()
    assert.ok(!s.calls.includes('dlss-nr-compat'), busy)
    s[busy] = busy === 'setupBusy' ? null : false
    s.runtimeAuto.settled()
    await tick()
    await tick()
    assert.deepEqual(s.calls.filter(id => id === 'dlss-nr-compat'), ['dlss-nr-compat'], busy)
  }
})

test('Play now cancels a joined download, waits for cleanup, and launches just once', async () => {
  for (const background of [true, false]) {
    const s = fixture(['dlss', 'streamline'])
    let release
    let canceled = false
    s.download = () => new Promise((_, reject) => { release = () => reject(new Error('canceled')) })
    s.cancel = () => { canceled = true }
    if (background) await s.start()
    const play = s.launchProcess('play')
    await tick()
    assert.ok(s.runtimeAuto.active)
    assert.equal(s.runtimeBusy, false)
    await s.runRuntimeAction('streamline')
    const skip = s.launchProcess('play')
    await tick()
    assert.equal(canceled, true)
    assert.deepEqual(s.calls, ['dlss'])
    release()
    await Promise.all([play, skip])
    assert.deepEqual(s.calls, ['dlss', 'start_process'])
    assert.deepEqual(s.warnings, [])
    assert.equal(s.runtimeAuto.active, undefined)
    s.download = undefined
    await s.launchProcess('play')
    assert.deepEqual(s.calls.slice(-3), ['dlss', 'streamline', 'start_process'])
  }
})

test('a new core verifies and installs after an earlier failure with the same selection', async () => {
  const s = fixture()
  s.download = () => { throw new Error('offline') }
  await s.start()
  s.config.paths.larpExe = 'another.exe'
  s.runtimesChecked = false
  s.download = undefined
  await s.refreshRuntimes(false)
  await s.fire()
  assert.deepEqual(s.calls, ['streamline', 'runtime_status', 'runtime_status', 'streamline'])
  assert.notEqual(s.batches[0], s.batches[1])
})

test('busy installs stay automatic and retry after contention clears without warning or a tight loop', async () => {
  const s = fixture()
  s.download = () => { throw { kind: 'busy' } }
  await s.start()
  s.runtimeAuto.settled()
  assert.deepEqual(s.calls, ['streamline'])
  assert.equal(s.runtimeAuto.manages('streamline'), true)
  await s.fire()
  assert.deepEqual(s.calls, ['streamline', 'streamline'])
  s.setupBusy = 'gpupref'
  await s.fire()
  s.setupBusy = null
  s.process = { active: true, kind: 'play' }
  await s.fire()
  assert.deepEqual(s.calls, ['streamline', 'streamline'])
  s.process.active = false
  s.download = undefined
  s.runtimeAuto.settled()
  await tick()
  assert.deepEqual(s.calls, ['streamline', 'streamline', 'streamline'])
  assert.deepEqual(s.warnings, [])
  assert.deepEqual(s.ids('change'), [])
})

test('external Play cancellation silently defers automatic packages until the game exits', async () => {
  const s = fixture()
  s.download = () => {
    s.process = { active: true, kind: 'play' }
    throw { kind: 'cancelled' }
  }
  await s.start()
  assert.deepEqual(s.calls, ['streamline'])
  assert.equal(s.runtimeAuto.manages('streamline'), true)
  assert.deepEqual(s.warnings, [])
  s.process.active = false
  s.download = undefined
  s.runtimeAuto.settled()
  await tick()
  assert.deepEqual(s.calls, ['streamline', 'streamline'])
  assert.notEqual(s.batches[0], s.batches[1])
  assert.deepEqual(s.ids('change'), [])
})

test('an automatic batch exposes the queued selection until the download finishes', async () => {
  const s = fixture(['dlss', 'streamline', 'dlss-nr'])
  let release
  s.download = ({ id }) => id === 'dlss' && new Promise(resolve => { release = resolve })
  await s.start()
  assert.deepEqual([...s.runtimeAuto.queuedIds], ['dlss', 'streamline'])
  assert.equal(s.runtimeAuto.manages('dlss-nr'), false)
  release()
  await s.runtimeAuto.active
  assert.deepEqual([...s.runtimeAuto.queuedIds], [])
})

test('manual install all shares one manual deadline across IPC calls', async () => {
  const s = fixture(['dlss', 'streamline'])
  s.config.launch.autoRuntimes = false
  const batches = []
  s.download = ({ batch }) => batches.push(batch)
  await s.runRuntimeAction('all')
  assert.deepEqual(s.calls, ['dlss', 'streamline'])
  assert.ok(batches[0] > 0)
  assert.equal(batches[0], batches[1])
})

test('upgraded Classic installations repair the missing pinned menu before Play regardless of GPU', async () => {
  for (const vendorId of [0x10de, 0x1002, 0x8086]) {
    const s = fixture(['classic-menu'])
    s.hardware = { vendorId, arch: vendorId === 0x10de ? 'ada' : 'unknown' }
    let release
    s.download = ({ id }) => {
      assert.equal(id, 'classic-menu')
      return new Promise(resolve => { release = resolve })
    }
    await s.start()
    const play = s.launchProcess('play')
    await tick()
    assert.deepEqual(s.calls, ['classic-menu'])
    release()
    await play
    assert.deepEqual(s.calls, ['classic-menu', 'start_process'])
  }
  const s = fixture([])
  s.packages.find(p => p.id === 'classic-menu').status = 'Installed'
  await s.start()
  await s.launchProcess('play')
  assert.deepEqual(s.calls, ['start_process'])
})