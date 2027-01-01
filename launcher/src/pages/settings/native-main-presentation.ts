// Presentation only: Native's existing verified controls and title catalogue
// keep their original DOM select/input nodes, IDs, eligibility, IPC and values.
// Main Settings uses Classic's flat rows, dropdowns, headings and inspector;
// the separate Native Quick Settings page is deliberately untouched.
import { icons } from '../../controls'
import { closeDropdown, syncDropdowns } from '../../dropdown'
import { t } from '../../i18n'
import './native-main-presentation.css'

type Category = 'display' | 'graphics' | 'advanced' | 'controls' | 'launcher'
let dispose: (() => void) | undefined
let search = ''
let selected = ''

export function unmountNativePresentation(): void {
  dispose?.()
  dispose = undefined
}

function node<K extends keyof HTMLElementTagNameMap>(kind: K, className = '', text = ''): HTMLElementTagNameMap[K] {
  const element = document.createElement(kind)
  element.className = className
  if (text) element.textContent = text
  return element
}
function directText(element: Element): string {
  return Array.from(element.childNodes).filter(child => child.nodeType === Node.TEXT_NODE)
    .map(child => child.textContent?.trim() ?? '').filter(Boolean).join(' ')
}
function makeGroup(title: string, section?: 'display' | 'graphics'): { group: HTMLElement; rows: HTMLElement } {
  const group = node('section', 'adv-section native-main-group')
  group.dataset.nativeMainGroup = '1'
  if (section) group.dataset.nativeSetting = section
  const heading = node('h3', 'adv-section-title', title)
  const rows = node('div', 'flat-rows')
  group.append(heading, rows)
  return { group, rows }
}

const directHelp: Record<string, string> = {
  'eh-resolution': 'The output resolution used by the Native renderer.',
  'eh-native-display': 'Choose whether the game starts borderless or in a window.',
  'eh-fg-display': 'Choose whether the game starts borderless or in a window.',
  'eh-native-present': 'Matches frames to the display’s refresh rate to prevent tearing. Adds input latency.',
  'eh-native-fps': 'Sets the Native frame rate cap.',
  'eh-native-fps-custom': 'Sets the Native frame rate cap.',
  'eh-native-console-profile': 'The console profile sets the starting Native graphics values.',
  'eh-native-graphics-preset': 'The preset sets Native title graphics values. You can adjust individual settings afterwards.',
  'eh-upscaler': 'Choose the renderer’s upscaling method.',
  'eh-scale': 'Lower modes render fewer pixels for higher frame rates. DLAA renders at full resolution for the sharpest image.',
  'eh-fg-quality': 'Lower modes render fewer pixels for higher frame rates. DLAA renders at full resolution for the sharpest image.',
  'eh-native-texture': 'Adjusts Native texture detail independently of Classic.',
  'eh-candidate-framegen': 'Inserts generated frames between rendered ones for smoother motion. It adds some input latency, so turn it on only when the game already runs at 40 FPS or more.',
  'eh-fg-mode': 'Inserts generated frames between rendered ones for smoother motion. It adds some input latency, so turn it on only when the game already runs at 40 FPS or more.',
}

