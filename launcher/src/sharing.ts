import { invoke } from '@tauri-apps/api/core'
import { state } from './state'
import { esc } from './ui'
import { views } from './views'
import { isBusyProcess } from './render'

const keys = ['dataDir', 'cacheDir'] as const
type Key = typeof keys[number]
let found: Partial<Record<Key, string | null>> = {}
let scanning = false
let scanned = false

export async function scanVodka() {
  if (scanning) return
  scanning = true
  try {
    const results = await Promise.all(keys.map(key => invoke<string | null>('find_vodka_folder', { key })))
    found = { dataDir: results[0], cacheDir: results[1] }
  } catch {
    found = {}
  } finally {
    scanned = true
    scanning = false
    if (state.tab === 'Play' || state.tab === 'Settings') views.renderPane()
  }
}

export function sameFolder(a?: string | null, b?: string): boolean {
  const normal = (path: string) => path.replaceAll('/', '\\').replace(/\\+$/, '').toLowerCase()
  return !!a && !!b && normal(a) === normal(b)
}

export function usingVodkaData(): boolean {
  return sameFolder(found.dataDir, state.config.paths.dataDir)
}

export function sharingPanel(): string {
  if (state.config.linux) return ''
  if (!scanned && !scanning) void scanVodka()
  return `<section class="card rb-sharing">
    <div><strong>Share folders with Vodka</strong><button type="button" class="btn sm" data-rescan-vodka ${scanning?'disabled':''}>${scanning?'Searching…':'Scan again'}</button></div>
    <p>Choose each folder separately. Changes affect both launchers. Close Vodka before switching.</p>
    ${keys.map(key => {
      const path = found[key]
      const shared = sameFolder(path, state.config.paths[key])
      const label = key === 'dataDir' ? 'Saves & game settings' : 'Shader cache'
      return `<div><span>${label}${shared?' · Shared with Vodka':''}<small dir="ltr">${esc(path || (scanning?'Searching…':'Folder not found. Browse to select it.'))}</small></span>
        <button type="button" class="btn sm" ${path ? 'data-vodka-folder' : 'data-pick'}="${key}" ${scanning || isBusyProcess() || state.setupBusy || state.updateInstalling ? 'disabled':''}>${shared?'Use Reborn folder':path?'Share folder':'Browse'}</button></div>`
    }).join('')}
  </section>`
}
