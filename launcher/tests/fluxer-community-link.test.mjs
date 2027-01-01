import {readFileSync} from 'node:fs'
import assert from 'node:assert/strict'
import test from 'node:test'
const shell=readFileSync(new URL('../src/shell.ts',import.meta.url),'utf8')
const backend=readFileSync(new URL('../src-tauri/src/main.rs',import.meta.url),'utf8')
test('top Fluxer uses existing named browser opener and exact approved official permanent invite',()=>{
  assert.match(shell,/<div class="titlebar" data-tauri-drag-region>[\s\S]*?<button type="button" class="btn sm ghost" data-action="open-link" data-link="fluxer" title="Fluxer" aria-label="Fluxer">\$\{icons\.fluxer\}<span>Fluxer<\/span><\/button>[\s\S]*?<div class="win-controls"/)
  assert.match(shell,/case 'open-link':[\s\S]*?invoke<void>\('open_link', \{ name: triggerBtn\?\.dataset\.link \?\? '' \}\)/)
  assert.equal((backend.match(/\("fluxer", "https:\/\/fluxer\.gg\/u5D0SriY"\)/g)||[]).length,1)
  assert.doesNotMatch(backend,/fluxer\.gg\/KWtkSeP9/)
  assert.match(backend,/fn open_link\(name: String\)[\s\S]*?COMMUNITY_LINKS[\s\S]*?platform::open\(url\.as_ref\(\)\)/)
})
