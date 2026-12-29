import assert from 'node:assert/strict'
import test from 'node:test'
import { installNavigation } from '../src/navigation-glass.ts'

function fixture() {
  const tabs = [0, 100, 225, 340, 460].map((x, i) => ({
    offsetLeft: x, offsetWidth: i === 1 ? 125 : 100, querySelector: () => null,
  }))
  const reduced = { matches: false, addEventListener() {} }
  globalThis.window = { matchMedia: () => reduced }
  globalThis.ResizeObserver = class { observe() {} disconnect() {} }
  globalThis.getComputedStyle = () => ({ transform: 'none' })
  const flights = []
  let selected = tabs[0]
  const pill = {
    offsetLeft: 0, offsetWidth: 100, style: {},
    animate(frames, options) {
      const flight = { frames, ...options, cancel() { this.cancelled = true } }
      flights.push(flight)
      return flight
    },
  }
  const sync = installNavigation({
    querySelector: selector => selector === '.nav-pill' ? pill : selected,
    querySelectorAll: () => tabs, addEventListener() {},
    animate: () => ({ playState: 'running', cancel() {} }),
  }, new AbortController().signal)
  return { reduced, pill, flights, tabs, select(i) { selected = tabs[i]; sync() } }
}

test('one lens stretches to the destination and retargets from the current frame', () => {
  const { flights, pill, select } = fixture()
  assert.equal(flights.length, 0)
  select(1)
  const first = flights[0]
  assert.ok(first.duration >= 250 && first.duration <= 350)
  assert.ok(first.frames.some(frame => parseFloat(frame.width) > 125))
  assert.equal(first.frames.at(-1).left, '100px')
  select(1)
  assert.equal(flights.length, 1)
  pill.offsetLeft = 68
  pill.offsetWidth = 149
  select(4)
  assert.ok(first.cancelled)
  assert.equal(flights.length, 2)
  assert.deepEqual(flights[1].frames[0], { offset:0, left:'68px', width:'149px' })
  assert.equal(flights[1].frames.at(-1).left, '460px')
})

test('reduced motion and resizing use the measured tab bounds without a flight', () => {
  const { flights, pill, tabs, reduced, select } = fixture()
  reduced.matches = true
  select(2)
  assert.equal(pill.style.left, '225px')
  reduced.matches = false
  tabs[2].offsetLeft = 205
  tabs[2].offsetWidth = 92
  select(2)
  assert.equal(pill.style.left, '205px')
  assert.equal(pill.style.width, '92px')
  assert.equal(flights.length, 0)
})
