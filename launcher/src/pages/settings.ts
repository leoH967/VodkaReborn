import { prepareRow, rowShortcut, showRow, syncPicker } from './settings/selector'
import { parents, settingsSections } from './settings/sections'
import { profileLabel, renderProfileControls } from '../profiles'
import { settingCopy } from './settings/copy'
import { pinKeys } from '../runner-settings'
import { int8Advice, presetAdvice, suggestInt8 } from '../budget'
import { fitBadges, icons, launchFields, outputSize, resolutionChoices, resolutionForAspect, settingsTabs } from '../controls'
import { currentFit, renderFitBar, renderHardwarePanel } from '../vram-fit'
import { chosenDisplay, gameDisplayOptions, refreshDisplays } from '../displays'
import { setNotice, updateSyncPill } from '../feedback'
import { t } from '../i18n'
import { saveConfig, saveTitleSetting } from '../persistence'
import {
  el, focusPath, formatChoiceLabel, formatSliderReadout, launchChoiceLabel, neuralRenderingWarning,
  replaceContent, runtimeNote, selectedFrameGenProvider, settingValue, tx,
} from '../render'
import { state } from '../state'
import type { LaunchOptions, SettingsTab } from '../types'
import { esc } from '../ui'
import { type Page, views } from '../views'
import { drawGraphicsTop, showPreset } from './settings/graphics-top'
import { watchPadLook } from './remap'
import { renderDlssRuntimeCallouts } from './settings/presets'
import { renderNativeLauncherGlobals, renderSection } from './settings/rows'
import { mountHotkeys, refreshMountedHotkeys, renderHotkeysPage, unmountHotkeys } from './settings/hotkeys'
import { nativeHome, nativeSelected, mountNativeHome, mountRendererChoice, rendererChoice, updateNativeCard } from './enginehook'
import { legacyShortcutScope, legacyShortcutState, refreshLegacyShortcutAuthority } from './settings/legacy-shortcuts'
import { filterRow, highlighted, searchTerms } from './settings/search'
import { changedSettings } from './settings/defaults'
import './settings/settings.css'
import { mountNativePresentation, unmountNativePresentation } from './settings/native-main-presentation'

export { resetActiveSettingsTab, resetSetting } from './settings/defaults'

export { flushPendingWrites } from '../flush'

function nrPixels(key: string, readout: HTMLElement): void {
  if (key !== 'neural_rendering_min' && key !== 'neural_rendering_max') return
  const { console, resolution, ultrawide } = state.config.launch
  const height = Number(outputSize(console, resolution, state.hardware, ultrawide).split('x')[1])
  const percentage = Number.parseInt(readout.textContent || '', 10)
  if (height && Number.isFinite(percentage)) readout.textContent = `≈ ${Math.round(height * percentage / 100)}p (${readout.textContent})`
}

function syncSliderInPlace(key: string): void {
  const current = settingValue(key)
  const slider = document.querySelector<HTMLInputElement>(`input[data-slider="${CSS.escape(key)}"]`)
  if (!slider) return
  // Keep pointer capture during input. On commit rebuild dependent controls and
  // filters, restoring the range by its stable ID through replaceContent.
  slider.onchange = refreshSettingsViewPreservingFocus
  const sl = formatSliderReadout(key, current)
  slider.value = String(sl.index)
  slider.setAttribute('aria-valuetext', sl.text)
  slider.style.setProperty('--fill', `${sl.pct}%`)
  slider.classList.toggle('is-default', sl.isDefault)
  const readout = el('slider-readout-' + key)
  if (readout) {
    readout.textContent = sl.text
    if (key.startsWith('neural_rendering_')) nrPixels(key, readout)
    readout.classList.toggle('is-default', sl.isDefault)
  }
  syncSettingsCounts()
  const row = slider.closest<HTMLElement>('.setting-row.focused')
  if (row) showRow(row)
}

function refreshSettingsViewPreservingFocus(): void {
  if (state.tab === 'Play') {
    views.updateQuickGraphics()
    return
  }
  if (state.tab !== 'Settings') return
  drawSettingsTabContent()
}

// A manual multiplier/generator change selects its provider. Leave an explicit
// unlocker opt-out alone when the player changes unrelated settings. Off, FSR
// and XeSS need no provider and keep the choice for the next switch to DLSS.
function saveSegmentedSetting(key: string, value: string): void {
  saveTitleSetting(key, value)
  if (key !== 'frame_generation' && key !== 'frame_generator') return
  if (state.hardwarePending || !state.hardware || state.hardware.arch === 'unknown') return
  const provider = selectedFrameGenProvider()
  if (provider === 'none') return
  const unlock = provider === 'unlocker'
  if (state.config.launch.useMfgUnlocker === unlock) return
  state.config.launch.useMfgUnlocker = unlock
  void saveConfig().catch(() => undefined)
}

