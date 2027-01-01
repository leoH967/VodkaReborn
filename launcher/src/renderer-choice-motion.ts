// A renderer choice is a two-button tab-like track with aria-pressed, not a
// different renderer state system. Reuse the exact primary navigation lens.
import { installNavigation } from './navigation-glass'
import './renderer-choice-motion.css'
import './reborn-tidal-surfaces.css'

type Renderer = 'classic' | 'native'
let former: Renderer | null = null
let active: { nav: HTMLElement; controller: AbortController; sync: () => void } | undefined

export function rememberRendererSwitch(previous: Renderer): void {
  former = previous
}
export function mountRendererNavigation(nav: HTMLElement): void {
  if (active?.nav === nav) { active.sync(); return }
  active?.controller.abort()
  const controller = new AbortController()
  const from = former ? nav.querySelector<HTMLElement>('[data-renderer="' + former + '"]') : null
  former = null
  let sync = () => {}
  let firstFrame = 0
  let flightFrame = 0
  const live = () => nav.isConnected && !controller.signal.aborted
  const install = () => {
    if (!live()) return
    sync = installNavigation(nav, controller.signal, {
      selectedSelector: '[aria-pressed=true]',
      itemSelector: '[data-renderer]',
      from,
    })
    nav.dataset.rendererMotionReady = '1'
  }
  const selected = nav.querySelector<HTMLElement>('[aria-pressed=true]')
  const pill = nav.querySelector<HTMLElement>('.nav-pill')
  if (from && from !== selected && from.offsetWidth && pill && !window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
    // Renderer changes replace a whole pane. Classic in particular builds its
    // settings rows and inspector synchronously after mounting this selector;
    // a navigation flight started during that work can be nearly over by its
    // first paint. Hold the real prior selection through one stable frame,
    // then invoke the very same primary-navigation flight on the next frame.
    const seed = () => {
      pill.style.left = from.offsetLeft + 'px'
      pill.style.width = from.offsetWidth + 'px'
      nav.dataset.rendererMotionReady = '1'
    }
    seed()
    firstFrame = requestAnimationFrame(() => {
      if (!live()) return
      seed() // measure again after the new settings pane completes its layout
      flightFrame = requestAnimationFrame(install)
    })
    controller.signal.addEventListener('abort', () => {
      cancelAnimationFrame(firstFrame)
      cancelAnimationFrame(flightFrame)
    }, { once:true })
  } else install()
  active = { nav, controller, sync: () => sync() }
  // Release the resize observer when the pane is replaced by another page.
  const removal = new MutationObserver(() => {
    if (!nav.isConnected) {
      controller.abort()
      if (active?.nav === nav) active = undefined
    }
  })
  const pane = nav.closest('#pane')?.parentElement ?? nav.parentElement
  if (pane) removal.observe(pane, { childList:true, subtree:true })
  controller.signal.addEventListener('abort', () => removal.disconnect(), { once:true })
}
