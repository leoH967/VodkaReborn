import { esc } from './ui'
import { tx } from './render'
import type { Tab } from './types'
import { t } from './i18n'
import { chooseWallpaper, customWallpaperUrl, importWallpaper, syncCustomWallpaper } from './custom-wallpaper'
let wallpaperListening = false

const outlines: Partial<Record<Tab, string>> = {
  Play: 'M1.8 11.3 12 2.9l10.2 8.4 M4.6 9.2v11h5.2v-7h4.4v7h5.2v-11',
  Native: 'M6 5h12a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1z M9 9h6v6H9z M8 2v3m4-3v3m4-3v3M8 19v3m4-3v3m4-3v3M2 8h3m-3 4h3m-3 4h3m14-8h3m-3 4h3m-3 4h3',
  Settings: 'M9.7 2h4.6l.5 2.3 1.9.9 2.1-1.3 3.1 3.5-1.4 2 .5 1.5 2 .7v3.1l-2.3.6-.9 1.7 1.1 1.9-3 2.7-2-1.4-1.8.5L13.6 23H10l-.6-2.5-1.9-.7-1.9 1.3-3-3.1 1.2-2-.8-1.9-2-.6v-3.6l2.3-.6.8-1.8-1.2-2 3-2.7 2 1.3 1.4-.4Z M16 12a4 4 0 1 1-8 0 4 4 0 1 1 8 0',
  Saves: 'M4 3h12l5 5v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 1-2Z M7 3v6h9V3 M7 21v-8h10v8 M13 5v2',
  Trophies: 'M7 3h10v6c0 4-2 7-5 7S7 13 7 9V3 M7 5H3v3c0 4 2 6 6 6 M17 5h4v3c0 4-2 6-6 6 M12 16v5 M8 21h8',
  Mods: 'M8.2 10.2a5.5 5.5 0 0 1-6-7l3.6 3.6L8 4.5 5.7 2.1A5.3 5.3 0 0 1 12 8l9 9a2.6 2.6 0 0 1-3.6 3.7L8.2 10.2Z M14 9l4-4V3l3-1 1 1-1 3h-2l-4 4 M9 12l-6.5 6.4A2 2 0 0 0 5.4 21l6.6-6.4',
  System: 'M4 3.5h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2v-10a2 2 0 0 1 2-2Z M12 17.5V21 M7 21h10',
}

export function navIcon(tab: Tab): string {
  return `<svg aria-hidden="true" viewBox="0 0 24 24" stroke="currentColor" fill="none" stroke-width="1.55" stroke-linecap="round" stroke-linejoin="round"><path d="${outlines[tab]}"/></svg>`
}