function setLaunchOptionValue(key: keyof LaunchOptions, value: string | boolean | number | null): void {
  const before = key === 'dlssInt8' ? selectedFrameGenProvider() : undefined
  Object.assign(state.config.launch, { [key]: value })
  if (before) {
    const after = selectedFrameGenProvider()
    if (before !== after && after !== 'none') state.config.launch.useMfgUnlocker = after === 'unlocker'
  }
  if (key === 'gameDisplay') {
    state.config.launch.gameDisplayName = chosenDisplay()?.name ?? ''
    void refreshDisplays()
  }
  const field = launchFields.find(f => f.key === key)
  const label = key === 'resolution' ? t('Resolution') : t(field?.label ?? key)
  const choice = field?.choices?.find(([id]) => id === String(value))
  const valStr = key === 'gameDisplay' ? gameDisplayOptions().find(([id]) => id === value)?.[1] ?? ''
    : choice ? launchChoiceLabel(choice[1])
    : typeof value === 'boolean' ? (value ? t('On') : t('Off'))
    : value == null ? t('Default') : formatChoiceLabel(String(value))
  void saveConfig(`${label}: ${valStr}`).catch(() => undefined)
  refreshSettingsViewPreservingFocus()
}

function handleLaunchInput(target: HTMLInputElement | HTMLSelectElement, key: keyof LaunchOptions | 'aspectRatio'): void {
  if (!target.reportValidity()) return
  if (key === 'aspectRatio') {
    const size = resolutionForAspect(target.value, state.config.launch, resolutionChoices(state.definitions), state.hardware)
    setLaunchOptionValue('resolution', size)
    return
  }
  const field = launchFields.find(f => f.key === key)
  let value: string | boolean | number | null = target.value
  if (target instanceof HTMLInputElement) {
    if (target.type === 'checkbox') value = target.checked
    else if (target.type === 'number') value = target.value === '' ? null : target.valueAsNumber
  } else if (key === 'subrenderWorkers') {
    value = Number(target.value)
  }
  if (
    typeof value === 'number' &&
    (!Number.isFinite(value) || (field?.control === 'integer' && !Number.isSafeInteger(value)))
  ) {
    setNotice(t('Enter a valid number for {0}.', t(field?.label ?? key)), true)
    return
  }
  setLaunchOptionValue(key, value)
}

function categoryIcon(id: string): string {
  const paths: Record<string, string> = {
    neural_rendering: 'M5 5h14v14H5zM9 9h6v6H9zM8 2v3m4-3v3m4-3v3M8 19v3m4-3v3m4-3v3M2 8h3m-3 4h3m-3 4h3M19 8h3m-3 4h3m-3 4h3',
    asyncCompute: 'M4.5 20a10 10 0 1 1 15 0M12 14l5-6M12 4v2M4 12h2m12 0h2M6 6l1.4 1.4M11 14a1 1 0 1 1 2 0a1 1 0 1 1-2 0',
    controller_speaker: 'M2 9h4l6-5v16l-6-5H2zM16 8a6 6 0 0 1 0 8M19 5a10 10 0 0 1 0 14',
    graphics: 'M12 22A10 10 0 1 1 22 12c0 5-7 1-9 4-1.8 2.1 3 6-1 6ZM7 11a.8.8 0 1 1-1.6 0 .8.8 0 0 1 1.6 0M10 7a.8.8 0 1 1-1.6 0 .8.8 0 0 1 1.6 0M15 6.5a.8.8 0 1 1-1.6 0 .8.8 0 0 1 1.6 0M19 10a.8.8 0 1 1-1.6 0 .8.8 0 0 1 1.6 0',
    display: 'M4 4h16q2 0 2 2v10q0 2-2 2H4q-2 0-2-2V6q0-2 2-2ZM12 18v3m-4 0h8',
    controls: 'M8 6h8c3 0 4 2 5 7l.6 3c.7 4-2 5-4.3 2l-1.9-2.5H8.6L6.7 18c-2.3 3-5 2-4.3-2l.6-3C4 8 5 6 8 6Zm-2 5h4m-2-2v4m7-1h.1m2-2h.1',
    game: 'M4 5q0-2 2-2h12q2 0 2 2v14q0 2-2 2H6q-2 0-2-2zM10 8l5 4-5 4z',
    launcher: 'M3 5q0-2 2-2h14q2 0 2 2v14q0 2-2 2H5q-2 0-2-2zM3 9h18M9 9v12',
    advanced: 'M3 6h9m4 0h5M3 12h3m4 0h11M3 18h11m4 0h3M12 6a2 2 0 1 0 4 0 2 2 0 1 0-4 0M6 12a2 2 0 1 0 4 0 2 2 0 1 0-4 0m4 6a2 2 0 1 0 4 0 2 2 0 1 0-4 0',
  }
  return `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${paths[id]}"/></svg>`
}


