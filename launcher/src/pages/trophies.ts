import { invoke } from '@tauri-apps/api/core'
import { state } from '../state'
import { getLanguage, t } from '../i18n'
import { esc } from '../ui'
import type { Page } from '../views'
import { nativeSelected, nativeHotkeyOptions } from './enginehook'
import catalog from './trophy-catalog.json'
import './trophies.css'
import './trophy-scope.css'

type Progress = { id: number; percent: number; unlockedAt: number | null }
type Snapshot = { recorded: boolean; trophies: Progress[]; nativeAvailable?: boolean; scope?: 'shared' | 'native' }
type Filter = 'all' | 'earned' | 'locked' | 'progress'
type Category = 'Story' | 'Exploration' | 'Activities' | 'Miscellaneous'
type Tier = 'Gold' | 'Silver' | 'Bronze'
type Entry = { id: number; title: string; description: string; worth: number; progress?: Progress }

const filters: Record<Filter, string> = { all: 'All', earned: 'Earned', locked: 'Locked', progress: 'In progress' }
const categories: Category[] = ['Story', 'Exploration', 'Activities', 'Miscellaneous']
const tiers: Tier[] = ['Gold', 'Silver', 'Bronze']
const phrase = (key: string) => esc(t(key))
const symbols = {
  cup: 'M8 4h8v5a4 4 0 0 1-8 0z M8 6H4v2a4 4 0 0 0 4 4 M16 6h4v2a4 4 0 0 1-4 4 M12 13v6m-5 1h10',
  profile: 'M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20 M15.5 9a3.5 3.5 0 1 0-7 0 3.5 3.5 0 0 0 7 0 M5 18a8 8 0 0 1 14 0',
  folder: 'M3 5h7l2 2h9v13H3z M3 10h18',
  compass: 'M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20 M8 16l2-6 6-2-2 6z',
  target: 'M21 12a9 9 0 1 1-9-9 M16 12a4 4 0 1 1-4-4 M12 12l8-8m-4 0h4v4',
  settings: 'M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20 M16 12a4 4 0 1 0-8 0 4 4 0 0 0 8 0',
}
const categoryIcons = ['folder', 'compass', 'target', 'settings'] as const
function icon(name: keyof typeof symbols): string {
  return '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="' + symbols[name] +
    '" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>'
}
const branch = Array.from({ length: 9 }, (_, index) => {
  const angle = (.12 + index * .086) * Math.PI
  const x = 50 - Math.sin(angle) * 33, y = 48 + Math.cos(angle) * 33
  const position = 'translate(' + x.toFixed(2) + ' ' + y.toFixed(2) + ') rotate(' + (-angle * 180 / Math.PI) + ')'
  return '<g transform="' + position + '"><path d="M0 0Q-9-3-6-11Q0-9 0 0M0 0Q1-10 8-10Q7-3 0 0"/></g>'
}).join('')
function medal(tier: Tier, symbol: keyof typeof symbols = 'cup'): string {
  return '<span class="trophy-medal ' + tier.toLowerCase() + '"><svg class="trophy-wreath" viewBox="0 0 100 100" aria-hidden="true">' +
    '<g fill="currentColor" stroke="var(--shadow)" stroke-width=".75">' +
    '<path fill="none" stroke="currentColor" stroke-width="1.7" d="M48 84C13 75 7 36 31 17M52 84C87 75 93 36 69 17"/>' +
    branch + '<g transform="translate(100 0) scale(-1 1)">' + branch + '</g></g></svg>' + icon(symbol) + '</span>'
}

let snapshot: Snapshot | null = null
let owner = '', search = '', selection = 1, sequence = 0
let pending = false, error = false, filter: Filter = 'all'
let category: Category | null = null
let sort = 'catalog'

