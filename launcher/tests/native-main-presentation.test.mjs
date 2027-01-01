import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'
import vm from 'node:vm'

const raw = readFileSync(new URL('../src/pages/settings/native-main-presentation.ts',import.meta.url),'utf8')
const script=stripTypeScriptTypes(raw,{mode:'strip'}).replace(/^import[^\n]*\n/gm,'').replace(/\bexport\s+/g,'')
class Atom {
  constructor(text=''){this.nodeType=3;this.textContent=text;this.parentNode=null}
  get parentElement(){return this.parentNode instanceof Element?this.parentNode:null}
  remove(){if(this.parentNode){const list=this.parentNode.childNodes;list.splice(list.indexOf(this),1);this.parentNode=null}}
  get nextSibling(){const list=this.parentNode?.childNodes??[];return list[list.indexOf(this)+1]??null}
}
class Element extends Atom {
  constructor(tag,text=''){
    super('');this.nodeType=1;this.tagName=tag.toUpperCase();this.childNodes=[];this.attrs=new Map()
    this.dataset=new Proxy({},{
      get:(_,key)=>this.attrs.get('data-'+String(key).replace(/[A-Z]/g,c=>'-'+c.toLowerCase())),
      set:(_,key,value)=>{this.attrs.set('data-'+String(key).replace(/[A-Z]/g,c=>'-'+c.toLowerCase()),String(value));return true},
    })
    this.classList={
      contains:c=>this.className.split(/\s+/).includes(c),
      add:(...c)=>{this.className=[...new Set([...this.className.split(/\s+/).filter(Boolean),...c])].join(' ')},
      toggle:(c,on)=>{const have=this.classList.contains(c);const use=on??!have;if(use)this.classList.add(c);else this.className=this.className.split(/\s+/).filter(x=>x&&x!==c).join(' ');return use},
    }
    if(text)this.append(new Atom(text))
  }
  get className(){return this.attrs?.get('class')??''}set className(v){this.attrs?.set('class',v)}
  get id(){return this.attrs.get('id')??''}set id(v){this.attrs.set('id',v)}
  get hidden(){return this.attrs.has('hidden')}set hidden(v){if(v)this.attrs.set('hidden','');else this.attrs.delete('hidden')}
  get attributes(){return [...this.attrs].map(([name,value])=>({name,value}))}
  get children(){return this.childNodes.filter(c=>c instanceof Element)}
  get firstChild(){return this.childNodes[0]??null}
  get textContent(){return this.childNodes?.map(c=>c.textContent).join('')??''}
  set textContent(value){if(this.childNodes){this.childNodes=[];if(value)this.append(new Atom(value))}}
  append(...nodes){for(const child of nodes){child.remove();child.parentNode=this;this.childNodes.push(child)}}
  insertBefore(child,before){
    child.remove(); child.parentNode=this
    const n=before?this.childNodes.indexOf(before):-1
    n<0?this.childNodes.push(child):this.childNodes.splice(n,0,child)
  }
  replaceWith(next){const parent=this.parentNode;assert.ok(parent);parent.insertBefore(next,this);this.remove()}
  setAttribute(key,value){this.attrs.set(key,String(value))}
  getAttribute(key){return this.attrs.get(key)??null}
  matches(selector){
    return selector.split(',').some(part=>{
      let s=part.trim()
      const tag=s.match(/^[A-Za-z][\w-]*/)?.[0]
      if(tag&&tag.toUpperCase()!==this.tagName)return false
      for (const m of s.matchAll(/\.([\w-]+)/g)) if(!this.classList.contains(m[1]))return false
      for (const m of s.matchAll(/#([\w-]+)/g)) if(this.id!==m[1])return false
      for (const m of s.matchAll(/\[([\w-]+)(?:="([^"]*)")?\]/g)) {
        if(!this.attrs.has(m[1])||(m[2]!==undefined&&this.attrs.get(m[1])!==m[2]))return false
      }
      return true
    })
  }
  querySelectorAll(selector){
    if(selector.includes(','))return [...new Set(selector.split(',').flatMap(part=>this.querySelectorAll(part.trim())))]
    const direct=selector.startsWith(':scope > ')
    if(direct)return this.children.filter(child=>child.matches(selector.slice(9)))
    const words=selector.trim().split(/\s+/)
    const leaf=words.at(-1)
    const rest=words.slice(0,-1).join(' ')
    const elements=[]
    const visit=container=>{for(const child of container.children){if(child.matches(leaf)&&(!rest||child.parentElement?.closest(rest)))elements.push(child);visit(child)}}
    visit(this)
    return elements
  }
  querySelector(selector){return this.querySelectorAll(selector)[0]??null}
  closest(selector){let at=this;while(at){if(at.matches(selector))return at;at=at.parentElement}return null}
  contains(child){return child===this||this.children.some(c=>c.contains(child))}
}
class Select extends Element { constructor(){super('select');this.disabled=false;this.value='';this.options=[]}}
class Input extends Element { constructor(){super('input');this.disabled=false;this.value=''}}

function fixture(){
  const root=new Element('div');root.id='settings-content';root.dataset.nativeSection='graphics'
  const document={
    createElement:tag=>tag==='select'?new Select():tag==='input'?new Input():new Element(tag),
    createComment:text=>new Atom(text),
    getElementById:id=>root.querySelector('#'+id),
  }
  const make=(tag,cls='',text='')=>{const el=document.createElement(tag);el.className=cls;if(text)el.append(new Atom(text));return el}
  const add=(where,tag,cls='',text='')=>{const el=make(tag,cls,text);where.append(el);return el}
  const section=(type)=>{const card=add(root,'section','native-card');card.dataset.nativeCard=type;add(card,'header','','header');return card}
  const basic=section('graphics')
  function row(container,id,title,section='graphics',hidden=false){
    const label=add(container,'label','native-field',title)
    label.dataset.nativeSetting=section
    label.hidden=hidden
    label.dataset.nativeConfig='test-'+id
    const select=add(label,'select')
    select.id=id;select.value='chosen';select.onchange=()=>id;select.disabled=hidden
    select.options=[{value:'chosen',disabled:false},{value:'unsupported',disabled:true}]
    return {select,label}
  }
  const controls=[
    row(basic,'eh-resolution','Resolution','display'),
    row(basic,'eh-native-display','Display mode','display'),
    row(basic,'eh-native-present','VSync','display'),
    row(basic,'eh-native-fps','FPS cap','display'),
    row(basic,'eh-upscaler','Upscaling'),
    row(basic,'eh-native-console-profile','Console profile'),
    row(basic,'eh-native-graphics-preset','Graphics preset','graphics',true),
    row(basic,'eh-native-texture','Texture detail'),
    row(basic,'eh-scale','Render scale'),
  ]
  const product=add(basic,'div');product.id='eh-product-candidate';product.hidden=true
  controls.push(row(product,'eh-candidate-framegen','Frame generation'))
  function title(type,group,key,caption,about,risk){
    const card=section('title-'+type);card.classList.add('native-title-catalog')
    const details=add(card,'details','native-title-group')
    const summary=add(details,'summary','',group+' ')
    add(summary,'span','native-title-count','1')
    const label=add(details,'label','native-field native-title-row')
    const span=add(label,'span','',caption)
    add(span,'small','native-title-about',about)
    if(risk)add(span,'small','native-title-risk',risk)
    const select=add(label,'select');select.dataset.nativeTitleKey=key
    select.value='medium';select.onchange=()=>key
    select.options=[{value:'medium',disabled:false},{value:'unsafe',disabled:true}]
    return {card,details,select,label}
  }
  const lighting=title('graphics','Light','ambient_lighting','Ambient lighting','Actual ambient quality','')
  const advanced=title('advanced','GPU','variable_rate_shading','Variable rate shading','Actual VRS help','Positive hardware-dependent values require verification.')
  controls.push(lighting,advanced)
  let synced=0
  const context=vm.createContext({
    document,Node:{TEXT_NODE:3},HTMLElement:Element,HTMLSelectElement:Select,HTMLInputElement:Input,
    icons:{chevron:'<svg></svg>'},t:s=>s,syncDropdowns:()=>{synced++},
  })
  vm.runInContext(script+'\nglobalThis.api={setupRows,structurallyVisible,matchesQuery,findRows,chosenRow}',context)
  return {root,basic,product,controls,lighting,advanced,api:context.api,synced:()=>synced}
}

test('Main presentation uses actual select nodes once and preserves their handlers, attributes, values and disabled choices',()=>{
  const f=fixture()
  const old=f.controls.map(c=>({control:c.select,handler:c.select.onchange,value:c.select.value}))
  f.api.setupRows(f.root)
  const found=f.root.querySelectorAll('select')
  assert.equal(found.length,old.length)
  for(const before of old){
    assert.ok(found.includes(before.control))
    assert.equal(before.control.onchange,before.handler)
    assert.equal(before.control.value,before.value)
    assert.equal(before.control.options.at(-1).disabled,true)
    assert.ok(before.control.parentElement.classList.contains('select-wrap'))
  }
  const profile=f.root.querySelector('#eh-native-graphics-preset').closest('[data-native-main-row]')
  assert.equal(profile.hidden,true)
  assert.equal(profile.dataset.nativeConfig,'test-eh-native-graphics-preset')
  assert.equal(f.root.querySelectorAll('details.native-title-group').length,0)
  const groups=f.basic.querySelectorAll('.adv-section-title').map(h=>h.textContent)
  assert.deepEqual(groups,['Screen','Frame rate','Preset','Upscaling','Frame generation','Textures'])
  assert.equal(f.lighting.select.id,'eh-title-option-ambient_lighting')
  assert.equal(f.advanced.select.id,'eh-title-option-variable_rate_shading')
  assert.equal(f.lighting.select.closest('[data-native-main-row]').dataset.nativeMainAbout,'Actual ambient quality')
  assert.match(f.advanced.select.closest('[data-native-main-row]').dataset.nativeMainRisk,/hardware-dependent/)
  f.api.setupRows(f.root)
  assert.equal(f.root.querySelectorAll('select').length,old.length)
  assert.deepEqual(f.basic.querySelectorAll('.adv-section-title').map(h=>h.textContent),groups)
  assert.equal(f.synced(),2)
})

test('Renderer-scoped visible rows and search never expose hidden candidate controls or unsupported choice values',()=>{
  const f=fixture();f.api.setupRows(f.root)
  const ids=()=>Array.from(f.api.findRows(f.root),row=>row.dataset.nativeMainKey)
  assert.ok(ids().includes('eh-upscaler'))
  assert.ok(ids().includes('eh-title-option-ambient_lighting'))
  assert.ok(!ids().includes('eh-native-display'))
  assert.ok(!ids().includes('eh-title-option-variable_rate_shading'))
  assert.ok(!ids().includes('eh-candidate-framegen'))
  f.root.dataset.nativeSection='display'
  assert.deepEqual(ids(),['eh-resolution','eh-native-display','eh-native-fps','eh-native-present'])
  f.root.dataset.nativeSection='advanced'
  assert.deepEqual(ids(),['eh-title-option-variable_rate_shading'])
  f.root.dataset.nativeSection='search'
  assert.ok(ids().includes('eh-native-display')&&ids().includes('eh-title-option-variable_rate_shading'))
  assert.ok(!ids().includes('eh-candidate-framegen'))
  const row=f.lighting.select.closest('[data-native-main-row]')
  assert.equal(f.api.matchesQuery(row,['ambient','quality']),true)
  assert.equal(f.api.matchesQuery(row,['light']),true)
  assert.equal(f.api.matchesQuery(row,['unsafe']),false)
  assert.equal(f.api.matchesQuery(row,['reflections']),false)
  row.classList.add('native-search-miss')
  assert.ok(!ids().includes('eh-title-option-ambient_lighting'))
})