type NativeSettingsCategory = 'display' | 'graphics' | 'controls' | 'advanced' | 'launcher'
const nativeSettingsCategories: NativeSettingsCategory[] = ['display','graphics','controls','advanced','launcher']
let nativeSettingsCategory: NativeSettingsCategory = 'graphics'
function nativeCategory(section: SettingsTab): NativeSettingsCategory {
  if (section === 'hotkeys' || section === 'keybinds' || section === 'buttons') return 'controls'
  if (section === 'experimental') return 'advanced'
  if (section === 'version') return 'launcher'
  return nativeSettingsCategories.includes(section as NativeSettingsCategory) ? section as NativeSettingsCategory : 'graphics'
}
function settingsRendererChoice(): string {
  if (state.config?.linux) return ''
  return '<div class="settings-renderer-choice"><p class="setting-desc" id="renderer-heading">'+tx('Switch renderer')+'</p>'+rendererChoice()+'</div>'
}
function nativeCategoryLabel(id: NativeSettingsCategory): string {
  return id === 'launcher' ? 'Appearance' : settingsTabs.find(item => item.id === id)?.label ?? 'Settings'
}
function renderNativeMainSettings(): string {
  const categories = nativeSettingsCategories.map(id =>
    '<button type="button" role="tab" class="tab" id="category-'+id+'" aria-controls="settings-content" data-settings-tab="'+id+'">'+
    categoryIcon(id)+'<span>'+tx(nativeCategoryLabel(id))+'</span></button>').join('')
  return '<div class="settings-shell native-main-settings"><div class="tabs lens">'+
    '<div class="tab-track" role="tablist" aria-orientation="vertical" aria-label="'+tx('Settings categories')+'">'+categories+'</div><div class="grow"></div>'+
    settingsRendererChoice()+'</div><div class="settings-workspace lens"><header class="settings-heading">'+
    '<h1 id="settings-title">'+tx(nativeCategoryLabel(nativeSettingsCategory))+'</h1>'+
    '<div id="native-settings-tools"><div class="search-wrap"><span class="search-icon">'+icons.search+'</span>'+
    '<input type="search" class="input" id="native-settings-search" placeholder="'+tx('Search settings')+'…" autocomplete="off" spellcheck="false" aria-label="'+tx('Search settings')+'">'+
    '<button type="button" class="search-clear" id="native-settings-clear" aria-label="'+tx('Clear search')+'" hidden>'+icons.close+'</button></div>'+
    '<div id="section-jump" class="select-wrap" hidden><select class="select-native" id="native-settings-jump" aria-label="'+tx('Jump to section')+'"></select></div></div>'+
    '<span class="native-renderer-caption">'+tx('Native')+'</span>'+
    '</header><div class="settings-layout"><div class="settings-scroll" id="settings-scroll">'+
    '<p class="experimental-warning native-settings-warning" id="native-settings-warning" role="note">'+tx('Highly experimental. Expect bugs, graphical glitches and possible crashes. Use Classic for a more stable experience.')+'</p>'+
    '<p id="native-settings-empty" class="native-settings-empty" role="status" hidden></p>'+
    '<div class="settings-content" id="settings-content" role="tabpanel"></div><span class="sync-pill" id="settings-sync-pill" role="status"></span>'+
    '</div><aside class="inspector" id="native-settings-inspector" hidden><div class="frost setting-details"><div id="native-row-info" aria-live="polite"></div></div>'+
    '<div id="native-hardware-info"></div></aside></div></div></div>'
}
function syncNativeSettingsNavigation(): void {
  for (const item of document.querySelectorAll<HTMLButtonElement>('.native-main-settings [data-settings-tab]')) {
    const active = item.dataset.settingsTab === nativeSettingsCategory
    item.tabIndex = active ? 0 : -1; item.setAttribute('aria-selected', String(active))
  }
}
function drawNativeMainSettings(): void {
  unmountNativePresentation()
  const host = el('settings-content')
  if (!host) return
  const page = host.closest('.native-main-settings')
  if (!page) return
  host.dataset.nativeSection = nativeSettingsCategory
  host.setAttribute('aria-labelledby', 'category-'+nativeSettingsCategory)
  const title = el('settings-title')
  if (title) title.textContent = t(nativeCategoryLabel(nativeSettingsCategory))
  if (nativeSettingsCategory === 'controls') {
    replaceContent(host, renderHotkeysPage())
    mountHotkeys(host, 'native')
  } else {
    unmountHotkeys()
    if (nativeSettingsCategory === 'launcher') replaceContent(host, renderNativeLauncherGlobals())
    else {
      // The Quick Settings and Main Settings views are different presentations
      // of the very same controls, singleton Native options, readiness and apply
      // path. No Classic values or second Native defaults are involved.
      replaceContent(host, nativeHome(false))
      mountNativeHome()
    }
  }
  syncNativeSettingsNavigation()
  updateNativeCard()
  mountNativePresentation(host, nativeSettingsCategory)
  updateSyncPill()
  views.updateChrome()
}

