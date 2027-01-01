/** Safe 16:9 export geometry used by both preview and final wallpaper. */
export type WallpaperFit = 'cover' | 'contain'
export interface WallpaperFrame { sx: number; sy: number; sw: number; sh: number; dx: number; dy: number; dw: number; dh: number }
const fraction = (value: number) => Number.isFinite(value) ? Math.min(1, Math.max(0, value)) : .5

export function wallpaperFrame(sw: number, sh: number, width: number, height: number, fit: WallpaperFit, x=.5, y=.5, zoom=1): WallpaperFrame {
  if (![sw,sh,width,height].every(v => Number.isFinite(v) && v > 0)) throw new RangeError('Invalid image size')
  if (fit === 'contain') {
    const k = Math.min(width/sw,height/sh), dw=sw*k, dh=sh*k
    return {sx:0,sy:0,sw,sh,dx:(width-dw)/2,dy:(height-dh)/2,dw,dh}
  }
  const k=Math.max(width/sw,height/sh)*(Number.isFinite(zoom)?Math.min(3,Math.max(1,zoom)):1), cw=width/k, ch=height/k
  return {sx: Math.max(0,sw-cw)*fraction(x), sy:Math.max(0,sh-ch)*fraction(y),
    sw:Math.min(sw,cw), sh:Math.min(sh,ch),dx:0,dy:0,dw:width,dh:height}
}
/** An image drag is a change in *crop origin*, unlike moving the focal marker.
 * Map pointer distances to the available source pixels, independently per axis.
 * Retain the alignment on uncropped axes for responsive cover positioning. */
export function panWallpaper(sw:number, sh:number, start:WallpaperFrame, x:number, y:number, dx:number, dy:number) {
  const move=(full:number,crop:number,pos:number,delta:number) =>
    full-crop > 1e-6 ? fraction(pos-delta*crop/(full-crop)) : fraction(pos)
  return {x:move(sw,start.sw,x,dx),y:move(sh,start.sh,y,dy)}
}
function linear(v: number): number {return v <= .04045 ? v/12.92 : ((v+.055)/1.055)**2.4}
export function luminance(r:number,g:number,b:number):number{return .2126*linear(r)+.7152*linear(g)+.0722*linear(b)}
/** Choose a subtle black veil only when the sampled photograph is bright.
 * Target .085 relative luminance, leaving ample contrast for muted light
 * text even before the existing dark translucent glass surfaces.
 */
export function wallpaperShade(rgba:ArrayLike<number>):number {
  const brightest=(alpha:number)=>{
    let l=0
    for(let i=0;i+3<rgba.length;i+=4){
      const a=(1-alpha)*(rgba[i+3]/255)
      l=Math.max(l,luminance((rgba[i]/255)*a,(rgba[i+1]/255)*a,(rgba[i+2]/255)*a))
    }
    return l
  }
  if(brightest(0)<=.085) return 0
  let low=0,high=1
  for(let i=0;i<12;i++){
    const mid=(low+high)/2
    if(brightest(mid)>.085) low=mid
    else high=mid
  }
  return Math.min(1,Math.ceil(high*100)/100)
}
export const WALLPAPER_MAX_WIDTH=3840
export const WALLPAPER_MAX_HEIGHT=2160
export function validWallpaperSelection(value:unknown): 'v'|'alternate'|'custom'{
  return value==='alternate'||value==='custom'?value:'v'
}
