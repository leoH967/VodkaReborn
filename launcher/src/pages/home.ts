import { syncDropdowns } from '../dropdown'
import { invoke } from '@tauri-apps/api/core'
import { currentSaves } from '../api/saves'
import { defaultUpscalerMode, icons, outputSize } from '../controls'
import { applyGraphicsPreset, customPreset, graphicsPresets, matchesPreset } from '../graphics-presets'
import { t, getLanguage } from '../i18n'
import { navIcon } from '../material'
import {
  displayChoice, el, formatChoiceLabel, getFieldDimState, isNvidiaGpu,
  renderUpscalerModeSelectHtml, replaceContent, resolutionOptions, settingValue, tx,
} from '../render'
import { state } from '../state'
import { esc } from '../ui'
import type { Page } from '../views'
import { refreshMods } from './mods'
import { saveDate } from './saves/confirm'
import { nativeSelected, nativeSummary, nativeCheckLabel } from './enginehook'

function resolution(): string {
  const { console, resolution, ultrawide } = state.config.launch
  return outputSize(console, resolution, state.hardware, ultrawide).replace('x', ' × ')
}

function upscaling(): string {
  const up = settingValue('upscaler')
  const provider = up === 'default' ? (isNvidiaGpu() ? 'dlss' : 'fsr') : up
  const mode = displayChoice('upscaler_mode')
  return provider === 'off' ? 'TAAU' : formatChoiceLabel(provider) + ' ' +
    formatChoiceLabel(mode === 'default' ? defaultUpscalerMode(state.config.launch.console) : mode)
}

export function homeSummary(): string {
  if(nativeSelected())return nativeSummary()
  const fg = settingValue('frame_generation')
  return [resolution(), upscaling(), ...(/^[2-4]x$/.test(fg) ? [fg[0] + '× FG'] : [])].join(' · ')
}

function quickControls(): string {
  if(nativeSelected())return `<div><strong>${esc(nativeSummary())}</strong><p>${esc(nativeCheckLabel())}</p>
    <button type="button" class="btn sm" data-tab="Native">${tx('Native settings')}</button></div>`
  const locked = !state.settingsLoaded || state.hardwarePending || state.updateInstalling || state.editingProfile
  const presets = graphicsPresets()
  const selected = presets.find(matchesPreset)?.id ?? 'custom'
  const size = state.config.launch.resolution
  const dim = getFieldDimState('upscaler_mode')
  const select = (name: string, key: string, options: string, binding = '') =>
    `<div class="select-wrap"><select class="select-native" aria-label="${tx(name)}" id="home-${key}" ${binding} ${locked ? 'disabled' : ''}>${options}</select><span class="select-chevron">${icons.chevron}</span></div>`
  const sizes = `<option value="default" ${size === 'default' ? 'selected' : ''}>${tx('Auto')}</option>` + resolutionOptions(size)
  const tiers = presets.map(p => `<option value="${esc(p.id)}" ${p.id === selected ? 'selected' : ''}>${tx(p.label)}</option>`).join('')
    + `<option value="custom" ${selected === 'custom' ? 'selected' : !customPreset() ? 'disabled' : ''}>${tx('Custom')}</option>`
  return `<div>${tx('Resolution')}${select('Resolution','size',sizes,'data-option="resolution"')}</div>
    <div>${tx('Preset')}${select('Preset','preset',tiers)}</div>
    <div title="${esc(dim.offHint || '')}">${tx('Upscaling')}${renderUpscalerModeSelectHtml('home-up',locked || dim.disabled)}</div>`
}

let lastControls = ''
function updateHome(): void {
  const host = el('quick-controls')
  if (!host) return
  const profile = el('home-profile')
  if (profile && profile.textContent !== state.config.activeProfile) profile.textContent = state.config.activeProfile
  const html = quickControls()
  if (lastControls === html && host.childElementCount) return
  lastControls = html
  replaceContent(host, html)
  if(nativeSelected())return
  const preset = el<HTMLSelectElement>('home-preset')!
  preset.onchange = () => applyGraphicsPreset(preset.value)
  for (const [id, text] of [['home-up', upscaling()], ['home-size', resolution()]]) {
    const option = el<HTMLSelectElement>(id)?.selectedOptions[0]
    if (option) option.dataset.compact = text
  }
  // The popup keeps the full labels and internal render sizes.
  syncDropdowns(host)
}