function renderSettings(): string {
  if (nativeSelected()) return renderNativeMainSettings()
  const tab = (id: SettingsTab, caption?: string) => {
    const item = settingsTabs.find(tab => tab.id === id)
    return item ? `<button type="button" role="tab" class="tab" id="category-${id}"
      aria-controls="settings-content" data-settings-tab="${id}">${categoryIcon(id)}<span>${tx(caption || item.label)}</span></button>` : ''
  }
  return `<div class="settings-shell">
    <div class="tabs lens">
      <div class="tab-track" role="tablist" aria-orientation="vertical" aria-label="${tx('Settings categories')}">
        ${tab('display')}${tab('graphics')}
        ${tab('controls')}
        ${tab('game')}${tab('advanced')}${tab('launcher', 'Appearance')}
      </div>
      <div class="grow"></div>
      ${settingsRendererChoice()}
      <button type="button" class="btn sm" id="changed-filter" data-action="changed-filter" aria-pressed="${state.changedOnly}">
        ${tx('Show changed')} <b id="changed-count"></b>
      </button>
      <button class="pf" popovertarget="settings-profile-bar" aria-label="${tx('Manage profiles')}" title="${tx('Settings profile')}">
        ${icons.profile}<bdi id="profile-caption">${esc(profileLabel(state.config.activeProfile))}</bdi>${icons.chevron}
      </button>
      <div popover id="settings-profile-bar">${renderProfileControls()}</div>
    </div>
    <div class="settings-workspace lens">
      <header class="settings-heading">
        <h1 id="settings-title"></h1>
        <div class="search-wrap">
          <span class="search-icon">${icons.search}</span>
          <input type="text" class="input" id="setting-search" value="${esc(state.search)}"
            placeholder="${tx('Search settings')}…" autocomplete="off" spellcheck="false"
            aria-label="${tx('Search settings')}" aria-keyshortcuts="/ Control+k Control+f">
          <button type="button" class="search-clear" id="search-clear" data-action="clear-search" aria-label="${tx('Clear search')}">${icons.close}</button>
        </div>
        <div id="section-jump" class="select-wrap" hidden></div>
        <div id="vram-card" hidden></div>
      </header>
      <div class="settings-layout">
        <div class="settings-scroll" id="settings-scroll">
          <div id="breadcrumb"></div>
          <div id="topbar-meta" class="settings-note"></div>
          <div class="settings-content" id="settings-content"></div>
        </div>
        <aside class="inspector">
        <div class="frost setting-details">
          <div id="row-info"></div>
        </div>
        <span id="row-announcement" class="spoken-value" aria-live="polite" aria-atomic="true"></span>
        <p id="next-launch" hidden>${tx('Applies on next launch')}</p>
        <div class="settings-tools">
          <button type="button" class="btn sm ghost" id="reset-tab-btn" data-action="reset-tab">${tx('Reset section')}</button>
          <button type="button" class="btn sm ghost" id="reload-ini" data-action="reload-settings" hidden>${tx('Reload INI')}</button>
          <span class="sync-pill" id="settings-sync-pill" role="status"></span>
        </div>
        <div id="hardware-info"></div>
        <div id="graphics-top" hidden></div>
        <div id="inspector-notes"></div>
      </aside>
    </div>
    </div>
  </div>`
}

export function syncSettingsCounts(): void {
  if (nativeSelected()) { syncNativeSettingsNavigation(); return }
  if (!el('settings-content')) return
  const sections = settingsSections(state.definitions.values(), state.config?.linux ? pinKeys : [])
  const changed = changedSettings(sections)
  const filtering = !!state.search.trim() || state.changedOnly
  el('changed-count')!.textContent = `(${changed.size})`
  el('changed-filter')!.setAttribute('aria-pressed', String(state.changedOnly))
  el('search-clear')!.hidden = !state.search
  const reset = el<HTMLButtonElement>('reset-tab-btn')!
  reset.hidden = filtering || state.settingsTab === 'hotkeys'
  const parent = parents[state.settingsTab]
  for (const { id, keys } of sections) {
    const count = keys.filter(key => changed.has(key)).length
    const btn = el('category-' + id)
    if (btn) {
      const active = id === (parent ?? state.settingsTab)
      btn.tabIndex = active ? 0 : -1
      btn.setAttribute('aria-selected', String(active && !filtering))
    }
    const summary = el('summary-' + id)
    if (summary && id !== 'version' && id !== 'hotkeys') {
      summary.textContent = (id === 'experimental' ? keys.length + ' · ' : '') + t('{0} changed', count)
      summary.parentElement?.classList.toggle('has-changes', count > 0)
    }
    if (id === state.settingsTab) {
      const repair = id === 'keybinds' && !state.bindingsState && !!state.bindingsError
      reset.disabled = (!count && !repair) || (id === 'keybinds' && state.bindingsLoading)
    }
  }
  for (const row of document.querySelectorAll<HTMLElement>('#settings-content [data-row-key]')) {
    row.classList.toggle('is-modified', changed.has(row.dataset.rowKey!))
    syncPicker(row)
  }
  const rowReset = el('row-reset')
  if (rowReset) rowReset.hidden = !document.querySelector('#settings-content .setting-row.focused.is-modified')
}

