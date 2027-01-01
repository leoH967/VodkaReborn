import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'
import { runInNewContext } from 'node:vm'

const source = readFileSync(new URL('../public/startup.js', import.meta.url), 'utf8')
function open() {
  const nodes = { p: {}, '[data-close]': {}, '[data-retry]': {} }
  const listeners = {}
  const calls = []
  const panel = { hidden: true, querySelector: key => nodes[key], remove() { this.removed = true } }
  runInNewContext(source, {
    window: {
      addEventListener: (name, fn) => { listeners[name] = fn },
      __TAURI_INTERNALS__: { invoke: async cmd => { calls.push(cmd); return false } },
    },
    document: { getElementById: id => id === 'startup-error' && panel },
    location: { reload: () => calls.push('reload') },
    setTimeout: fn => { listeners.timeout = fn },
    clearTimeout() {},
  })
  return { panel, nodes, listeners, calls }
}

test('a failed startup offers a guarded close and a fresh attempt without loading the app', async () => {
  const { panel, nodes, listeners, calls } = open()
  listeners['launcher-failed']({ detail: '<failure>' })
  assert.equal(panel.hidden, false)
  assert.equal(nodes.p.textContent, '<failure>')
  await nodes['[data-close]'].onclick()
  assert.match(nodes.p.textContent, /game or update/)
  nodes['[data-retry]'].onclick()
  assert.deepEqual(calls, ['finish_close', 'reload'])
})

test('a slow launch can finish normally and later errors do not replace the running UI', () => {
  const { panel, nodes, listeners } = open()
  listeners.timeout()
  assert.equal(panel.hidden, false)
  const original = nodes.p.textContent
  listeners['launcher-ready']()
  assert.ok(panel.removed)
  listeners.error({ message: 'later error' })
  assert.equal(nodes.p.textContent, original)
})
