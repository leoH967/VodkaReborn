import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'
import vm from 'node:vm'
const strip = path => stripTypeScriptTypes(readFileSync(new URL(path,import.meta.url),'utf8'),{mode:'strip'})
  .replace(/^import[^\n]*\n/gm,'').replace(/\bexport\s+/g,'')
const source=strip('../src/navigation-glass.ts')
function fixture(reduced=false){
  const flights=[], pulses=[], observed=[], listeners=[]
  const style={left:'0px',width:'0px'}
  const cancel=()=>({playState:'finished',cancel(){}})
  const pill={style,get offsetWidth(){return Number.parseFloat(style.width)},get offsetLeft(){return Number.parseFloat(style.left)},
    animate(frames,opts){flights.push({frames,opts});return cancel()}}
  const classic={offsetLeft:4,offsetWidth:100,querySelector:()=>null}
  const native={offsetLeft:104,offsetWidth:100,querySelector:()=>null}
  let chosen=native
  const nav={
    contains:el=>[classic,native].includes(el),
    querySelector(q){if(q==='.nav-pill')return pill;if(q==='[aria-pressed=true]'||q==='[aria-selected=true]')return chosen;return null},
    querySelectorAll:q=>{assert.ok(q==='[role=tab]'||q==='[data-renderer]');return [classic,native]},
    addEventListener:(name,callback)=>listeners.push({name,callback}),
    animate(frames,opts){pulses.push({frames,opts});return cancel()},
  }
  const reducedMotion={matches:reduced,addEventListener(){}}
  const context=vm.createContext({
    window:{matchMedia:()=>reducedMotion},getComputedStyle:()=>({transform:'none'}),
    ResizeObserver:class{constructor(fn){this.fn=fn}observe(el){observed.push(el)}disconnect(){}},
  })
  vm.runInContext(source+'\nglobalThis.api={installNavigation}',context)
  return {nav,pill,classic,native,flights,pulses,observed,listeners,choose:el=>chosen=el,api:context.api}
}
test('renderer switch remount uses the same real primary nav trajectory and prior measured button position',()=>{
  const f=fixture()
  f.api.installNavigation(f.nav,new AbortController().signal,{selectedSelector:'[aria-pressed=true]',itemSelector:'[data-renderer]',from:f.classic})
  assert.equal(f.flights.length,1)
  const actual=f.flights[0]
  assert.equal(actual.frames.length,41)
  assert.equal(actual.frames[0].left,'4px')
  assert.equal(actual.frames[0].width,'100px')
  assert.equal(actual.frames.at(-1).left,'104px')
  assert.equal(actual.frames.at(-1).width,'100px')
  assert.ok(actual.frames.some(frame=>Number.parseFloat(frame.width)>100))
  assert.equal(f.pill.style.left,'104px')
  // Existing primary navigation defaults follow the identical path.
  const primary=fixture()
  primary.choose(primary.classic)
  const sync=primary.api.installNavigation(primary.nav,new AbortController().signal)
  assert.equal(primary.flights.length,0)
  primary.choose(primary.native);sync()
  assert.deepEqual(JSON.parse(JSON.stringify(primary.flights[0])),JSON.parse(JSON.stringify(actual)))
})
test('reduced motion directly updates the actual selected pill and never animates',()=>{
  const f=fixture(true)
  f.api.installNavigation(f.nav,new AbortController().signal,{selectedSelector:'[aria-pressed=true]',itemSelector:'[data-renderer]',from:f.classic})
  assert.equal(f.flights.length,0);assert.equal(f.pulses.length,0)
  assert.equal(f.pill.style.left,'104px');assert.equal(f.pill.style.width,'100px')
})
test('renderer choice and Tidal surfaces are scoped; Browse Mods/System and progress logic remain untouched',()=>{
  const motion=readFileSync(new URL('../src/renderer-choice-motion.ts',import.meta.url),'utf8')
  const css=readFileSync(new URL('../src/reborn-tidal-surfaces.css',import.meta.url),'utf8')
  assert.match(motion,/installNavigation\(nav, controller\.signal/)
  assert.match(motion,/selectedSelector: '\[aria-pressed=true\]'/)
  assert.match(css,/\[data-material=tidal\]/)
  assert.match(css,/\.trophy-explorer > \.trophy-detail/)
  assert.match(css,/\.mods-page \.mod-native/)
  assert.match(css,/pointer-events:none/)
  assert.doesNotMatch(css,/\.rb-browser|\.rb-item|system-page|\.system/)
})

function remountFixture(reduced=false){
  const calls=[], callbacks=new Map();let counter=0, syncs=0
  const context=vm.createContext({AbortController,
    window:{matchMedia:()=>({matches:reduced})},
    requestAnimationFrame:callback=>{callbacks.set(++counter,callback);return counter},
    cancelAnimationFrame:id=>callbacks.delete(id),
    MutationObserver:class{observe(){}disconnect(){}},
    installNavigation(nav,signal,config){calls.push({nav,signal,config});return ()=>{syncs++}},
  })
  vm.runInContext(strip('../src/renderer-choice-motion.ts')+'\nglobalThis.api={rememberRendererSwitch,mountRendererNavigation}',context)
  function navFor(selected){
    const classic={offsetLeft:4,offsetWidth:100},native={offsetLeft:104,offsetWidth:100},pill={style:{}}
    return {classic,native,pill,isConnected:true,dataset:{},parentElement:{},closest:()=>null,
      querySelector(q){return q==='.nav-pill'?pill:q==='[aria-pressed=true]'?(selected==='classic'?classic:native):q==='[data-renderer="classic"]'?classic:q==='[data-renderer="native"]'?native:null}}
  }
  function frame(){const queued=[...callbacks];callbacks.clear();for(const [,callback] of queued)callback()}
  return {api:context.api,calls,navFor,frame,syncs:()=>syncs,pending:()=>callbacks.size}
}
test('both real renderer remount directions hold prior geometry through a paint and start the same flight afterwards',()=>{
  for(const [former,next,initial,after] of [['native','classic',104,110],['classic','native',4,6]]){
    const m=remountFixture(),nav=m.navFor(next)
    m.api.rememberRendererSwitch(former);m.api.mountRendererNavigation(nav)
    assert.equal(m.calls.length,0);assert.equal(nav.pill.style.left,initial+'px')
    nav[former].offsetLeft=after;nav[former].offsetWidth=111
    // A same-pane synchronous mount or Classic layout work cannot use up flight time.
    m.api.mountRendererNavigation(nav);assert.equal(m.calls.length,0)
    m.frame();assert.equal(m.calls.length,0);assert.equal(nav.pill.style.left,after+'px');assert.equal(nav.pill.style.width,'111px')
    m.frame();assert.equal(m.calls.length,1);assert.equal(m.calls[0].config.from,nav[former])
    m.api.mountRendererNavigation(nav);assert.equal(m.syncs(),1)
  }
})
test('aborted remount cancels queued renderer flights and reduced motion installs directly',()=>{
  const m=remountFixture(),old=m.navFor('classic'),next=m.navFor('native')
  m.api.rememberRendererSwitch('native');m.api.mountRendererNavigation(old);m.frame()
  old.isConnected=false;m.api.rememberRendererSwitch('classic');m.api.mountRendererNavigation(next)
  m.frame();m.frame();assert.equal(m.calls.length,1);assert.equal(m.calls[0].nav,next);assert.equal(m.pending(),0)
  const reduced=remountFixture(true),nav=reduced.navFor('classic')
  reduced.api.rememberRendererSwitch('native');reduced.api.mountRendererNavigation(nav)
  assert.equal(reduced.calls.length,1);assert.equal(reduced.pending(),0)
})
test('the real shared lens animation also traverses right-to-left with the same mirrored trajectory',()=>{
  const f=fixture();f.choose(f.classic)
  f.api.installNavigation(f.nav,new AbortController().signal,{selectedSelector:'[aria-pressed=true]',itemSelector:'[data-renderer]',from:f.native})
  const reverse=f.flights[0]
  assert.equal(reverse.frames[0].left,'104px');assert.equal(reverse.frames.at(-1).left,'4px');assert.equal(reverse.frames.length,41)
  assert.ok(reverse.frames.some(frame=>{const x=parseFloat(frame.left);return x>4&&x<104}))
})