function presentRow(label: HTMLLabelElement, sequence: number): HTMLElement | null {
  const control = label.querySelector<HTMLSelectElement | HTMLInputElement>('select, input')
  if (!control) return null
  const titleLabel = label.querySelector<HTMLElement>(':scope > span')
  const title = directText(label) || (titleLabel ? directText(titleLabel) : '') ||
    control.getAttribute('aria-label') || ''
  const about = label.querySelector('.native-title-about')?.textContent?.trim() ||
    (directHelp[control.id] ? t(directHelp[control.id]) : '')
  const risks = Array.from(label.querySelectorAll('.native-title-risk')).map(el => el.textContent?.trim() ?? '').filter(Boolean)
  const row = node('div')
  // Transfer the original label's actual visibility/configuration attributes.
  // The identical control (with its already mounted onchange handler) moves.
  for (const att of Array.from(label.attributes)) row.setAttribute(att.name, att.value)
  row.classList.add('setting-row', 'native-main-row')
  row.dataset.nativeMainRow = '1'
  row.dataset.nativeMainTitle = title
  row.dataset.nativeMainAbout = about
  row.dataset.nativeMainRisk = risks.join('\n')
  if (!control.id) control.id = 'eh-title-option-' + (control.dataset.nativeTitleKey ?? String(sequence))
  row.dataset.nativeMainKey = control.id
  const info = node('div', 'setting-info')
  const line = node('div', 'setting-label-row')
  const name = node('label', 'setting-label', title)
  name.htmlFor = control.id
  line.append(name)
  info.append(line)
  const cell = node('div', 'setting-control-cell native-main-value')
  if (control instanceof HTMLSelectElement) {
    control.classList.add('select-native')
    // Real Classic dropdown enhancement copies labels, selected value, and
    // disabled/hidden choices from this same select. No shadow select.
    const wrap = node('div', 'select-wrap')
    wrap.append(control)
    const arrow = node('span', 'select-chevron')
    arrow.innerHTML = icons.chevron
    wrap.append(arrow)
    cell.append(wrap)
  } else {
    control.classList.add('input')
    cell.append(control)
  }
  row.append(info, cell)
  label.replaceWith(row)
  return row
}

function groupBasicControls(host: HTMLElement): void {
  const card = host.querySelector<HTMLElement>('[data-native-card="graphics"]')
  if (!card || card.dataset.nativeMainGrouped) return
  card.dataset.nativeMainGrouped = '1'
  const groups = [
    { title: t('Screen'), section: 'display' as const, ids: ['eh-resolution','eh-native-display'] },
    { title: t('Frame rate'), section: 'display' as const, ids: ['eh-native-fps','eh-native-fps-custom','eh-native-present'] },
    { title: t('Preset'), section: 'graphics' as const, ids: ['eh-native-graphics-preset','eh-native-console-profile'] },
    { title: t('Upscaling'), section: 'graphics' as const, ids: ['eh-upscaler','eh-scale'] },
    { title: t('Frame generation'), section: 'graphics' as const, ids: ['eh-product-candidate'] },
    { title: t('Textures'), section: 'graphics' as const, ids: ['eh-native-texture'] },
  ]
  const anchor = document.createComment('Native group order')
  card.insertBefore(anchor, card.querySelector(':scope > header')?.nextSibling ?? card.firstChild)
  for (const spec of groups) {
    const { group, rows } = makeGroup(spec.title, spec.section)
    // Independent anchor preserves order even after the first row is moved.
    card.insertBefore(group, anchor)
    for (const id of spec.ids) {
      const field = document.getElementById(id)
      if (!field || !card.contains(field)) continue
      const source = field.matches('select,input') ? field.closest('label.native-field') : field
      if (source && source.parentElement === card) rows.append(source)
    }
  }
  anchor.remove()
  // The original mixed display/graphics private preview remains in the card;
  // its capability-controlled parent and child flags are not altered.
  // Compatibility is kept as an actual detailed status, not a fake setting.
}

function flattenCatalogue(host: HTMLElement): void {
  for (const old of host.querySelectorAll<HTMLDetailsElement>('.native-title-catalog details.native-title-group')) {
    const summary = old.querySelector(':scope > summary')
    if (!summary) continue
    const title = directText(summary) || summary.textContent?.trim() || ''
    const { group, rows } = makeGroup(title)
    for (const child of Array.from(old.children)) {
      if (child !== summary) rows.append(child)
    }
    old.replaceWith(group)
  }
}

function setupRows(host: HTMLElement): void {
  groupBasicControls(host)
  flattenCatalogue(host)
  // The bound catalogue can be replaced after a real backend response.
  // Transform only new native labels; moved nodes are never cloned.
  let sequence = 0
  for (const label of host.querySelectorAll<HTMLLabelElement>('[data-native-card] label.native-field')) {
    presentRow(label, ++sequence)
  }
  syncDropdowns(host)
}

