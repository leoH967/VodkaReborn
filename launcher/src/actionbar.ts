import { gameFileWarning } from './pages/play'
import { homeSummary } from './pages/home'
import { icons, pathsReady } from './controls'
import { firstRunPlayHint, firstRunReady } from './pages/first-run'
import { t } from './i18n'
import { updateShaderDrawer } from './pages/play'
import { playWhenDone, shadersReady } from './preparation'
import { el, formatDuration, tx } from './render'
import { state } from './state'
import { nativeSelected, nativeReady, nativeSummary, nativeCheckLabel, nativePrepared } from './pages/enginehook'
import { esc } from './ui'
import { updateMenu } from './updates'

function actionbar(): string {
  return `<footer class="actionbar">
    <button type="button" class="foot-status" id="foot-status" data-action="rail-status" title="${tx('Show details')}" hidden>
      <strong id="rail-status-text"></strong>
      <span id="rail-status-detail"></span>
    </button>
    ${updateMenu()}
    <div class="shader-progress" id="shader-progress" hidden>
      <div><span id="shader-pct" class="shader-pct">…</span><span id="shader-eta"></span></div>
      <div class="progress-track indeterminate" id="shader-track" role="progressbar" aria-label="${tx('Shader preparation progress')}">
        <div class="progress-fill" id="shader-fill"></div>
      </div>
    </div>
    <label id="play-after-label" hidden>
      <input type="checkbox" id="play-after">${tx('Play when done')}
    </label>
    <div class="key-hints" id="key-hints"></div>
    <div class="launch-group lens">
      <button type="button" class="btn primary btn-launch" id="topbar-launch" data-action="topbar-launch" disabled>
        ${icons.play}<span>${tx('Play')}</span>
      </button>
      <button type="button" class="btn primary" id="launch-more" popovertarget="launch-menu" aria-label="${tx('More launch options')}" title="${tx('More launch options')}">${icons.chevron}</button>
      <div class="action-menu" popover id="launch-menu" role="group" aria-label="${tx('More launch options')}">
        <button type="button" data-process="play">${icons.play}<span id="launch-now">${tx('Play now (may stutter)')}</span></button>
        <button type="button" data-action="prepare-play" id="prepare-play">${icons.shaders}${tx('Prepare & play')}</button>
        <button type="button" data-process="shaders" id="launch-prepare-only">${icons.shaders}<span id="launch-prepare-label">${tx('Prepare shaders only')}</span></button>
        <button type="button" id="launch-classic-options" data-jump-settings="game">${icons.settings}${tx('Launch options')}</button>
        <button type="button" id="launch-classic-mods" data-tab="Mods">${icons.mods}${tx('Mods')}</button>
        <button type="button" id="launch-native-options" data-tab="Native" hidden>${icons.settings}${tx('Native settings')}</button>
      </div>
    </div>
  </footer>`
}

/** What the launcher is doing, then the setup a Play click would use. */
function statusText(): [string, string] {
  const activity = activityText()
  if (activity) return [activity, '']
  if (!firstRunReady()) return [firstRunPlayHint(), '']
  if(nativeSelected())return [nativeCheckLabel(),nativeSummary()]
  const warning = gameFileWarning()
  if (warning) return [warning, [t('System'), t('Health')].join(' → ')]
  return [t('Ready to play'), homeSummary()]
}

function activityText(): string {
  if (state.stopping) return t('Stopping…')
  if (state.process?.active) {
    if (state.process.kind === 'profile') return t('NV Profile…')
    if (state.process.kind === 'shaders') return t('Preparing shaders')
    const start = state.telemetry.startedAt
    return t('Running · {0}', start ? formatDuration(Date.now() - start) : '00:00')
  }
  if (state.runtimeAuto?.canceling) return t('Canceling…')
  if (state.runtimeBusy || state.runtimeAuto?.active) {
    const progress = state.runtimeProgress
    if (!progress) return t('Installing runtimes…')
    const pkg = state.packages.find(item => item.id === progress.id)
    const label = state.starting && state.runtimeAuto?.active
      ? t('Installing… then starting')
      : t('Installing {0}…', pkg ? t(pkg.title) : progress.id)
    return progress.total && progress.total > 0
      ? label + ' · ' + Math.min(100, Math.round(progress.bytes * 100 / progress.total)) + '%'
      : label
  }
  return state.starting ? t('Starting…') : ''
}

