import { t } from './i18n'
import { editWallpaper, exportWallpaper, type Composition } from './wallpaper-editor'
import { type WallpaperFit } from './wallpaper-layout'

export type WallpaperMaterial='tidal'|'obsidian'|'void'
type StoredWallpaper={blob:Blob;fit:WallpaperFit;created:number; source?:File; composition?:Composition}
const DB='reborn-local-wallpapers', STORE='images', MAX_SOURCE_BYTES=32*1024*1024, MAX_OUTPUT_BYTES=16*1024*1024, MAX_PIXELS=64*1024*1024
let active: {material:WallpaperMaterial; url:string|null; position?:string; loading:boolean; request:number}|null=null
let request=0
let dialogOpen=false

function materialOf():WallpaperMaterial {
  const m=document.documentElement.dataset.material
  return m==='tidal'||m==='void'?m:'obsidian'
}
function db():Promise<IDBDatabase>{
  return new Promise((resolve,reject)=>{
    const open=indexedDB.open(DB,1)
    open.onupgradeneeded=()=>{if(!open.result.objectStoreNames.contains(STORE))open.result.createObjectStore(STORE)}
    open.onsuccess=()=>resolve(open.result);open.onerror=()=>reject(open.error)
    open.onblocked=()=>reject(new Error('Wallpaper storage is blocked'))
  })
}
async function read(material:WallpaperMaterial):Promise<StoredWallpaper|null>{
  const database=await db()
  try{
    return await new Promise((resolve,reject)=>{
      const r=database.transaction(STORE,'readonly').objectStore(STORE).get(material)
      r.onsuccess=()=>{
        const entry=r.result as StoredWallpaper|undefined
        resolve(entry?.blob instanceof Blob && entry.blob.type==='image/jpeg' && entry.blob.size>0 && entry.blob.size<=MAX_OUTPUT_BYTES?entry:null)
      }
      r.onerror=()=>reject(r.error)
    })
  } finally{database.close()}
}
async function write(material:WallpaperMaterial, entry:StoredWallpaper):Promise<void>{
  const database=await db()
  try{
    await new Promise<void>((resolve,reject)=>{
      const tx=database.transaction(STORE,'readwrite')
      tx.oncomplete=()=>resolve();tx.onerror=()=>reject(tx.error);tx.onabort=()=>reject(tx.error)
      tx.objectStore(STORE).put(entry,material)
    })
  }finally{database.close()}
}
function remember(selection:'v'|'alternate'|'custom',material:WallpaperMaterial):void{
  try{localStorage.setItem('reborn-wall-'+material,selection)}catch{/* session only */}
}
function notify():void{window.dispatchEvent(new Event('reborn-wallpaper-updated'))}
function apply():void{
  const root=document.documentElement
  if(root.dataset.wall==='custom'&&active?.material===materialOf()&&active.url){
    // Local, browser-created object URL; never interpolate a path or remote URL.
    root.style.setProperty('--wallpaper', 'url("'+active.url+'")')
    root.style.setProperty('--wallpaper-position',active.position ?? 'center')
  }else {root.style.removeProperty('--wallpaper'); root.style.removeProperty('--wallpaper-position')}
}
export function customWallpaperUrl():string|null {
  return active?.material===materialOf()?active.url:null
}
/** Keep only one material's object URL live. Stale reads cannot overwrite a
 * later theme selection or an immediately imported image. */