function structurallyVisible(row: HTMLElement, host: HTMLElement): boolean {
  // Never override backend hidden/disabled decisions; CSS search only removes
  // additional rows. Menu/candidate parents remain genuinely hidden.
  if (row.closest('[hidden]')) return false
  const card = row.closest<HTMLElement>('[data-native-card]')?.dataset.nativeCard
  const section = host.dataset.nativeSection
  if (section === 'search') return card === 'graphics' || card === 'title-graphics' || card === 'title-advanced'
  if (section === 'display') return card === 'graphics' && !row.closest('[data-native-setting="graphics"]')
  if (section === 'graphics') return (card === 'graphics' || card === 'title-graphics') &&
    !row.closest('[data-native-setting="display"]')
  if (section === 'advanced') return card === 'title-advanced'
  return false
}
function matchesQuery(row: HTMLElement, terms: string[]): boolean {
  const heading = row.closest('.native-main-group')?.querySelector('.adv-section-title')?.textContent ?? ''
  const text = [heading, row.dataset.nativeMainTitle, row.dataset.nativeMainAbout, row.dataset.nativeMainRisk]
    .join(' ').toLocaleLowerCase()
  return terms.every(term => text.includes(term))
}
function findRows(host: HTMLElement): HTMLElement[] {
  return Array.from(host.querySelectorAll<HTMLElement>('[data-native-main-row]'))
    .filter(row => structurallyVisible(row, host) && !row.classList.contains('native-search-miss'))
}
function copyParagraph(parent: ParentNode, text: string, className = ''): void {
  if (text.trim()) parent.append(node('p', className, text))
}
function chosenRow(rows: HTMLElement[]): HTMLElement | undefined {
  return rows.find(row => row.dataset.nativeMainKey === selected) ?? rows[0]
}
function populateInspector(host: HTMLElement, inspector: HTMLElement, rows: HTMLElement[]): void {
  const detail = inspector.querySelector<HTMLElement>('#native-row-info')
  const hardware = inspector.querySelector<HTMLElement>('#native-hardware-info')
  if (!detail || !hardware) return
  const row = chosenRow(rows)
  for (const item of host.querySelectorAll<HTMLElement>('[data-native-main-row]')) {
    item.classList.toggle('focused', item === row)
  }
  const contents = document.createDocumentFragment()
  if (row) {
    selected = row.dataset.nativeMainKey ?? ''
    const control = row.querySelector<HTMLSelectElement | HTMLInputElement>('select,input')
    const title = row.dataset.nativeMainTitle ?? ''
    contents.append(node('h2', 'native-details-title', title))
    copyParagraph(contents, row.dataset.nativeMainAbout ?? '')
    if (control) {
      const value = control instanceof HTMLSelectElement ? control.selectedOptions[0]?.textContent ?? '' : control.value
      if (value.trim()) {
        const dl = node('dl', 'native-details-value')
        dl.append(node('dt','',t('Selected value')),node('dd','',value))
        contents.append(dl)
      }
      const risks = row.dataset.nativeMainRisk?.split('\n').filter(Boolean) ?? []
      for (const risk of risks) copyParagraph(contents, risk, 'native-details-risk')
      const reason = control.title.trim()
      if (control.disabled && reason && reason !== row.dataset.nativeMainAbout && !risks.includes(reason))
        copyParagraph(contents, reason, 'native-details-risk')
      if (!control.disabled) copyParagraph(contents, t('Changes apply on the next game launch.'), 'native-details-timing')
      if (['eh-upscaler','eh-scale','eh-candidate-framegen'].includes(control.id)) {
        const provider = host.querySelector<HTMLElement>('#eh-candidate-provider-note')
        if (provider && !provider.closest('[hidden]')) copyParagraph(contents, provider.textContent ?? '', 'native-details-timing')
        const extended = host.querySelector<HTMLElement>('#eh-candidate-extended-note')
        if (control.id === 'eh-scale' && extended && !extended.closest('[hidden]'))
          copyParagraph(contents, extended.textContent ?? '', 'native-details-risk')
      }
    }
  } else {
    contents.append(node('h2', 'native-details-title', t('Native configuration')))
    copyParagraph(contents, t('Changes apply on the next game launch.'))
  }
  // Don't rebuild a stable inspector on every observer notification.
  const signature = Array.from(contents.childNodes).map(child => (child as HTMLElement).outerHTML ?? child.textContent).join('')
  if (detail.dataset.nativeSignature !== signature) {
    detail.dataset.nativeSignature = signature
    detail.replaceChildren(contents)
  }
  const stats = host.querySelector('#eh-readiness dl')
  const saved = host.querySelector('#eh-saved-settings')?.textContent?.trim() ?? ''
  const compatibility = host.querySelector('#eh-capabilities')
  const warnings = Array.from(host.querySelectorAll('#eh-readiness .native-blockers, #eh-readiness .native-warnings'))
  const infoSignature = (stats?.innerHTML ?? '') + '\n' + saved + '\n' +
    warnings.map(list => list.innerHTML).join('\n') + '\n' + (compatibility?.innerHTML ?? '')
  if (hardware.dataset.nativeSignature !== infoSignature) {
    hardware.dataset.nativeSignature = infoSignature
    const elements = document.createDocumentFragment()
    elements.append(node('h3','',t('Hardware & performance info')))
    const specs = node('section','frost native-hardware-card')
    specs.append(node('h3','',t('System specs')))
    if (stats) {
      const dl = stats.cloneNode(true) as HTMLElement
      dl.className = 'native-hardware-values'
      specs.append(dl)
    } else specs.append(node('p','native-details-timing',t('Unavailable')))
    for (const list of warnings) specs.append(list.cloneNode(true))
    elements.append(specs)
    // Actual readback, not Classic's VRAM allocation/impact estimate.
    if (saved) {
      const current = node('section','frost native-hardware-card')
      const prefix = t('Saved Native settings') + ': '
      const observed = saved.startsWith(prefix)
      current.append(node('h3','',t(observed?'Saved Native settings':'Current settings')),
        node('p','',observed?saved.slice(prefix.length):saved))
      elements.append(current)
    }
    if (compatibility?.childElementCount) {
      const details = node('details','frost native-hardware-card')
      details.open = hardware.querySelector('details')?.open ?? false
      details.append(node('summary','',t('Native feature compatibility')))
      for (const child of Array.from(compatibility.children)) details.append(child.cloneNode(true))
      elements.append(details)
    }
    hardware.replaceChildren(elements)
  }
}