let vramOpen = false

// Index the rendered sections, so unavailable groups and filtered rows never
// become dead links. The menu is a navigation action, not a saved setting.
function drawSectionJump(): void {
  const host = el('section-jump')
  const list = el('settings-content')
  if (!host || !list) return
  const headings = [...list.querySelectorAll<HTMLElement>('.adv-section-title')]
    .filter(h => h.parentElement?.querySelector('.setting-row'))
  host.hidden = !!state.search.trim() || state.changedOnly || headings.length < 2
  if (host.hidden) return
  const label = tx('Jump to section')
  replaceContent(host, `<select class="select-native" id="settings-jump" aria-label="${label}">
    <option hidden selected>${label}</option>
    ${headings.map(h => `<option>${esc(h.textContent ?? '')}</option>`).join('')}
  </select>`)
  const menu = el<HTMLSelectElement>('settings-jump')!
  menu.onchange = () => {
    const heading = headings[menu.selectedIndex - 1]
    menu.selectedIndex = 0
    if (!heading) return
    heading.scrollIntoView({ block: 'start' })
    heading.parentElement?.querySelector<HTMLElement>('.setting-row')?.focus({ preventScroll: true })
  }
}

function drawVramCard(): void {
  const host = el('vram-card')
  if (!host) return
  const filtering = !!state.search.trim() || state.changedOnly
  const tab = parents[state.settingsTab] ?? state.settingsTab
  const title = el('settings-title')
  if (title) title.textContent = filtering ? t('Settings') : state.settingsTab === 'hotkeys' ? t('Hotkeys') : tab === 'launcher' ? t('Appearance')
    : t(settingsTabs.find(item => item.id === tab)?.label ?? 'Settings')
  const fit = currentFit()
  const html = renderFitBar(fit, vramOpen)
  host.hidden = !html
  replaceContent(host, html)
  const info = el('hardware-info')
  if (info) {
    replaceContent(info, renderHardwarePanel(fit))
    const uses = el('vram-uses')
    if (uses) el('allocation')?.append(uses)
    info.querySelector('.allocation-summary')?.setAttribute('aria-expanded', String(vramOpen))
    info.onpointermove = focusRow
    info.addEventListener('focusin', focusRow)
  }
}

export function toggleVramDetails(): void {
  vramOpen = !vramOpen
  drawVramCard()
  if (vramOpen) el('allocation')?.scrollIntoView({ block: 'nearest' })
}

/** Open the setting behind a VRAM contributor, even from another tab or a filtered list. */
export function revealSetting(key: string): void {
  if (nativeSelected()) {
    const fields: Record<string, [NativeSettingsCategory,string]> = {
      resolution:['display','eh-resolution'], display_mode:['display','eh-fg-display'],
      upscaler:['graphics','eh-upscaler'], upscaler_mode:['graphics','eh-scale'],
      frame_generation:['graphics','eh-fg-mode'],
    }
    const field=fields[key]
    if (field) { nativeSettingsCategory=field[0]; drawNativeMainSettings(); el(field[1])?.focus({preventScroll:true}) }
    return
  }
  if (!el('row-' + key)) {
    const section = settingsSections(state.definitions.values(), state.config?.linux ? pinKeys : []).find(item => item.keys.includes(key))
    if (!section) return
    state.search = ''
    state.changedOnly = false
    state.settingsTab = section.id
    drawSettingsTabContent()
  }
  const row = el('row-' + key)
  if (!row) return
  showRow(row)
  row.scrollIntoView({ block: 'center' })
  row.focus({ preventScroll: true })
}

