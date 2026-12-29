import { invoke } from '@tauri-apps/api/core'
import { icons } from '../controls'
import { esc } from '../ui'
import { state } from '../state'
import { views } from '../views'
import { profileEditBlocked } from '../render'
import { setNotice } from '../feedback'
import { confirmAction } from '../confirm'

type Project = { repo: string; title: string; desc: string; category: string; stars: number; works: number; date: string }
type Asset = { name: string; tag: string; size: number; digest: string | null; url: string }
let browse = false
let projects: Project[] = []
let loading = false
let error = ''
let query = ''
let category = ''
let order = 'popular'
let limit = 24
let reported = false
let working = ''
const bytes = (n: number) => n >= 1048576 ? (n / 1048576).toFixed(1) + ' MB' : Math.ceil(n / 1024) + ' KB'
const redraw = () => { if (state.tab === 'Mods') views.renderPane() }

async function load() {
  if (loading) return
  loading = true
  error = ''
  redraw()
  try { projects = await invoke<Project[]>('mod_catalog') }
  catch (e) { error = String(e) }
  finally { loading = false; redraw() }
}

function filteredProjects() {
  const words = query.trim().toLowerCase().split(/\s+/)
  const matches = projects.filter(p => (!category || category === p.category) && (!reported || p.works > 0) &&
    words.every(word => [p.title, p.repo, p.desc, p.category].some(v => v.toLowerCase().includes(word))))
  matches.sort((a,b) => order === 'name' ? a.title.localeCompare(b.title) :
    order === 'new' ? (b.date || '').localeCompare(a.date || '') : b.stars - a.stars || b.works - a.works)
  return matches
}

function resultCount(count: number) {
  return `${count} ${count === 1 ? 'project' : 'projects'} · Portwatch / GitHub`
}

function results(matches: Project[]) {
  if (!projects.length && loading) return '<p role="status">Loading Portwatch projects…</p>'
  if (!projects.length && error) return ''
  if (!matches.length) return '<div class="rb-empty">No projects match your filters. <button class="btn sm" data-rb="clear">Clear filters</button></div>'
  return `<div class="rb-grid">${matches.slice(0,limit).map(p => `<article class="rb-item frost">
      <header><span>${esc(p.category)}</span><small title="GitHub stars">${p.stars.toLocaleString()}</small></header>
      <h3 dir="auto" title="${esc(p.title)}">${esc(p.title)}</h3><small dir="ltr" title="${esc(p.repo)}">${esc(p.repo.replace('/', ' / '))}</small>
      <p dir="auto">${esc(p.desc || 'See release files for details.')}</p>
      <footer><small>${p.works ? '✓ ' + p.works + (p.works === 1 ? ' Vodka report' : ' Vodka reports') : 'Untested on Vodka'}</small>
      <button class="btn sm" data-rb="files" data-repo="${esc(p.repo)}" aria-label="View files · ${esc(p.title)}" ${working ? 'disabled' : ''}>View files ${icons.arrowRight}</button></footer>
    </article>`).join('')}</div>
    ${matches.length > limit ? '<button class="btn rb-more" data-rb="more">Show more</button>' : ''}`
}