function updateTopbarLiveChip(): void {
  const status = el('foot-status')
  if (!status) return
  const [title, detail] = statusText()
  status.hidden = false
  status.classList.toggle('is-ready', title === t('Ready to play'))
  status.title = detail || title
  el('rail-status-text')!.textContent = title
  el('rail-status-detail')!.textContent = detail.replace(/\d+×\d+/g, size => '⁦' + size + '⁩')
}

let focusAfterStart = false

function requestPlayAfterFocus(): void {
  focusAfterStart = true
}

function updateActionbar(): void {
  const main = el<HTMLButtonElement>('topbar-launch')
  if (!main) return
  const active = !!state.process?.active
  const native = nativeSelected()
  // This is only the caption: actual admission remains nativeReady() and
  // the candidate preflight confirmation. Reuse the localized status caption.
  const nativeLabel = native && nativeCheckLabel() === t('Validate & Start Test') ? t('Validate & Start Test') : t('Play Native')
  const playing = active && state.process?.kind === 'play'
  const preparing = active && state.process?.kind === 'shaders'
  // The Play handler joins an automatic download. Manual installs own the files exclusively.
  const joining = state.starting && !!state.runtimeAuto?.active && !state.runtimeAuto.canceling
  const blocked = state.editingProfile || state.stopping || (!joining && (state.starting || state.runtimeBusy)) ||
    state.updateInstalling || !!state.setupBusy || !!state.benchmarkActive
  const label = active
    ? state.stopping ? (playing ? t('Stopping…') : t('Canceling…')) : playing ? t('Stop game') : t('Cancel')
    : joining ? t('Cancel') + ' · ' + t('Play now') : state.starting ? t('Starting…') : native ? nativeLabel : t('Play Classic')
  main.innerHTML = `${active ? icons.stop : icons.play}<span>${esc(label)}</span>`
  main.classList.toggle('is-running', active)
  main.disabled = !!state.stopping || (active ? !!state.starting : !!blocked || !firstRunReady())
  if(!active&&native)main.disabled=!!blocked||!nativeReady()||!firstRunReady()
  main.title = !active && !firstRunReady() ? firstRunPlayHint() : ''

  const more = el<HTMLButtonElement>('launch-more')!
  more.hidden = active
  more.disabled = blocked
  more.classList.toggle('primary', !main.disabled)
  if (active) el('launch-menu')?.hidePopover()
  const now = el('launch-now')
  if (now) now.textContent = native ? nativeLabel : joining ? t('Cancel') + ' · ' + t('Play now') : shadersReady() ? t('Play Classic') : t('Play now (may stutter)')
  const preparePlay=el<HTMLButtonElement>('prepare-play')!
  preparePlay.hidden=native
  el('launch-classic-options')!.hidden=native
  el('launch-classic-mods')!.hidden=native
  el('launch-native-options')!.hidden=!native
  const prepareOnly=el<HTMLButtonElement>('launch-prepare-only')
  // Actual private review may offer Play without claiming a prepared stock cache.
  if(prepareOnly)prepareOnly.hidden=native&&nativeReady()&&!nativePrepared()
  el('launch-prepare-label')!.textContent=native ? t(nativePrepared()?'Prewarm shaders & pipelines (standard)':'Prepare native data') : t('Prepare shaders only')
  el<HTMLButtonElement>('prepare-play')!.disabled = !!state.runtimeBusy || !!state.runtimeAuto?.active || blocked || active || !firstRunReady() || !pathsReady('shaders', state.pathStates)
  el('shader-progress')!.hidden = !preparing
  el('play-after-label')!.hidden = !preparing || nativeSelected()
  const after = el<HTMLInputElement>('play-after')!
  after.checked = playWhenDone()
  after.disabled = nativeSelected() || !firstRunReady() || state.stopping
  // The launcher can receive the first process event before or after start returns.
  if (focusAfterStart && preparing && !after.disabled) {
    focusAfterStart = false
    if (document.activeElement === document.body || document.activeElement === more) after.focus()
  } else if (!state.starting && !playWhenDone()) {
    focusAfterStart = false
  }
  updateTopbarLiveChip()
  if (preparing) updateShaderDrawer()
}

export { actionbar, requestPlayAfterFocus, updateActionbar, updateTopbarLiveChip }
