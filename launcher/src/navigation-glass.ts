// The tabs keep their layout. Only the lens moves. Sample its presentation
// position before replacing a flight so a second selection can redirect it.
type NavigationSelection = {
  selectedSelector?: string
  itemSelector?: string
  // A renderer switch remounts its pane. Start the new pill at the previous
  // real selection in the freshly measured track to keep the same motion.
  from?: HTMLElement | null
}
export function installNavigation(nav: HTMLElement, signal: AbortSignal, selection: NavigationSelection = {}): () => void {
  const pill = nav.querySelector<HTMLElement>('.nav-pill')!
  const reduced = window.matchMedia('(prefers-reduced-motion: reduce)')
  let selected: HTMLElement | null = null
  let flight: Animation | undefined
  let pulse: Animation | undefined
  let pop: Animation | undefined
  let destination = ''
  const selectedSelector = selection.selectedSelector ?? '[aria-selected=true]'
  const itemSelector = selection.itemSelector ?? '[role=tab]'
  const from = selection.from
  if (from && nav.contains(from) && from.offsetWidth) {
    pill.style.left = from.offsetLeft + 'px'
    pill.style.width = from.offsetWidth + 'px'
    selected = from
    destination = from.offsetLeft + '/' + from.offsetWidth
  }
  function sync(): void {
    const tab = nav.querySelector<HTMLElement>(selectedSelector)
    if (!tab || !tab.offsetWidth) return
    const x = tab.offsetLeft
    const width = tab.offsetWidth
    const next = x + '/' + width
    if (selected === tab && destination === next) return
    const move = selected && selected !== tab && !reduced.matches
    const left = pill.offsetLeft
    const startWidth = pill.offsetWidth
    flight?.cancel()
    pill.style.left = x + 'px'
    pill.style.width = width + 'px'
    selected = tab
    destination = next
    if (!move) return
    const delta = x + width / 2 - left - startWidth / 2
    const stretch = Math.min(Math.abs(delta) * .38, width * .86)
    const frame = (offset: number, progress: number, extra: number) => {
      const w = startWidth + (width - startWidth) * progress + extra
      return { offset, left: (left + (startWidth - w) / 2 + delta * progress) + 'px', width: w + 'px' }
    }
    const duration = Math.min(410, 285 + 25 * Math.abs(delta) / width)
    // Sample a continuous eased trajectory, with the leading edge arriving first.
    const frames = Array.from({ length: 41 }, (_, i) => {
      const t = i / 40
      const progress = 1 - (1 - t) ** 3 * (1 - 1.6 * t)
      const swell = 256 / 27 * t * (1 - t) ** 3
      return frame(t, progress, stretch * swell)
    })
    flight = pill.animate(frames, { duration })
    pop?.cancel()
    pop = tab.querySelector('svg')?.animate([
      { transform: 'scale(1)' }, { transform: 'scale(1.16)', offset: .36 },
      { transform: 'scale(.98)', offset: .78 }, { transform: 'scale(1)' },
    ], { duration: 280, easing: 'ease-out' })
    if (!pulse || pulse.playState !== 'running') press()
  }
  function press(): void {
    if (reduced.matches) return
    const start = getComputedStyle(nav).transform
    pulse?.cancel()
    pulse = nav.animate([{ transform: start }, { transform: 'scale(1.016,1.055)', offset:.36 },
      { transform: 'scale(1)' }], { duration:280, easing:'ease-out' })
  }
  nav.addEventListener('pointerdown', event => {
    if (event.button === 0 && (event.target as Element).closest(itemSelector)) press()
  }, { signal })
  reduced.addEventListener('change', () => {
    if (reduced.matches) { flight?.cancel(); pulse?.cancel(); pop?.cancel() }
  }, { signal })
  const observer = new ResizeObserver(sync)
  signal.addEventListener('abort', () => { observer.disconnect(); flight?.cancel(); pulse?.cancel(); pop?.cancel() }, { once:true })
  observer.observe(nav)
  for (const tab of nav.querySelectorAll(itemSelector)) observer.observe(tab)
  sync()
  return sync
}