export async function refreshHomeTime(): Promise<void> {
  const label = el('home-time')
  if (!label) return
  const seconds = await invoke<number | null>('playtime_seconds').catch(() => null)
  if (label.isConnected && seconds != null)
    label.textContent = t('{0} played', Math.floor(seconds / 3600) + 'h ' + Math.floor(seconds / 60) % 60 + 'm')
}

function homeSaveDate(seconds: number | null): string {
  if (!seconds) return saveDate(null)
  const date = new Date(seconds * 1000)
  if (date.toDateString() !== new Date().toDateString()) return saveDate(seconds)
  const today = new Intl.RelativeTimeFormat(getLanguage(), { numeric: 'auto' }).format(0, 'day')
  return today[0].toLocaleUpperCase(getLanguage()) + today.slice(1) + ', ' +
    date.toLocaleTimeString(getLanguage(), { hour: '2-digit', minute:'2-digit', hour12:false })
}

let homeRefreshRevision = 0
export function refreshHome(): void {
  const revision = ++homeRefreshRevision
  const save = el('home-save')
  const mods = el('home-count')
  if (!save || !mods) return
  void refreshHomeTime()
  const dir = state.config.paths.dataDir
  const gameDir = state.config.paths.gameDir
  const art = el('home-art')
  art?.querySelector('img')?.remove()
  if (dir) void currentSaves(dir, gameDir).then(value => {
    if (revision !== homeRefreshRevision || !save.isConnected || dir !== state.config.paths.dataDir || gameDir !== state.config.paths.gameDir) return
    if (art && value.slots && value.art?.startsWith('data:image/png;base64,')) {
      const img = document.createElement('img')
      img.alt = ''
      img.src = value.art
      img.addEventListener('error', () => img.remove(), { once: true })
      art.append(img)
    }
    save.innerHTML = value.slots ? `<b dir="auto">${esc(value.label || t('{0} saves', value.slots))}</b><small>${esc(homeSaveDate(value.newest))}</small>` : tx('No saves yet')
  }, () => { if (revision === homeRefreshRevision && save.isConnected) save.textContent = t('Save unavailable') })
  else save.textContent = t('No saves yet')
  void refreshMods().then(() => {
    if (!mods.isConnected) return
    const list = state.mods
    if (!list) { mods.textContent = t('Unavailable'); return }
    const vise = list.vise
    const scriptsEnabled = vise?.plugins.some(file => file.enabled && !file.conflict && file.name.toLowerCase() === 'vise-luau.asi')
    const files = [
      ...list.mods.filter(file => !file.shadowed),
      ...(vise?.enabled ? vise.plugins : []),
      ...(vise?.enabled && scriptsEnabled ? vise.scripts : []),
    ]
    const count = list.noMods || state.config.launch.disableNativeMods ? 0 : files.filter(f => f.enabled && !f.conflict).length
    mods.textContent = t('{0} enabled', count)
  })
}

export const homePage: Page = {
  render: () => `<section class="welcome">
    <h1>${tx('Welcome back')}</h1>
    <div><button id="home-profile" data-action="manage-profiles">${esc(state.config.activeProfile)}</button><span id="home-time"></span></div>
    <div class="home-cards">
      <section class="lens"><h2>${tx('Quick settings')}</h2><div id="quick-controls"></div></section>
      <section class="lens"><h2>${tx(nativeSelected()?'Classic saves':'Latest save')}</h2><button data-tab="Saves" class="home-slot"><span id="home-art" class="slot-art" aria-hidden="true">${navIcon('Saves')}</span><span id="home-save">…</span></button></section>
      <section class="lens"><h2>${tx(nativeSelected()?'Classic mods':'Mods')}</h2><button id="home-count" data-tab="Mods">…</button><button class="browse-link" data-action="home-browse">${tx('Browse mods')} ${icons.arrowRight}</button></section>
    </div>
  </section>`,
  mounted: refreshHome,
  update: updateHome,
}