function decorateRow(row: HTMLElement, key: string): void {
  if (row.dataset?.hotkeyManaged) return
  const label = row.querySelector<HTMLElement>('.setting-label')!
  const cell = row.querySelector<HTMLElement>('.setting-control-cell')
  if (!cell || ['aspectRatio', 'palette', 'version', 'desktopShortcut', 'playtime', 'keybinds', 'buttons', 'hotkeys', 'experimental', 'driverProfile', 'preset'].includes(key)) return
  const readout = cell.querySelector<HTMLElement>('.slider-readout')
  if (readout) nrPixels(key, readout)
  const toggle = cell.querySelector<HTMLElement>('.switch:not([hidden])')
  if (toggle) {
    toggle.dataset.on = t('On')
    toggle.dataset.off = t('Off')
  }
  const existing = cell.querySelector<HTMLButtonElement>('.revert-btn')
  if (existing) {
    // A locked model is still the saved fallback, including for the R shortcut.
    if (key === 'dlssPreset' || key === 'rrPreset') return
    // A disabled dependency can still have an explicit preference to clear.
    if (key !== 'frame_generator' || !state.hardwarePending) existing.disabled = false
    return
  }
  const title = tx('Reset {0}', label.textContent ?? key)
  cell.insertAdjacentHTML('afterbegin', `<button type="button" class="btn sm icon-only ghost revert-btn"
    data-action="reset-setting" data-revert-key="${esc(key)}" title="${title}" aria-label="${title}">${icons.revert}</button>`)
}

function focusRow(event: Event): void {
  const target = event.target as Element
  const use = target.closest<HTMLElement>('[data-use]')?.dataset.use
  for (const part of document.querySelectorAll<HTMLElement>('.fit-track [data-segment]')) {
    part.classList.toggle('hot', part.dataset.segment === use)
  }
  const look = target.closest<HTMLElement>('.look')?.dataset.profile
  if (look && el('row-info')?.dataset.preset !== look) showPreset(look)
  const row = target.closest<HTMLElement>('.setting-row')
  if (row && !row.classList.contains('focused')) showRow(row)
}

function replaceSettingsRows(host: HTMLElement, fragment: DocumentFragment, fallback: string) {
  const previous = host.querySelector<HTMLElement>('.focused')?.dataset.rowKey
  const wasEditing = host.contains(document.activeElement)
  const onOverride = document.activeElement?.closest('#row-rain_fix')
  replaceContent(host, fragment)
  if (onOverride && !el('row-rain_fix')) {
    const rainFix = el('row-rainFix')
    if (rainFix) {
      rainFix.focus({ preventScroll: true })
      return rainFix
    }
  }
  if (wasEditing && document.activeElement === document.body) el(fallback)?.focus({ preventScroll: true })
  return (previous && el('row-' + previous)) || host.querySelector<HTMLElement>('.setting-row') || undefined
}

function renderInspectorNotes(filtering: boolean, host: HTMLElement): string {
  if (!filtering) {
    if (state.settingsTab === 'graphics') {
      return neuralRenderingWarning() + runtimeNote('dlss') + renderDlssRuntimeCallouts()
    }
    if (state.settingsTab === 'advanced') {
      return neuralRenderingWarning()
    }
    return ''
  }
  if (host.querySelector('#row-frame_generation, #row-frame_generator, #row-useMfgUnlocker, #row-neural_rendering, #row-dlssInt8')) {
    return neuralRenderingWarning() + runtimeNote('dlss')
  }
  return ''
}