export function syncCustomWallpaper():void{
  const material=materialOf(),root=document.documentElement
  if(active?.material===material){apply();return}
  if(active?.url) URL.revokeObjectURL(active.url)
  root.style.removeProperty('--wallpaper'); root.style.removeProperty('--wallpaper-position')
  const id=++request
  active={material,url:null,loading:true,request:id}
  void read(material).catch(()=>null).then(entry=>{
    if(active?.request!==id||materialOf()!==material)return
    active.loading=false
    if(entry){active.url=URL.createObjectURL(entry.blob);active.position=position(entry.composition)}
    else if(root.dataset.wall==='custom'){root.dataset.wall='v';remember('v',material)}
    apply();notify()
  })
}
export function chooseWallpaper(selection:'v'|'alternate'|'custom'):void{
  const material=materialOf(),root=document.documentElement
  if(selection==='custom'&&!customWallpaperUrl())return
  root.dataset.wall=selection;remember(selection,material);syncCustomWallpaper();notify()
}
export async function decoded(file:File):Promise<ImageBitmap>{
  if(!file||file.size<=0||file.size>MAX_SOURCE_BYTES)throw new Error(t('Choose a JPEG, PNG or WebP image smaller than 32 MB.'))
  const mime=file.type.toLowerCase()
  if(!(mime?['image/jpeg','image/png','image/webp'].includes(mime):/\.(jpe?g|png|webp)$/i.test(file.name)))throw new Error(t('Choose a JPEG, PNG or WebP image.'))
  const bitmap=await createImageBitmap(file)
  if(!bitmap.width||!bitmap.height||bitmap.width*bitmap.height>MAX_PIXELS){bitmap.close();throw new Error(t('This image is too large. Choose an image below 64 megapixels.'))}
  return bitmap
}

function position(c?:Composition):string {
  return c?.fit==='cover' ? (c.x*100)+'% '+(c.y*100)+'%' : 'center'
}
function encode(canvas:HTMLCanvasElement,quality:number):Promise<Blob>{
  return new Promise((resolve,reject)=>canvas.toBlob(b=>b?resolve(b):reject(new Error(t('Unable to save wallpaper.'))),'image/jpeg',quality))
}

async function save(material:WallpaperMaterial,source:File,bitmap:ImageBitmap,composition:Composition):Promise<void>{
  const canvas=exportWallpaper(bitmap,composition)
  let blob=await encode(canvas,.94)
  if(blob.size>MAX_OUTPUT_BYTES)blob=await encode(canvas,.88)
  if(blob.size>MAX_OUTPUT_BYTES)throw new Error(t('Unable to save wallpaper.'))
  // Retain just one original per theme locally. Reopening an edit must not
  // repeatedly recompress a JPEG or bake the previous dimming into a new crop.
  await write(material,{blob,fit:composition.fit,created:Date.now(),source,composition})
  remember('custom',material)
  if(materialOf()===material){
    if(active?.url)URL.revokeObjectURL(active.url)
    active={material,url:URL.createObjectURL(blob),position:position(composition),loading:false,request:++request}
    document.documentElement.dataset.wall='custom';apply();notify()
  }
}

/** Open in the existing Settings lens. The editor owns the bitmap after decode. */
export async function importWallpaper(file?:File):Promise<void>{
  const workspace=document.querySelector<HTMLElement>('.settings-workspace')
  if(dialogOpen||!workspace)return
  dialogOpen=true
  const material=materialOf()
  try {
    let composition:Composition|undefined
    if(!file&&document.documentElement.dataset.wall==='custom'){
      const entry=await read(material)
      if(entry){
        file=entry.source??new File([entry.blob],'Wallpaper.jpg',{type:'image/jpeg'})
        composition=entry.composition
      }
    }
    if(!file){
      const alternate=document.documentElement.dataset.wall==='alternate'
      const name=alternate?({obsidian:'curve',tidal:'tsunami',void:'event-horizon'}[material]):material
      const filename=name+(material==='void'?'.png':'.jpg')
      const response=await fetch('/brand/'+filename)
      if(!response.ok)throw new Error(t('Unable to preview image.'))
      const blob=await response.blob()
      file=new File([blob],filename,{type:blob.type})
    }
    if(!workspace.isConnected||materialOf()!==material)return
    await editWallpaper(workspace,file,composition,decoded,
      (source,image,c)=>save(material,source,image,c),()=>chooseWallpaper('v'))
  } finally {dialogOpen=false}
}