export function catalogPage(installed: () => string) {
  if (!browse) return installed()
  const matches = filteredProjects()
  return `<section class="rb-browser">
    <div class="rb-tabs">
      <button class="btn sm ghost" aria-label="Back to installed mods" title="Back to installed mods" data-rb="back"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M20 12H4m7-7-7 7 7 7"/></svg></button>
      <h1>Browse mods</h1>
      <span class="rb-count" aria-live="polite">${resultCount(matches.length)}</span>
      <button class="btn sm" data-rb="downloads">${icons.folder} Downloads folder</button>
    </div>
    <div class="rb-tools"><label>${icons.search}<input id="rb-query" type="search" placeholder="Search mods, authors, or keywords…" aria-label="Search mods" value="${esc(query)}"></label>
    <div class="select-wrap">
      <select class="select-native" id="rb-order" aria-label="Sort projects">${[['popular','Most stars'],['new','Newest'],['name','Name A–Z']].map(([id,name]) => `<option value="${id}" ${id===order?'selected':''}>Sort: ${name}</option>`).join('')}</select>
      <span class="select-chevron">${icons.chevron}</span>
    </div>
    <button class="btn sm" data-rb="refresh" ${loading?'disabled':''}>${icons.refresh}${loading?'Loading…':'Refresh'}</button></div>
    <div class="rb-filters">${['',...new Set(projects.map(p=>p.category).sort())].map(c=>`<button id="rb-filter-${encodeURIComponent(c)}" data-rb="filter" data-cat="${esc(c)}" aria-pressed="${category===c}">${esc(c || 'All')}</button>`).join('')}
      <button id="rb-reported" data-rb="reported" aria-pressed="${reported}" title="Community reports for original Vodka, not verified on Reborn">✓ Vodka reports</button></div>
    ${error?`<p class="callout" role="alert">${esc(error)} <button class="btn sm" data-rb="refresh">Retry</button></p>`:''}
    ${working?`<p class="callout" role="status">${esc(working)}</p>`:''}
    <div id="rb-results">${results(matches)}</div></section>`
}

async function choose(project: Project, refresh: () => Promise<void>) {
  if (working) return
  const dialog = document.createElement('dialog')
  dialog.className = 'save-confirm rb-dialog'
  dialog.setAttribute('aria-labelledby','rb-title')
  dialog.innerHTML = `<small>${esc(project.repo)}</small><h2 id="rb-title">${esc(project.title)}</h2>
    ${state.mods?.vise && project.repo.toLowerCase().endsWith('/vise') ? '<p class="mod-warning"><strong>VISE is already installed.</strong> Replacing it can break Reborn’s pause menu. Install individual plugins instead.</p>' : ''}
    <p>${esc(project.desc)}</p><p class="mod-warning">Community files can run code. Check the author and requirements before enabling. Vodka reports do not guarantee Reborn compatibility.</p>
    <div class="rb-files" role="status">Checking the latest GitHub release…</div>
    <form method="dialog" class="version-actions"><button class="btn sm" autofocus>Close</button></form>`
  document.body.append(dialog)
  dialog.onclose = () => dialog.remove()
  dialog.showModal()
  const area = dialog.querySelector<HTMLElement>('.rb-files')!
  try {
    const kerosene = project.repo.toLowerCase()==='acdevkit/kerosene'
    const assets = (await invoke<Asset[]>('mod_files',{repo:project.repo})).filter(a=>!kerosene || a.name.endsWith('-larp.zip'))
    if (!dialog.open) return
    if (!assets.length) { area.textContent='No supported files in the latest release (ZIP, 7Z, RAR, DLL or ASI up to 128 MB).'; return }
    area.innerHTML = `<small>Latest stable · ${esc(assets[0].tag)}</small>${assets.map((a,i)=>`<div class="rb-file">
      <span>${esc(a.name)}<small>${bytes(a.size)} · ${a.digest?'SHA-256 available':'No publisher checksum'}</small></span>
      <button class="btn sm" data-file="${i}">Download</button>
      ${/\.(zip|asi|dll|luau)$/i.test(a.name) && !state.config.linux ? `<button class="btn sm primary" data-file="${i}" data-install="yes" ${profileEditBlocked()?'disabled':''}>Review install</button>`:''}</div>`).join('')}
      <p>${kerosene?'LARP edition for Reborn · Includes ViceHook and Kerosene. ':''}Review install downloads and checks files before you approve. Download only saves the package.</p>`
    area.onclick = async event => {
      const button=(event.target as HTMLElement).closest<HTMLButtonElement>('[data-file]')
      if (!button || working) return
      const asset=assets[Number(button.dataset.file)]
      const install=!!button.dataset.install
      const core=state.config.paths.larpExe
      if (install && profileEditBlocked()) return
      if (install && !core) { area.textContent='Choose vodka-reborn.exe in Settings → Launcher → Folders first.'; return }
      dialog.close()
      working='Downloading '+asset.name+' · '+bytes(asset.size)
      if (install) state.modsBusy=true
      redraw()
      try {
        const args={config:state.config,repo:project.repo,asset,install}
        if (!install) {
          setNotice('Downloaded · '+await invoke<string>('download_mod',args))
          return
        }
        const plan=await invoke<{id:string;paths:string[];native:boolean}>('download_mod',args)
        try {
          if(state.tab!=='Mods'||core!==state.config.paths.larpExe) return
          const off=plan.native && (state.config.launch.disableNativeMods || state.mods?.noMods)
          const accepted=await confirmAction('Install '+project.title+'?',
            `<p>${esc(project.repo)} · ${esc(asset.tag)} · ${plan.paths.length} files</p>
             <p>Only install code you trust. Plugins load when you start the game. Existing files will not be replaced.</p>
             ${off?'<p>Native mods are off. Enable them under Installed before playing.</p>':''}
             <details open><summary>Install locations</summary><div class="rb-paths">${plan.paths.map(p=>`<div dir="ltr">${esc(p)}</div>`).join('')}</div></details>`, 'Install')
          if(!accepted || core!==state.config.paths.larpExe || state.updateInstalling) return
          working='Installing '+project.title
          redraw()
          await invoke('install_mod',{config:state.config,id:plan.id})
          browse=false
          await refresh()
          setNotice(project.title+' installed. '+(off?'Enable native mods before playing.':'Start the game to load it.'))
        } finally { await invoke('discard_mod',{id:plan.id}).catch(()=>{}) }
      } catch(e) { setNotice(e,true) }
      finally {
        working=''
        if (install) { state.modsBusy=false; state.runtimeAuto?.settled() }
        redraw()
      }
    }
  } catch(e) { area.textContent=String(e).includes('404')?'No public stable release found on GitHub.':String(e) }
}

