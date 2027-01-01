import { t } from './i18n'
import { esc } from './ui'
import { panWallpaper, wallpaperFrame, wallpaperShade, WALLPAPER_MAX_WIDTH, WALLPAPER_MAX_HEIGHT, type WallpaperFit } from './wallpaper-layout'
import './wallpaper-editor.css'

export interface Composition { fit: WallpaperFit; x: number; y: number; zoom: number; blur: number; dim: number }
const defaults: Composition = { fit: 'cover', x: .5, y: .5, zoom: 1, blur: 0, dim: 0 }
const translate = (s: string) => esc(t(s))
const bound = (value: number, min: number, max: number, fallback: number) =>
  Number.isFinite(value) ? Math.min(max, Math.max(min, value)) : fallback

function composition(input?: Composition): Composition {
  return {
    fit: input?.fit === 'contain' ? 'contain' : 'cover',
    x: bound(input?.x ?? .5, 0, 1, .5), y: bound(input?.y ?? .5, 0, 1, .5),
    zoom: bound(input?.zoom ?? 1, 1, 3, 1),
    blur: bound(input?.blur ?? 0, 0, 100, 0), dim: bound(input?.dim ?? 0, 0, 100, 0),
  }
}

function paint(canvas: HTMLCanvasElement, source: ImageBitmap, settings: Composition, shade: number): void {
  const ctx = canvas.getContext('2d')
  if (!ctx) throw new Error(t('Unable to preview image.'))
  const w = canvas.width, h = canvas.height
  const f = wallpaperFrame(source.width, source.height, w, h, settings.fit, settings.x, settings.y, settings.zoom)
  ctx.fillStyle = '#08090d'
  ctx.fillRect(0, 0, w, h)
  ctx.imageSmoothingEnabled = true
  ctx.imageSmoothingQuality = 'high'
  ctx.filter = settings.blur > 0 ? 'blur(' + ((w / 960) * settings.blur * .09) + 'px)' : 'none'
  ctx.drawImage(source, f.sx, f.sy, f.sw, f.sh, f.dx, f.dy, f.dw, f.dh)
  ctx.filter = 'none'
  const alpha = Math.max(shade, settings.dim / 100 * .85)
  if (alpha > 0) {
    ctx.fillStyle = 'rgba(0,0,0,' + alpha + ')'
    ctx.fillRect(0, 0, w, h)
  }
}
function contrast(source: ImageBitmap, settings: Composition): number {
  const sample = document.createElement('canvas')
  sample.width = 24; sample.height = 14
  paint(sample, source, { ...settings, blur: 0, dim: 0 }, 0)
  const pixels = sample.getContext('2d')?.getImageData(0, 0, 24, 14).data
  return pixels ? wallpaperShade(pixels) : 0
}

export function exportWallpaper(source: ImageBitmap, selection: Composition): HTMLCanvasElement {
  const settings = composition(selection)
  const canvas = document.createElement('canvas')
  canvas.width = WALLPAPER_MAX_WIDTH
  canvas.height = WALLPAPER_MAX_HEIGHT
  paint(canvas, source, settings, contrast(source, settings))
  return canvas
}

function labelRange(id: string, label: string, low: number, high: number): string {
  const zoom = id === 'wall-zoom'
  return '<div class="wall-range' + (zoom ? ' wall-zoom' : '') + '"><label for="' + id + '">' + translate(label) +
    '</label><output for="' + id + '"></output>' +
    (zoom ? '<button type="button" data-wall-action="zoom-out" aria-label="' + translate('Zoom out') + '">−</button>' : '') +
    '<input type="range" id="' + id + '" min="' + low + '" max="' + high + '">' +
    (zoom ? '<button type="button" data-wall-action="zoom-in" aria-label="' + translate('Zoom in') + '">+</button>' : '') + '</div>'
}

