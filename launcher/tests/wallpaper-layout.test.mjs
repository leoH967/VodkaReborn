import { test } from 'node:test'
import assert from 'node:assert/strict'
import { wallpaperFrame, wallpaperShade, luminance, validWallpaperSelection, WALLPAPER_MAX_WIDTH, WALLPAPER_MAX_HEIGHT } from '../src/wallpaper-layout.ts'
test('cover crops without stretch and supports setting the focal point', () => {
  const a = wallpaperFrame(4000, 2000, 1920, 1080, 'cover', 0)
  const b = wallpaperFrame(4000, 2000, 1920, 1080, 'cover', 1)
  assert.equal(a.sx, 0)
  assert.ok(b.sx > 0)
  assert.ok(Math.abs(a.sw/a.sh - 1920/1080)<1e-9)
  assert.equal(a.dw,1920); assert.equal(a.dh,1080)
  assert.ok(b.sx+b.sw <= 4000.000001)
})
test('contain preserves the entire portrait, using symmetric black padding', () => {
  const a = wallpaperFrame(1000, 2000, 1920,1080,'contain')
  assert.equal(a.sx,0); assert.equal(a.sy,0)
  assert.equal(a.sw,1000); assert.equal(a.sh,2000)
  assert.equal(a.dw,540); assert.equal(a.dh,1080); assert.equal(a.dx,690)
})
test('invalid geometry and unexpected selection recover safely', () => {
  assert.throws(()=>wallpaperFrame(0,100,100,100,'cover'),RangeError)
  assert.equal(validWallpaperSelection('custom'),'custom')
  assert.equal(validWallpaperSelection('alternate'),'alternate')
  assert.equal(validWallpaperSelection('https://example.com'),'v')
  assert.equal(WALLPAPER_MAX_WIDTH,3840);assert.equal(WALLPAPER_MAX_HEIGHT,2160)
  assert.deepEqual(wallpaperFrame(4000,2000,1920,1080,'cover',Infinity),wallpaperFrame(4000,2000,1920,1080,'cover',.5))
})
test('contrast leaves dark scenes untouched and gently darkens light ones', () => {
  assert.equal(wallpaperShade([0,0,0,255]),0)
  assert.equal(wallpaperShade([50,50,50,255]),0)
  const mid=wallpaperShade([127,127,127,255])
  const light=wallpaperShade([255,255,255,255])
  assert.ok(mid>0 && mid<light && light<.9)
  assert.ok(luminance(1-light,1-light,1-light)<=.085)
  assert.equal(wallpaperShade([255,255,255,0]),0)
})