export function mountCatalog(refresh: () => Promise<void>) {
  const update = () => {
    const matches = filteredProjects()
    const count = document.querySelector('.rb-count')
    if (count) count.textContent = resultCount(matches.length)
    const box = document.getElementById('rb-results')
    if (box) box.innerHTML = results(matches)
  }
  const input = document.querySelector<HTMLInputElement>('#rb-query')
  if (input) input.oninput=()=>{query=input.value;limit=24;update()}
  const select = document.querySelector<HTMLSelectElement>('#rb-order')
  if(select) select.onchange=()=>{order=select.value;limit=24;update()}
  for (const root of document.querySelectorAll<HTMLElement>('.rb-actions, .rb-browser, .mod-list > [data-rb=browse]')) root.onclick=async event=>{
    const b=(event.target as HTMLElement).closest<HTMLButtonElement>('[data-rb]')
    if(!b)return
    event.stopPropagation()
    switch(b.dataset.rb){
      case 'back': browse=false;redraw();document.querySelector<HTMLButtonElement>('[data-rb=browse]')?.focus();break
      case 'browse':
        browse=true
        if(!projects.length&&!loading) void load()
        else redraw()
        document.getElementById('rb-query')?.focus()
        break
      case 'downloads': await invoke('show_mod_downloads').catch(e=>setNotice(e,true));break
      case 'refresh': await load();break
      case 'more': {
        const firstNew = limit
        limit += 24
        update()
        document.querySelectorAll<HTMLButtonElement>('#rb-results [data-rb=files]')[firstNew]?.focus({preventScroll:true})
        break
      }
      case 'clear':
        category=query='';reported=false;limit=24;redraw()
        document.getElementById('rb-query')?.focus()
        break
      case 'filter': category=b.dataset.cat||'';limit=24;redraw();break
      case 'reported': reported=!reported;limit=24;redraw();break
      case 'files': {
        const p=projects.find(item=>item.repo===b.dataset.repo)
        if(p)await choose(p,refresh)
      }
    }
  }
}