export function updateAppearance(): void {
  if (!wallpaperListening) {
    window.addEventListener('reborn-wallpaper-updated', updateAppearance)
    wallpaperListening = true
  }
  syncCustomWallpaper()
  const host = document.getElementById('wallpaper-controls')
  if (!host) return
  const root = document.documentElement
  const material = root.dataset.material
  const dark = material === 'obsidian'
  const options = material === 'void' ? ['void', 'event-horizon'] : dark ? ['obsidian', 'curve'] : ['tidal', 'tsunami']
  const alternate = material === 'void' ? 'Event Horizon' : dark ? 'Curve' : 'Tsunami'
  if (host.dataset.material !== root.dataset.material) {
    host.dataset.material = root.dataset.material
    host.innerHTML = `<strong>${tx('Wallpaper')}</strong><div class="wallpaper-choices">${options.map((name,i) =>
      `<button type="button" data-wall="${i ? 'alternate' : 'v'}"><img alt="" src="/brand/${name}.${material === 'void' ? 'png' : 'jpg'}"><span>${i ? esc(alternate) : 'V'}</span></button>`).join('')}
      <button type="button" data-wall="custom" hidden><img alt=""><span>${tx('Custom wallpaper')}</span></button></div>
      <div class="wallpaper-management">
        <input type="file" hidden accept="image/jpeg,image/png,image/webp,.jpg,.jpeg,.png,.webp" aria-label="${tx('Import local wallpaper')}">
        <button type="button" class="btn sm" data-wall-action="edit">${tx('Custom wallpaper editor')}</button>
        <button type="button" class="btn sm" data-wall-action="import">${tx('Import local wallpaper')}</button>
        <button type="button" class="btn sm" data-wall-action="default">${tx('Restore default')}</button>
        <small class="wallpaper-import-status" role="status"></small>
      </div>
      <button class="btn sm" data-action="open-link" data-link="website">GitHub ↗</button>`
    const input=host.querySelector<HTMLInputElement>('input[type=file]')!
    const status=host.querySelector<HTMLElement>('.wallpaper-import-status')!
    const open=(file?:File)=>{
      status.textContent=''
      void importWallpaper(file).catch(error=>{status.textContent=error instanceof Error?error.message:t('Unable to preview image.')})
    }
    host.onclick = event => {
      const button=(event.target as Element).closest<HTMLButtonElement>('button')
      if (!button || !host.contains(button)) return
      if(button.dataset.wallAction==='edit'){open();return}
      if(button.dataset.wallAction==='import'){status.textContent='';input.click();return}
      if(button.dataset.wallAction==='default'){chooseWallpaper('v');return}
      const wall=button.dataset.wall
      if(wall==='v'||wall==='alternate'||wall==='custom')chooseWallpaper(wall)
    }
    input.onchange=()=>{
      const file=input.files?.[0];input.value=''
      if(file)open(file)
    }
  }
  const url=customWallpaperUrl()
  const custom=host.querySelector<HTMLButtonElement>('button[data-wall=custom]')!
  const thumb=custom.querySelector('img')!
  custom.hidden=!url
  host.classList.toggle('has-custom-wallpaper',!!url)
  if(url&&thumb.getAttribute('src')!==url)thumb.src=url
  else if(!url)thumb.removeAttribute('src')
  for (const button of host.querySelectorAll('button[data-wall]'))
    button.setAttribute('aria-pressed', String(button.getAttribute('data-wall') === root.dataset.wall))
}


// The displacement texture represents a rounded lens cross-section. It is
// generated once, independent of screen resolution. Neutral channels leave
// the centre untouched, the curved shoulders bend the blurred scene inward.
export function installRefraction(): void {
  if (document.getElementById('edge-glass') || !CSS.supports('backdrop-filter','url(#edge-glass)')) return
  const texture = document.createElement('canvas')
  texture.width = 480
  texture.height = 240
  const ctx = texture.getContext('2d')
  if (!ctx) return
  const { width, height } = texture
  const map = ctx.createImageData(width, height)
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const radius = 24
      const dx = Math.max(0, radius - Math.min(x, width - 1 - x))
      const dy = Math.max(0, radius - Math.min(y, height - 1 - y))
      const distance = Math.hypot(dx, dy)
      const weight = Math.min(distance / radius, 1) ** 3 * 118 / radius
      const i = (y * width + x) * 4
      map.data[i] = 128 + dx * weight * (x < width / 2 ? 1 : -1)
      map.data[i + 1] = 128 + dy * weight * (y < height / 2 ? 1 : -1)
      map.data[i + 3] = 255
    }
  }
  ctx.putImageData(map, 0, 0)
  const svg = document.createElementNS('http://www.w3.org/2000/svg','svg')
  svg.setAttribute('width','0')
  svg.setAttribute('height','0')
  svg.style.position = 'absolute'
  svg.setAttribute('aria-hidden','true')
  svg.innerHTML = `<defs><filter id="edge-glass" x="0%" y="0%" width="100%" height="100%" color-interpolation-filters="sRGB">
    <feImage href="${texture.toDataURL()}" preserveAspectRatio="none" result="normals"/>
    <feDisplacementMap in="SourceGraphic" in2="normals" scale="26" xChannelSelector="R" yChannelSelector="G"/>
  </filter></defs>`
  document.body.append(svg)
}