export async function editWallpaper(
  workspace: HTMLElement, initial: File, original: Composition | undefined, decode: (file: File) => Promise<ImageBitmap>,
  save: (file: File, image: ImageBitmap, settings: Composition) => Promise<void>, restore: () => void,
): Promise<void> {
  let source = initial
  let image = await decode(source)
  if (!workspace.isConnected) { image.close(); return }
  let settings = composition(original)
  let showGuides = true, simulate = false, saving = false, closed = false, sequence = 0, frame = 0
  const previous = document.activeElement as HTMLElement | null
  const previousContent = document.createDocumentFragment()
  previousContent.append(...Array.from(workspace.childNodes))
  const editor = document.createElement('section')
  editor.className = 'wall-editor'
  editor.setAttribute('aria-label', t('Custom wallpaper editor'))
  editor.innerHTML =
    '<header class="wall-heading"><h2><button type="button" data-wall-action="cancel">' + translate('Appearance') +
    '</button><span aria-hidden="true">›</span>' + translate('Custom wallpaper editor') +
    '</h2><span class="wall-resolution">' + translate('Output') + ' · 3840 × 2160</span></header>' +
    '<div class="wall-main"><section class="wall-image"><h3>' + translate('Wallpaper preview') +
    '</h3><div class="wall-stage"><canvas width="960" height="540"></canvas>' +
    '<div class="wall-safe" aria-hidden="true"><span>' + translate('Top bar') + '</span><span>' +
    translate('Bottom bar') + '</span><i></i></div><div class="wall-ui" aria-hidden="true"><i></i><i></i><i></i></div>' +
    '<button class="wall-focal" type="button" aria-label="' + translate('Focal point. Use arrow keys to move it.') +
    '"><i></i></button></div><footer><span>' + translate('16:9 crop · Drag to reposition') + '</span></footer></section>' +
    '<aside class="wall-inspector"><div class="wall-fields"><h3>' + translate('Wallpaper source') +
    '</h3><input type="file" accept=".jpg,.jpeg,.png,.webp,image/jpeg,image/png,image/webp" hidden>' +
    '<button class="btn wall-import" type="button" data-wall-action="import"><svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M12 16V3m-5 5 5-5 5 5M4 14v6h16v-6"/></svg>' + translate('Import JPG / PNG / WebP') +
    '</button><div class="wall-source"></div><h3>' + translate('Fit & alignment') +
    '</h3><div class="wall-fit" role="group" aria-label="' + translate('Fit & alignment') +
    '"><button type="button" data-wall-fit="cover">' + translate('Fill') + '</button><button type="button" data-wall-fit="contain">' +
    translate('Fit') + '</button></div>' + labelRange('wall-zoom','Zoom',100,300) +
    '<div class="wall-position"><b>' + translate('Focal point & positioning') + '</b><p>' +
    translate('Drag the crosshair to set the crop center. You can also use the arrow keys.') +
    '</p><div><output class="wall-xy"></output><button class="btn sm" type="button" data-wall-action="center">' +
    translate('Center focal point') + '</button><button class="btn sm" type="button" data-wall-action="reset">' +
    translate('Reset positioning') + '</button></div></div><h3>' + translate('Preview options') +
    '</h3><label class="wall-switch"><input type="checkbox" id="wall-guides" checked>' + translate('Show launcher safe area guides') +
    '</label><label class="wall-switch"><input type="checkbox" id="wall-simulate">' + translate('Simulate launcher UI') +
    '</label><h3>' + translate('Glass blend') + '</h3>' + labelRange('wall-blur','Diffusion blur',0,100) +
    labelRange('wall-dim','Ambient dimming',0,100) + '</div>' +
    '<footer class="wall-actions"><p role="status"></p><div><button class="btn primary" type="button" data-wall-action="apply">' +
    translate('Apply') + '</button><button class="btn" type="button" data-wall-action="cancel">' + translate('Cancel') +
    '</button><button class="wall-restore" type="button" data-wall-action="restore">' +
    translate('Restore theme wallpaper') + '</button></div></footer></aside></div>'
  workspace.append(editor)
  workspace.classList.add('editing-wallpaper')
  const canvas = editor.querySelector('canvas')!
  const stage = editor.querySelector<HTMLElement>('.wall-stage')!
  const focal = editor.querySelector<HTMLButtonElement>('.wall-focal')!
  const file = editor.querySelector<HTMLInputElement>('[type=file]')!
  const status = editor.querySelector<HTMLElement>('[role=status]')!
  const range = (id: string) => editor.querySelector<HTMLInputElement>('#wall-' + id)!
  let shade = contrast(image, settings)
  let resolveDone: () => void
  const done = new Promise<void>(resolve => { resolveDone = resolve })
  function close(restoreTheme = false): void {
    if (closed) return
    closed = true
    observer.disconnect()
    resize.disconnect()
    cancelAnimationFrame(frame)
    image.close()
    editor.remove()
    if (workspace.isConnected) {
      workspace.classList.remove('editing-wallpaper')
      workspace.append(previousContent)
      previous?.focus({preventScroll:true})
    }
    if (restoreTheme) restore()
    resolveDone()
  }
  const observer = new MutationObserver(() => { if (!editor.isConnected) close() })
  observer.observe(document.body, { childList: true, subtree: true })
  const resize = new ResizeObserver(([entry]) => {
    const width = Math.min(WALLPAPER_MAX_WIDTH, Math.max(1, Math.round(entry.contentRect.width * window.devicePixelRatio)))
    const height = Math.max(1, Math.round(width * 9 / 16))
    if (width === canvas.width && height === canvas.height) return
    canvas.width = width
    canvas.height = height
    refresh()
  })
  resize.observe(stage)
  const refresh = (recheck = false) => {
    if (recheck) shade = contrast(image, settings)
    const s = settings
    for (const [id, value] of [['zoom', Math.round(s.zoom * 100)], ['blur', s.blur], ['dim', s.dim]] as const) {
      range(id).value = String(value)
      editor.querySelector<HTMLOutputElement>('output[for=wall-' + id + ']')!.value = value + '%'
    }
    range('zoom').disabled = s.fit === 'contain'
    editor.querySelector<HTMLButtonElement>('[data-wall-action=zoom-out]')!.disabled = s.fit === 'contain' || s.zoom <= 1
    editor.querySelector<HTMLButtonElement>('[data-wall-action=zoom-in]')!.disabled = s.fit === 'contain' || s.zoom >= 3
    editor.querySelector<HTMLElement>('.wall-source')!.textContent = source.name + ' · ' + (source.size / 1048576).toFixed(1) + ' MB'
    editor.querySelector<HTMLOutputElement>('.wall-xy')!.value = 'X: ' + Math.round((s.x-.5)*100) + '%  Y: ' + Math.round((s.y-.5)*100) + '%'
    stage.dataset.guides = String(showGuides)
    stage.dataset.simulate = String(simulate)
    stage.dataset.fit = s.fit
    focal.disabled = s.fit === 'contain'
    focal.style.left = s.x*100 + '%'
    focal.style.top = s.y*100 + '%'
    for (const button of editor.querySelectorAll<HTMLButtonElement>('[data-wall-fit]')) button.setAttribute('aria-pressed', String(button.dataset.wallFit === s.fit))
    cancelAnimationFrame(frame)
    frame = requestAnimationFrame(() => { if (!closed) paint(canvas,image,settings,shade) })
  }
  editor.addEventListener('input', event => {
    const target = event.target as HTMLInputElement
    if (target.id === 'wall-zoom') settings.zoom = Number(target.value)/100
    if (target.id === 'wall-blur') settings.blur = Number(target.value)
    if (target.id === 'wall-dim') settings.dim = Number(target.value)
    if (target.id === 'wall-guides') showGuides = target.checked
    if (target.id === 'wall-simulate') simulate = target.checked
    refresh(target.id === 'wall-zoom')
  })
  file.onchange = async () => {
    const next = file.files?.[0]
    file.value = ''
    if (!next) return
    const token = ++sequence
    try {
      const bitmap = await decode(next)
      if (token !== sequence || closed || saving) { bitmap.close(); return }
      image.close(); image = bitmap; source = next; settings = composition()
      status.textContent = ''; refresh(true)
    } catch (error) {
      if (!closed && token === sequence) status.textContent = String(error)
    }
  }
  editor.addEventListener('keydown', event => {
    if (event.key === 'Escape' && !saving) {
      event.preventDefault(); event.stopPropagation(); close()
    }
    if (event.target === focal && settings.fit === 'cover' && ['ArrowUp','ArrowDown','ArrowLeft','ArrowRight'].includes(event.key)) {
      event.preventDefault(); event.stopPropagation()
      const step = event.shiftKey ? .05 : .01
      settings.x = bound(settings.x + (event.key === 'ArrowRight' ? step : event.key === 'ArrowLeft' ? -step : 0),0,1,.5)
      settings.y = bound(settings.y + (event.key === 'ArrowDown' ? step : event.key === 'ArrowUp' ? -step : 0),0,1,.5)
      refresh(true)
    }
  })
  stage.addEventListener('pointerdown', event => {
    if (saving || settings.fit !== 'cover' || event.button !== 0) return
    const box = stage.getBoundingClientRect()
    if (!box.width || !box.height) return
    const mark = focal.contains(event.target as Node)
    const initial = { ...settings }
    const origin = wallpaperFrame(image.width,image.height,canvas.width,canvas.height,'cover',initial.x,initial.y,initial.zoom)
    stage.setPointerCapture(event.pointerId)
    const move = (next: PointerEvent) => {
      const dx = (next.clientX-event.clientX)/box.width, dy = (next.clientY-event.clientY)/box.height
      Object.assign(settings, mark ? {
        x: bound(initial.x+dx,0,1,.5), y: bound(initial.y+dy,0,1,.5),
      } : panWallpaper(image.width,image.height,origin,initial.x,initial.y,dx,dy))
      refresh()
    }
    const up = () => {
      stage.removeEventListener('pointermove',move)
      stage.removeEventListener('lostpointercapture',up)
      if (!closed) refresh(true)
    }
    stage.addEventListener('pointermove',move)
    stage.addEventListener('lostpointercapture',up)
  })
  editor.onclick = async event => {
    const button = (event.target as Element).closest<HTMLButtonElement>('button')
    if (!button || saving) return
    if (button.dataset.wallFit) { settings.fit = button.dataset.wallFit === 'contain' ? 'contain' : 'cover'; refresh(true); return }
    switch (button.dataset.wallAction) {
      case 'cancel': close(); break
      case 'restore': close(true); break
      case 'import': file.click(); break
      case 'zoom-in':
      case 'zoom-out': {
        const step = button.dataset.wallAction === 'zoom-in' ? 5 : -5
        settings.zoom = Math.min(300, Math.max(100, Math.round(settings.zoom * 100) + step)) / 100
        refresh(true)
        break
      }
      case 'center': settings.x = .5; settings.y = .5; refresh(true); break
      case 'reset': settings.x = .5; settings.y = .5; settings.zoom = 1; refresh(true); break
      case 'apply': {
        saving = true
        button.disabled = true
        status.textContent = t('Saving…')
        try { await save(source,image,{...settings}); close() }
        catch (error) { if (!closed) status.textContent = String(error) }
        finally { saving = false; button.disabled = false }
      }
    }
  }
  refresh()
  editor.querySelector<HTMLButtonElement>('.wall-import')?.focus({preventScroll:true})
  await done
}