function categoryOfTrophy(id: number): Category {
  if (id <= 12 || (id >= 21 && id <= 24)) return 'Story'
  if (id === 13 || id === 29 || id === 30 || id === 34 || id === 41) return 'Exploration'
  if ((id >= 14 && id <= 20) || (id >= 25 && id <= 28) || (id >= 31 && id <= 40)) return 'Activities'
  return 'Miscellaneous'
}
function entries(): Entry[] {
  const words = (catalog.names as Record<string, string[][]>)[String(getLanguage())] ?? catalog.names.en
  const progress = new Map(snapshot?.trophies.map(row => [row.id, row]))
  return catalog.worth.map((worth, i) => {
    const [title, description] = words[i] ?? catalog.names.en[i]
    const id = i + 1
    return { id, title, description, worth, progress: progress.get(id) }
  })
}
function tier(e: Entry): Tier { return e.worth >= 50 ? 'Gold' : e.worth >= 30 ? 'Silver' : 'Bronze' }
function earned(e: Entry): boolean { return e.progress?.percent === 100 }
function inProgress(e: Entry): boolean { return !!e.progress && e.progress.percent > 0 && !earned(e) }
function dates(e: Entry, time: boolean): string {
  if (!earned(e) || !e.progress?.unlockedAt) return ''
  const date = new Date(e.progress.unlockedAt * 1000)
  if (!Number.isFinite(date.valueOf())) return ''
  return new Intl.DateTimeFormat(getLanguage(), time ? { dateStyle: 'medium', timeStyle: 'short' } : { dateStyle: 'medium' }).format(date)
}
function status(e: Entry, time = false): string {
  const date = dates(e, time)
  if (earned(e)) return t('Earned') + (date ? ' · ' + date : '')
  if (inProgress(e)) return e.progress!.percent + '% · ' + t('In progress')
  if (!snapshot?.recorded) return t('Not recorded')
  return t('Locked')
}
function meter(value: number, max: number, label: string): string {
  return '<progress value="' + value + '" max="' + Math.max(1, max) + '" aria-label="' + esc(label) + '"></progress>'
}
function tally(items: Entry[]): string {
  return (snapshot?.recorded ? items.filter(earned).length : '—') + ' / ' + items.length
}
function visible(all: Entry[]): Entry[] {
  const q = search.trim().toLocaleLowerCase()
  const matching = all.filter(e =>
    (!category || categoryOfTrophy(e.id) === category) &&
    (!q || [e.title, e.description, String(e.worth)].join(' ').toLocaleLowerCase().includes(q)) &&
    (filter === 'all' || (filter === 'earned' && earned(e)) ||
     (filter === 'locked' && snapshot?.recorded && !earned(e)) || (filter === 'progress' && inProgress(e))))
  if (sort === 'tier') matching.sort((a, b) => tiers.indexOf(tier(a)) - tiers.indexOf(tier(b)) || a.id - b.id)
  if (sort === 'score') matching.sort((a, b) => b.worth - a.worth || a.id - b.id)
  if (sort === 'title') matching.sort((a, b) => a.title.localeCompare(b.title, getLanguage()))
  if (sort === 'recent') matching.sort((a, b) => (b.progress?.unlockedAt ?? 0) - (a.progress?.unlockedAt ?? 0) || a.id - b.id)
  return matching
}