function drawSettingsTabContent(): void {
  if (nativeSelected()) { drawNativeMainSettings(); return }
  const host = el('settings-content')
  if (!host) return
  const scroller = host.closest?.<HTMLElement>('.settings-scroll') ?? host
  const viewKey = `${state.settingsTab}|${state.changedOnly ? '1' : '0'}|${state.search.trim()}`
  const sameView = host.dataset.viewKey === viewKey
  const prevScrollTop = scroller.scrollTop
  const prevRow = sameView ? host.querySelector<HTMLElement>('.setting-row.focused') : null
  const prevRowKey = prevRow?.dataset.rowKey
  const prevHostRect = sameView && typeof scroller.getBoundingClientRect === 'function' ? scroller.getBoundingClientRect() : null
  const prevRowRect = prevRow && prevHostRect && prevHostRect.height > 0 && typeof prevRow.getBoundingClientRect === 'function'
    ? prevRow.getBoundingClientRect()
    : null
  const prevRowOffset = prevRowRect && prevHostRect ? prevRowRect.top - prevHostRect.top : null
  host.dataset.viewKey = viewKey
  const input = el<HTMLInputElement>('setting-search')
  if (input && input.value !== state.search) input.value = state.search
  const terms = searchTerms(state.search)
  const filtering = terms.length > 0 || state.changedOnly
  if (state.settingsTab === 'display' || filtering) {
    const scope = legacyShortcutScope()
    host.dataset.legacyAuthority = legacyShortcutState('panel_key')
    if (scope !== null) void refreshLegacyShortcutAuthority(!sameView).then(status => {
      if (scope === legacyShortcutScope() && host.isConnected && state.tab === 'Settings' &&
          (state.settingsTab === 'display' || state.search.trim() || state.changedOnly) &&
          host.dataset.legacyAuthority !== status) views.drawSettingsTabContent()
    })
  }
  const sections = settingsSections(state.definitions.values(), state.config?.linux ? pinKeys : [])
  const changed = state.changedOnly ? changedSettings(sections) : undefined
  const parent = parents[state.settingsTab]
  const breadcrumb = el('breadcrumb')!
  breadcrumb.innerHTML = parent && !filtering
    ? `<button class="back" data-settings-tab="${parent}">‹ ${tx(settingsTabs.find(tab => tab.id === parent)!.label)}</button>
       <strong>${tx(settingCopy[state.settingsTab].label)}</strong>` : ''
  el('reload-ini')!.hidden = filtering || !['advanced', 'experimental'].includes(state.settingsTab)
  const fragment = document.createDocumentFragment()
  const fit = currentFit()
  for (const section of sections) {
    if (!filtering && section.id !== state.settingsTab) continue
    if (changed && !section.keys.some(key => changed.has(key))) continue
    const block = document.createElement('section')
    block.className = 'settings-group'
    block.innerHTML = renderSection(section, filtering)
    for (const row of block.querySelectorAll<HTMLElement>('.setting-row')) {
      const key = row.dataset.rowKey ?? row.dataset.pathRow!
      row.dataset.rowKey = key
      prepareRow(row, key)
      // A capture replaces its key pill with the prompt. Keep the row
      // mounted even if the player found it by searching for that pill.
      const capturing = state.capturingBind?.action === key
      if (!capturing && ((changed && !changed.has(key)) ||
          (terms.length && !filterRow(row, key, state.definitions.get(key), terms, section.label)))) {
        row.remove()
        continue
      }
      const flagged = fit.flagged_controls.includes(key)
      // Name the settings to lower first, and only while the total is too high.
      const badges = flagged ? fitBadges(key, state.config.launch, state.hardware) : []
      for (const badge of badges.includes('Heavy VRAM') ? ['Heavy VRAM'] : badges) {
        row.querySelector('.setting-label-row')?.insertAdjacentHTML('beforeend', `<span class="fit-badge">${tx(badge)}</span>`)
      }
      if ((key === 'dlssPreset' || key === 'dlssInt8') && flagged) {
        const advice = fit.reasons.find(reason => reason.key === presetAdvice)
        if (advice) row.querySelector('.setting-info')?.insertAdjacentHTML('beforeend',
          `<p class="setting-desc">${tx(advice.key, ...advice.params)}</p>`)
      }
      if ((key === 'ray_reconstruction' || key === 'dlssInt8') && !row.classList.contains('is-dimmed')
          && suggestInt8(state.config.launch, state.hardware, settingValue('ray_reconstruction'), !!state.config.linux)) {
        row.querySelector('.setting-info')?.insertAdjacentHTML('beforeend',
          `<p class="setting-desc">${tx(int8Advice, t('Auto · Precision (INT8)'))}</p>`)
      }
      decorateRow(row, key)
    }
    if (filtering) {
      if (!block.querySelector('#row-theme')) block.querySelector('#wallpaper-controls')?.remove()
      if (!block.querySelector('.setting-row')) continue
      block.querySelector('.kb-toolbar')?.remove()
      for (const group of block.querySelectorAll('.adv-section, details, .flat-rows')) {
        if (!group.querySelector('.setting-row')) group.remove()
      }
      for (const details of block.querySelectorAll('details')) details.open = true
      block.insertAdjacentHTML('afterbegin', `<h2>${highlighted(t(section.label), terms)}</h2>`)
    }
    fragment.append(block)
  }
  if (!fragment.childElementCount) {
    const empty = document.createElement('div')
    empty.className = 'empty-state'
    empty.setAttribute('role', 'status')
    empty.textContent = terms.length ? t('No settings match “{0}”.', state.search.trim()) : t('All settings are at default.')
    fragment.append(empty)
  }
  host.setAttribute('role', filtering ? 'region' : 'tabpanel')
  host.setAttribute('aria-labelledby', filtering ? 'setting-search' : parent ? 'breadcrumb' : 'category-' + state.settingsTab)
  // Reopen disclosures before replaceContent restores the focused select.
  if (host.querySelector('.runner-pins[open]')) {
    const pins = fragment.querySelector<HTMLDetailsElement>('.runner-pins')
    if (pins) pins.open = true
  }
  const fallback = terms.length ? 'setting-search' : filtering ? 'changed-filter' : 'category-' + state.settingsTab
  const top = !filtering && state.settingsTab === 'graphics'
  drawGraphicsTop(fit, top)
  const selected = replaceSettingsRows(host, fragment, fallback)
  const hotkeysView = state.settingsTab === 'hotkeys' && !filtering
  host.closest('.settings-workspace')?.classList.toggle('hotkeys-view', hotkeysView)
  if (hotkeysView) mountHotkeys(host, 'classic'); else unmountHotkeys()
  drawSectionJump()
  syncSettingsCounts()
  showRow(selected)
  drawVramCard()
  const notes = el('inspector-notes')
  if (notes) notes.innerHTML = renderInspectorNotes(filtering, host)
  if (sameView) {
    if (prevScrollTop > 0 && selected && prevRowKey && selected.dataset.rowKey === prevRowKey && prevRowOffset !== null
        && typeof selected.getBoundingClientRect === 'function' && typeof scroller.getBoundingClientRect === 'function'
        && scroller.getBoundingClientRect().height > 0) {
      const delta = selected.getBoundingClientRect().top - scroller.getBoundingClientRect().top - prevRowOffset
      const targetScroll = Math.max(0, scroller.scrollTop + delta)
      if (Math.abs(scroller.scrollTop - targetScroll) > 0.5) scroller.scrollTop = targetScroll
    } else if (scroller.scrollTop !== prevScrollTop) {
      scroller.scrollTop = prevScrollTop
    }
  }
  scroller.onpointermove = focusRow
  scroller.addEventListener('focusin', focusRow)
  updateSyncPill()
  views.updateChrome()
  void watchPadLook()
}