export function mountNativePresentation(host: HTMLElement, category: Category): void {
  unmountNativePresentation()
  const page = host.closest<HTMLElement>('.native-main-settings')
  if (!page) return
  const inspector = page.querySelector<HTMLElement>('#native-settings-inspector')!
  const tools = page.querySelector<HTMLElement>('#native-settings-tools')!
  const warning = page.querySelector<HTMLElement>('#native-settings-warning')!
  const layout = page.querySelector<HTMLElement>('.settings-layout')!
  const active = category === 'display' || category === 'graphics' || category === 'advanced'
  inspector.hidden = !active
  tools.hidden = !active
  layout.classList.toggle('native-main-split', active)
  warning.hidden = false
  if (!active) return
  const input = page.querySelector<HTMLInputElement>('#native-settings-search')!
  const clear = page.querySelector<HTMLButtonElement>('#native-settings-clear')!
  const jump = page.querySelector<HTMLSelectElement>('#native-settings-jump')!
  const jumpWrap = jump.parentElement!
  const empty = page.querySelector<HTMLElement>('#native-settings-empty')!
  input.value = search
  let headings: HTMLElement[] = []
  let frame = 0
  let disposed = false
  function sync(): void {
    if (disposed || !host.isConnected) return
    setupRows(host)
    const terms = search.trim().toLocaleLowerCase().split(/\s+/).filter(Boolean)
    host.dataset.nativeSection = terms.length ? 'search' : category
    clear.hidden = !search
    for (const row of host.querySelectorAll<HTMLElement>('[data-native-main-row]')) {
      row.classList.toggle('native-search-miss', !!terms.length && !matchesQuery(row, terms))
    }
    const rows = findRows(host)
    for (const group of host.querySelectorAll<HTMLElement>('[data-native-main-group]')) {
      group.classList.toggle('native-group-empty', !rows.some(row => group.contains(row)))
    }
    empty.hidden = !terms.length || !!rows.length
    empty.textContent = empty.hidden ? '' : t('No settings match “{0}”.', search)
    headings = Array.from(host.querySelectorAll<HTMLElement>('[data-native-main-group]:not(.native-group-empty) .adv-section-title'))
    const titles = headings.map(h => h.textContent ?? '')
    const signature = JSON.stringify(titles)
    jumpWrap.hidden = titles.length < 2 || !!terms.length
    if (jump.dataset.nativeSignature !== signature) {
      jump.dataset.nativeSignature = signature
      const defaultOption = node('option','',t('Jump to section'))
      defaultOption.value = ''; defaultOption.hidden = true
      jump.replaceChildren(defaultOption, ...titles.map((title, index) => {
        const option = node('option','',title); option.value = String(index); return option
      }))
      jump.value = ''
      syncDropdowns(jump)
    }
    populateInspector(host, inspector, rows)
  }
  const schedule = () => {
    if (!frame && !disposed) frame = requestAnimationFrame(() => { frame = 0; sync() })
  }
  const onInput = () => { closeDropdown(host); search = input.value; sync() }
  const onClear = () => { input.value = ''; onInput(); input.focus() }
  const onJump = () => {
    if (jump.value === '') return
    closeDropdown(host)
    const heading = headings[Number(jump.value)]
    jump.value = ''; syncDropdowns(jump)
    if (!heading) return
    heading.scrollIntoView({block:'start'})
    const row = heading.parentElement?.querySelector<HTMLElement>('[data-native-main-row]:not(.native-search-miss)')
    row?.querySelector<HTMLElement>('.dropdown-trigger:not(:disabled), input:not(:disabled)')?.focus({preventScroll:true})
  }
  const onRow = (event: Event) => {
    const row = (event.target as Element | null)?.closest<HTMLElement>('[data-native-main-row]')
    if (!row || !host.contains(row) || !structurallyVisible(row, host)) return
    const key = row.dataset.nativeMainKey ?? ''
    if (selected !== key || event.type === 'change') {
      selected = key
      populateInspector(host, inspector, findRows(host))
    }
  }
  input.addEventListener('input', onInput); clear.addEventListener('click', onClear); jump.addEventListener('change', onJump)
  host.addEventListener('focusin', onRow); host.addEventListener('pointerover', onRow); host.addEventListener('change', onRow)
  const observer = new MutationObserver(() => schedule())
  observer.observe(host,{childList:true,subtree:true,characterData:true,attributes:true,attributeFilter:['disabled','hidden','title','selected']})
  // When another pane replaces the Native settings shell, drop references
  // even if there is no later Native Settings mount.
  const removal = new MutationObserver(() => { if (!host.isConnected) unmountNativePresentation() })
  if (page.parentElement) removal.observe(page.parentElement,{childList:true,subtree:true})
  sync()
  dispose = () => {
    disposed = true
    if (frame) cancelAnimationFrame(frame)
    observer.disconnect()
    removal.disconnect()
    closeDropdown(host)
    input.removeEventListener('input', onInput); clear.removeEventListener('click', onClear); jump.removeEventListener('change', onJump)
    host.removeEventListener('focusin', onRow); host.removeEventListener('pointerover', onRow); host.removeEventListener('change', onRow)
  }
}