function trophyRoute() {
  const dataDir=state.config.paths.dataDir
  if(!nativeSelected())return {native:false,key:'classic:'+dataDir,dataDir,root:'',candidateTest:false}
  const options=nativeHotkeyOptions()
  const candidateTest=options.candidateTest===true
  return {native:true,key:JSON.stringify(['native',options.root,candidateTest,dataDir,state.config.paths.gameDir,state.config.paths.larpExe]),
    dataDir,root:options.root,candidateTest}
}
function nativeVisible():boolean {return owner===trophyRoute().key&&snapshot?.nativeAvailable===true}
// Successful Classic readback with no positive progress is an empty record,
// not proof the recorder is disabled. An error/loading or stale scope is not
// a first-report state. Keep the existing actual catalogue and counts.
function classicWaitingForFirstReport():boolean {
  return !nativeSelected() && owner===trophyRoute().key && snapshot!==null && !pending && !error &&
    !snapshot.trophies.some(row=>row.percent>0)
}
function draw(): void {
  const host = document.getElementById('trophy-explorer')
  if (!host) return
  const native=nativeSelected(),show=!native||nativeVisible()
  const notice=document.getElementById('trophy-native-status')
  host.hidden=!show
  if(notice){
    notice.hidden=show
    const message=notice.querySelector<HTMLElement>('[data-trophy-native-message]')
    if(message)message.textContent=error?t('Unable to read trophy data.'):pending?t('Loading…'):t('Waiting for the first Native trophy report.')+' '+t('Native trophy recording has not been verified for this profile yet. Play Native, then refresh.')
    const retry=notice.querySelector<HTMLButtonElement>('[data-trophy-native-refresh]')
    if(retry)retry.disabled=pending
  }
  // No Classic catalogue/progress or locked counts from an unverified Native
  // profile. A real exact host scope receipt unlocks this same existing view.
  if(!show)return
  if(native){
    const label=host.querySelector<HTMLElement>('#trophy-playtime')
    if(label)label.textContent=t(snapshot?.scope==='shared'?'Shared trophy progress':'Native local trophy progress')
  }
  const all = entries(), matching = visible(all)
  const completed = all.filter(earned).length
  const points = all.filter(earned).reduce((total, entry) => total + entry.worth, 0)
  const selected = matching.find(e => e.id === selection) ?? matching[0]
  if (selected) selection = selected.id
  const list = host.querySelector<HTMLElement>('.trophy-list')!
  const scrollTop = list.scrollTop
  host.querySelector<HTMLElement>('.trophy-stats')!.innerHTML =
    '<h2>' + phrase('Overall progress') + '</h2><strong>' + tally(all) + ' ' + phrase('Trophies') + '</strong>' +
    '<span>' + (snapshot?.recorded ? Math.round(completed * 100 / all.length) + '% ' + phrase('Completed') : phrase('No trophy data recorded yet.')) + '</span>' +
    (classicWaitingForFirstReport() ? '<span class="trophy-first-report" role="status">'+phrase('Waiting for the first Classic trophy report. Play Classic, make trophy progress, then refresh.')+'</span>' : '') +
    meter(completed, all.length, t('Overall progress')) +
    '<div class="trophy-tier-grid">' + tiers.map(kind => '<div class="trophy-tier-stat">' + medal(kind) +
      '<span>' + phrase(kind) + '</span><b>' + tally(all.filter(e => tier(e) === kind)) + '</b></div>').join('') +
    '<div class="trophy-tier-stat trophy-score">' + icon('cup') + '<span>' + phrase('Gamerscore') +
    '</span><b>' + (snapshot?.recorded ? points : '—') + ' / ' + all.reduce((sum,e) => sum+e.worth, 0) + '</b></div></div>'
  host.querySelector<HTMLElement>('.trophy-categories')!.innerHTML =
    '<h2>' + phrase('Categories') + '</h2>' + categories.map((kind,i) => {
      const items = all.filter(e => categoryOfTrophy(e.id) === kind)
      return '<button type="button" data-trophy-category="' + kind + '" aria-pressed="' + (category === kind) +
        '">' + icon(categoryIcons[i]) + '<span>' + phrase(kind) + '</span><small>' + tally(items) + '</small>' +
        meter(items.filter(earned).length, items.length, t(kind)) + '</button>'
    }).join('')
  const counts: Record<Filter, number | string> = {
    all: all.length, earned: snapshot?.recorded ? completed : '—',
    locked: snapshot?.recorded ? all.length - completed : '—',
    progress: snapshot?.recorded ? all.filter(inProgress).length : '—',
  }
  for (const button of host.querySelectorAll<HTMLButtonElement>('[data-trophy-filter]')) {
    const tab = button.dataset.trophyFilter as Filter
    button.textContent = t(filters[tab]) + (tab === 'progress' ? '' : ' (' + counts[tab] + ')')
    button.setAttribute('aria-pressed', String(tab === filter))
  }
  list.innerHTML = matching.map(e => '<button type="button" data-trophy-id="' + e.id + '" class="trophy-row" aria-pressed="' +
    (selected?.id === e.id) + '">' + medal(tier(e), categoryIcons[categories.indexOf(categoryOfTrophy(e.id))]) + '<span class="trophy-row-copy"><strong>' + esc(e.title) +
    '</strong><small>' + esc(e.description) + '</small></span><span class="trophy-row-state">' +
    esc(status(e)) + '</span></button>').join('') ||
    '<p class="trophy-empty">' + phrase('No matching trophies.') + '</p>'
  list.scrollTop = scrollTop
  const detail = host.querySelector<HTMLElement>('.trophy-detail')!
  detail.innerHTML = selected ?
    '<span class="trophy-tag ' + tier(selected).toLowerCase() + '">' + phrase(tier(selected)) + ' · ' + phrase(categoryOfTrophy(selected.id)) +
    '</span><div class="trophy-large">' + medal(tier(selected), categoryIcons[categories.indexOf(categoryOfTrophy(selected.id))]) + '</div><h2>' + esc(selected.title) + '</h2><div class="trophy-detail-state">' +
    (earned(selected) ? '<i aria-hidden="true">✓</i>' : '') + esc(status(selected,true)) + '</div><h3>' + phrase('Unlock condition') +
    '</h3><p>' + esc(selected.description) + '</p>' +
    (selected.progress ? '<div class="trophy-detail-progress"><span>' + selected.progress.percent + '%</span>' +
      meter(selected.progress.percent,100,t('Completion')) + '</div>' : '') + '<div class="trophy-reward"><h3>' +
      phrase('Reward') + '</h3><p>' + selected.worth + ' G</p></div>' :
    '<p>' + phrase('Select a trophy to see its details.') + '</p>'
  host.querySelector<HTMLElement>('.trophy-message')!.textContent =
    error ? t('Unable to read trophy data.') : pending ? t('Loading…') : ''
  host.querySelector<HTMLButtonElement>('[data-trophy-refresh]')!.disabled = pending
}