export function selectSettingsSection(section: SettingsTab, selectTab: (tab: 'Settings') => void, path?: string): void {
  // End legacy input capture before any renderer-specific section navigation.
  // No hidden binding or controller remap may survive a change of section.
  state.capturingBind = null
  state.capturingRemap = null
  if (nativeSelected()) {
    nativeSettingsCategory=path?'advanced':nativeCategory(section)
    if (state.tab==='Settings') drawNativeMainSettings(); else selectTab('Settings')
    el('settings-scroll')?.scrollTo(0,0)
    el('category-'+nativeSettingsCategory)?.focus({preventScroll:true})
    return
  }
  state.search = ''
  state.changedOnly = false
  state.settingsTab = path ? 'launcher' : section
  el('settings-content')?.querySelector('.focused')?.classList.remove('focused')
  if (state.tab === 'Settings') {
    drawSettingsTabContent()
    if (state.settingsTab === 'display') void refreshDisplays()
  } else selectTab('Settings')
  const canvas = el('canvas')
  if (canvas) canvas.scrollTop = 0
  el('settings-scroll')?.scrollTo(0, 0)
  if (path) focusPath(path)
  else document.querySelector<HTMLElement>('.setting-row.focused, .version-view button, .look[tabindex="0"]')?.focus({ preventScroll: true })
}

export function handleSettingsShortcut(event: KeyboardEvent): boolean {
  if (nativeSelected()) return false
  if (state.tab !== 'Settings' || event.isComposing || event.shiftKey || event.ctrlKey || event.metaKey || event.altKey) return false
  if (event.key === 'Escape' && state.search) {
    state.search = ''
    const input = el<HTMLInputElement>('setting-search')!
    input.value = ''
    input.focus()
    el('canvas')?.scrollTo(0, 0)
    drawSettingsTabContent()
  } else if (event.key === 'Escape' && parents[state.settingsTab]) {
    selectSettingsSection(parents[state.settingsTab]!, () => {})
  } else if (event.key === '/' && !(event.target instanceof Element && event.target.closest('input, textarea, select, [contenteditable]'))) {
    el<HTMLInputElement>('setting-search')?.focus()
  } else if (event.target instanceof Element && event.target.closest('.hotkeys-page')) return false
  else return rowShortcut(event)
  event.preventDefault()
  return true
}

const settingsPage: Page = {
  render: renderSettings,
  mounted() {
    mountRendererChoice()
    drawSettingsTabContent()
    if (nativeSelected()) return
    for (const button of document.querySelectorAll<HTMLButtonElement>('.settings-shell [data-reveal]')) {
      button.onclick = () => {
        if (state.updateInstalling) return
        state.search = ''
        state.changedOnly = false
        const key = button.dataset.reveal!
        state.settingsTab = key === 'asyncCompute' ? 'advanced' : key === 'controller_speaker' ? 'controls' : 'graphics'
        drawSettingsTabContent()
        revealSetting(key)
      }
    }
  },
  update() { updateNativeCard(); refreshMountedHotkeys() },
}

export {
  drawSettingsTabContent,
  handleLaunchInput,
  refreshSettingsViewPreservingFocus,
  saveSegmentedSetting,
  setLaunchOptionValue,
  settingsPage,
  syncSliderInPlace,
}
