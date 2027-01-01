import {readFileSync} from 'node:fs'
import assert from 'node:assert/strict'
import test from 'node:test'
const view=readFileSync(new URL('../src/pages/trophies.ts',import.meta.url),'utf8')
const scope=readFileSync(new URL('../src/pages/trophy-scope.css',import.meta.url),'utf8')
const prism=readFileSync(new URL('../src/reborn-tidal-surfaces.css',import.meta.url),'utf8')
test('trophy sidebar frame owns Tidal rim while original profile, counters and categories scroll inside',()=>{
  assert.match(view,/<aside class="trophy-side"><div class="trophy-side-scroll"><button type="button" class="trophy-profile"/)
  assert.match(view,/<div class="trophy-stats"><\/div><div class="trophy-categories"><\/div><\/div><\/aside>/)
  assert.match(scope,/\.trophy-explorer > \.trophy-side\s*\{[^}]*overflow:hidden;/)
  assert.match(scope,/\.trophy-side > \.trophy-side-scroll\s*\{[^}]*min-height:0;[^}]*overflow-y:auto;/)
  assert.match(prism,/\.trophy-explorer > \.trophy-side/)
  assert.doesNotMatch(prism,/trophy-side-scroll/)
})
test('trophy center frame has rounded clipping and existing independently scrolling list',()=>{
  assert.match(scope,/\.trophy-explorer > \.trophy-center\s*\{[^}]*border-radius:var\(--r, 18px\);[^}]*overflow:hidden;/)
  assert.match(view,/<div class="trophy-center">[\s\S]*?<div class="trophy-list"><\/div>/)
})