async function refresh(): Promise<void> {
  const route=trophyRoute()
  if (route.key !== owner) {
    snapshot = null; owner = route.key; filter = 'all'; search = ''; selection = 1; category = null
  }
  const token = ++sequence
  if(route.native)snapshot=null // Current exact runtime scope must be reverified every refresh.
  pending = true; error = false; draw()
  const current=()=>token===sequence&&owner===route.key&&trophyRoute().key===route.key
  try {
    const result=route.native
      ? await invoke<Snapshot>('list_native_trophies',{config:state.config,root:route.root,candidateTest:route.candidateTest})
      : await invoke<Snapshot>('list_trophies',{dataDir:route.dataDir})
    if(current())snapshot=result
  } catch {
    if(current()){snapshot=null;error=true}
  } finally {
    if(token===sequence){pending=false;if(current())draw()}
  }
}

const trophiesPage: Page = {
  render: () => '<section class="trophy-detail frost" id="trophy-native-status"'+(!nativeSelected()||nativeVisible()?' hidden':'')+'><h2>'+phrase('Trophies')+'</h2><p data-trophy-native-message role="status">'+phrase('Waiting for the first Native trophy report.')+
    '</p><button type="button" class="btn sm" data-trophy-native-refresh>'+phrase('Refresh')+'</button></section>'+
    '<section class="trophy-explorer" id="trophy-explorer"'+(nativeSelected()&&!nativeVisible()?' hidden':'')+' aria-label="' + phrase('Trophies') +
    '"><aside class="trophy-side"><div class="trophy-side-scroll"><button type="button" class="trophy-profile" data-action="manage-profiles">' + icon('profile') +
    '<span><b>' + esc(state.config.activeProfile) + '</b><small id="trophy-playtime">' + phrase('Local progress') +
    '</small></span><span aria-hidden="true">⌄</span></button><div class="trophy-stats"></div><div class="trophy-categories"></div></div></aside>' +
    '<div class="trophy-center"><header class="trophy-tools"><div class="trophy-filters" role="group" aria-label="' + phrase('Filter trophies') +
    '">' + Object.entries(filters).map(([id, label]) => '<button type="button" data-trophy-filter="' + id + '">' + phrase(label) + '</button>').join('') +
    '</div><label class="trophy-sort"><span>' + phrase('Sort:') + '</span><select aria-label="' + phrase('Sort trophies') + '">' +
    Object.entries({catalog:'Catalog',tier:'Tier',score:'Gamerscore',title:'Name',recent:'Recently earned'}).map(([id,label]) =>
      '<option value="' + id + '"' + (sort === id ? ' selected' : '') + '>' + phrase(label) + '</option>').join('') + '</select></label></header>' +
    '<div class="trophy-list"></div><div class="trophy-search"><input type="search" value="' + esc(search) +
    '" aria-label="' + phrase('Search trophies') + '" placeholder="' + phrase('Search trophies') + '">' +
    '<button type="button" class="btn sm" data-trophy-refresh>' + phrase('Refresh') + '</button><span class="trophy-message" role="status"></span></div></div>' +
    '<aside class="trophy-detail" aria-label="' + phrase('Selected trophy') + '"></aside></section>',
  mounted() {
    const host = document.getElementById('trophy-explorer')!
    const retry=document.querySelector<HTMLButtonElement>('[data-trophy-native-refresh]')
    if(retry)retry.onclick=()=>void refresh()
    const time = host.querySelector<HTMLElement>('#trophy-playtime')!
    if(!nativeSelected()) void invoke<number | null>('playtime_seconds').then(seconds => {
      if (!time.isConnected || seconds === null) return
      const minutes = Math.max(0, Math.floor(seconds / 60))
      time.textContent = Math.floor(minutes / 60) + 'h ' + minutes % 60 + 'm ' + t('played')
    }).catch(() => {})
    host.querySelector('input')!.oninput = event => {
      search = (event.target as HTMLInputElement).value
      draw()
    }
    host.querySelector('select')!.onchange = event => { sort = (event.target as HTMLSelectElement).value; draw() }
    host.onclick = event => {
      const button = (event.target as Element).closest<HTMLButtonElement>('button')
      if (!button || !host.contains(button)) return
      if (button.hasAttribute('data-trophy-refresh')) { void refresh(); return }
      if (button.dataset.trophyFilter) { filter = button.dataset.trophyFilter as Filter; draw(); return }
      if (button.dataset.trophyCategory) {
        const next = button.dataset.trophyCategory as Category
        category = category === next ? null : next; draw()
        host.querySelector<HTMLButtonElement>('[data-trophy-category="' + next + '"]')?.focus({ preventScroll: true })
      }
      if (button.dataset.trophyId) {
        selection = Number(button.dataset.trophyId); draw()
        host.querySelector<HTMLButtonElement>('[data-trophy-id="' + selection + '"]')?.focus({ preventScroll: true })
      }
    }
    if(owner!==trophyRoute().key||(!snapshot&&!error&&!pending)||(nativeSelected()&&!pending))void refresh()
    else draw()
  },
}
export { trophiesPage }
