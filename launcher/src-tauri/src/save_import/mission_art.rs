//! Save preview art read on demand from the user's own game installation.
//! Only numerical mission indices and texture hashes are shipped, never images.
//! The map was verified against common.rpf/data/missions.meta of Xbox build
//! 1.0.2.1; an unknown common archive is deliberately left without a preview.
use anyhow::{Context, Result, ensure};
use base64::Engine;
use larp_formats::bcpack;
use sha2::{Digest, Sha256};
use std::{fs, io::{Read, Seek, SeekFrom}, path::Path};

const COMMON_SHA256: &str = "31dc6aa5394dd8cd3c83b90c9661f37325f22851cc6d5d7150e11041c7618ced";
const STORE: &str = "data/ttdb/ui/ttdb_ui.ttpf";
const HEADER_SIZE: usize = 0x170;
const WIDTH: usize = 1024;
const HEIGHT: usize = 512;

mod mapping {
    include!("mission_art_hashes.rs");
}

fn mission_index(header: &[u8]) -> Option<u16> {
    if header.len() < HEADER_SIZE || &header[..4] != b"ASAV"
        || u32_at(header, 4)? != 2 || u32_at(header, 8)? != 1
        || u32_at(header, 0x14)? != HEADER_SIZE as u32 {
        return None;
    }
    let index = ((u32_at(header, 0x154)? >> 8) & 0x3ff) as u16;
    (index != 0).then_some(index)
}

fn u32_at(b: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(offset..offset.checked_add(4)?)?.try_into().ok()?))
}

fn u64_at(b: &[u8], offset: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(offset..offset.checked_add(8)?)?.try_into().ok()?))
}

fn checked_file(path: &Path) -> Result<fs::File> {
    let meta = fs::symlink_metadata(path)?;
    ensure!(meta.is_file() && !super::save_layout::linked(&meta), "not a regular file");
    Ok(fs::File::open(path)?)
}

fn read_at(f: &mut fs::File, off: u64, len: usize, limit: usize) -> Result<Vec<u8>> {
    ensure!(len <= limit && off.checked_add(len as u64).is_some_and(|end| f.metadata().is_ok_and(|m| end <= m.len())), "invalid texture data range");
    f.seek(SeekFrom::Start(off))?;
    let mut data = vec![0; len];
    f.read_exact(&mut data)?;
    Ok(data)
}

fn known_game(game: &Path) -> Result<bool> {
    let mut f = checked_file(&game.join("common.rpf"))?;
    ensure!(f.metadata()?.len() <= 16 * 1024 * 1024, "unknown common archive");
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop { let n = f.read(&mut buf)?; if n == 0 { break; } hasher.update(&buf[..n]); }
    Ok(format!("{:x}", hasher.finalize()) == COMMON_SHA256)
}

pub(super) fn preview(game: &Path, save_data: &Path) -> Option<String> {
    let result = (|| -> Result<String> {
        let mut f = checked_file(save_data)?;
        let mut header = [0; HEADER_SIZE];
        f.read_exact(&mut header)?;
        let idx = mission_index(&header).context("unsupported save header")?;
        let hash = mapping::texture_for(idx).context("mission has no picture")?;
        ensure!(known_game(game)?, "unknown or modified mission catalog");
        let bytes = texture_png(&game.join(STORE), hash)?;
        Ok(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
    })();
    result.ok()
}

fn virtual_offset(word: u64) -> u64 { ((word >> 30) & 0x3fffff) << 12 }
fn file_offset(word: u64) -> u64 { (word & 0xffffff) << 8 }

// RDS5 mode 0 uses the 64 KiB texture-store tile order. This differs
// from the runtime render-target's RB+ swizzle at the microtile level.
// The patterns put one block-coordinate bit in each address bit from
// least significant to most significant (see vicerpf's FORMAT.md).
fn detile_store_blocks(tiled: &[u8], width: usize, height: usize, elem: usize) -> Result<Vec<u8>> {
    let pattern: &[u8] = match elem {
        8 => b"xyxxyyxyxyxyx",
        16 => b"xyxyyxyxyxyx",
        _ => anyhow::bail!("unsupported texture-store block size"),
    };
    let tile_w = 1usize << pattern.iter().filter(|&&p| p == b'x').count();
    let tile_h = 1usize << pattern.iter().filter(|&&p| p == b'y').count();
    ensure!(tile_w * tile_h * elem == 65536 && width % tile_w == 0
        && height % tile_h == 0 && tiled.len() == width * height * elem,
        "invalid texture-store tile dimensions");
    let mut linear = vec![0; tiled.len()];
    for y in 0..height { for x in 0..width {
        let tile = (y / tile_h) * (width / tile_w) + x / tile_w;
        let (mut a, mut b) = (x % tile_w, y % tile_h);
        let mut block = 0;
        for (bit, &axis) in pattern.iter().enumerate() {
            let coord = if axis == b'x' { &mut a } else { &mut b };
            block |= (*coord & 1) << bit;
            *coord >>= 1;
        }
        let from = tile * 65536 + block * elem;
        let to = (y * width + x) * elem;
        linear[to..to + elem].copy_from_slice(&tiled[from..from + elem]);
    }}
    Ok(linear)
}

fn texture_png(store: &Path, hash: u64) -> Result<Vec<u8>> {
    let mut f = checked_file(store)?;
    let h = read_at(&mut f, 0, 24, 24)?;
    ensure!(&h[..4] == b"RDS5", "unsupported texture store");
    let n = u32_at(&h, 4).context("chunk count")? as usize;
    ensure!((3..=1_000_000).contains(&n), "invalid chunk count");
    let table = read_at(&mut f, 16, n * 8, 8_000_000)?;
    let index_off = (u64_at(&table, 0).context("missing index")? & 0xffffffff) * 256;
    let index = read_at(&mut f, index_off, 16, 16)?;
    ensure!(&index[..4] == b"ETPF", "invalid texture index");
    let count = u32_at(&index, 8).context("texture count")? as usize;
    ensure!((1..=65535).contains(&count), "invalid texture count");
    let rows = read_at(&mut f, index_off + 16, count * 24, 65535 * 24)?;
    let pos = (0..count).find(|&i| u64_at(&rows, count * 16 + i * 8) == Some(hash)).context("texture not found")?;
    let d0 = u32_at(&rows, pos * 16).context("texture descriptor")?;
    let d1 = u32_at(&rows, pos * 16 + 4).context("texture descriptor")?;
    let d2 = u32_at(&rows, pos * 16 + 8).context("texture descriptor")?;
    let (w, h) = ((d0 & 0x3fff) as usize + 1, ((d0 >> 14) & 0x3fff) as usize + 1);
    let format = (d1 >> 3) & 0x7f;
    ensure!((w, h) == (WIDTH, HEIGHT) && (d1 >> 24) & 15 == 0
        && (d1 >> 10) & 0x7ff == 0, "unsupported mission texture layout");
    let elem = match format { 71 => 8, 98 => 16, _ => anyhow::bail!("unsupported block format") };
    let tiled_size = w / 4 * (h / 4) * elem;
    let start = u64::from(d2 & 0x1fffff) * 4096;
    let idx = (1..n - 1).find(|&i| u64_at(&table, i * 8).is_some_and(|x| virtual_offset(x) == start)).context("texture chunk not found")?;
    let current = u64_at(&table, idx * 8).context("chunk word")?;
    let next = u64_at(&table, (idx + 1) * 8).context("next chunk word")?;
    ensure!(virtual_offset(next).checked_sub(start) == Some(tiled_size as u64), "unsupported texture chunk");
    let offset = file_offset(current);
    let stored = file_offset(next).checked_sub(offset).and_then(|n| n.checked_sub(current >> 52)).context("invalid chunk bounds")? as usize;
    let compressed = read_at(&mut f, offset, stored, tiled_size + 65536)?;
    let mut tiled = vec![0; tiled_size];
    match (current >> 26) & 15 {
        0 => { ensure!(compressed.len() == tiled_size, "bad stored texture"); tiled.copy_from_slice(&compressed); }
        8 => {
            let mut stream = flate2::read::ZlibDecoder::new(compressed.as_slice());
            stream.read_exact(&mut tiled)?;
            ensure!(stream.read(&mut [0])? == 0, "excess texture data");
        }
        bc @ (1 | 7) if (bc == 1 && elem == 8) || (bc == 7 && elem == 16) => {
            let tables = bcpack::Tables::parse_with(include_bytes!("../../../../crates/larp-formats/src/bcpack/bcpack-tables.bin"), false)
                .map_err(|e| anyhow::anyhow!("BCPack tables: {e}"))?;
            bcpack::decode(bc as u8, &compressed, &mut tiled, &tables).map_err(|e| anyhow::anyhow!("BCPack: {e}"))?;
        }
        _ => anyhow::bail!("unsupported chunk compression"),
    }
    let linear = detile_store_blocks(&tiled, w / 4, h / 4, elem)?;

    // A 512x256 image comfortably fills the Home card. Average each 2x2
    // pixel group rather than retaining megabytes of full-size UI art.
    let (ow, oh) = (w / 2, h / 2);
    let mut pixels = vec![0; ow * oh * 3];
    for (i, block) in linear.chunks_exact(elem).enumerate() {
        let mut rgba = [0u8; 64];
        if elem == 8 { bcdec_rs::bc1(block, &mut rgba, 16); }
        else { bcdec_rs::bc7(block, &mut rgba, 16); }
        let (bx, by) = (i % (w / 4) * 2, i / (w / 4) * 2);
        for y in 0..2 { for x in 0..2 { for c in 0..3 {
            let i0 = ((y * 2) * 4 + x * 2) * 4 + c;
            let val = u16::from(rgba[i0]) + u16::from(rgba[i0 + 4])
                + u16::from(rgba[i0 + 16]) + u16::from(rgba[i0 + 20]);
            pixels[((by + y) * ow + bx + x) * 3 + c] = ((val + 2) / 4) as u8;
        }}}
    }
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, ow as u32, oh as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&pixels)?;
        writer.finish()?;
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_story_mission_not_progress_or_slot() {
        let mut header = [0u8; HEADER_SIZE];
        header[..4].copy_from_slice(b"ASAV");
        header[4..8].copy_from_slice(&2u32.to_le_bytes());
        header[8..12].copy_from_slice(&1u32.to_le_bytes());
        header[0x14..0x18].copy_from_slice(&(HEADER_SIZE as u32).to_le_bytes());
        header[0x154..0x158].copy_from_slice(&0x1e606b00u32.to_le_bytes());
        assert_eq!(mission_index(&header), Some(107));
        assert_eq!(mapping::texture_for(107), Some(0xbf066ca60b725947));
        assert_eq!(mapping::texture_for(11), Some(0x3f19400d1daa9deb));
        assert_eq!(mapping::texture_for(0), None);
        header[8] = 2;
        assert_eq!(mission_index(&header), None);
        assert_eq!(mission_index(&header[..10]), None);
    }

    #[test]
    #[ignore = "requires the user's local Xbox game installation"]
    fn decode_local_mission_art() {
        let game = std::env::var_os("VODKA_TEST_GAME_DIR").expect("VODKA_TEST_GAME_DIR");
        let game = Path::new(&game);
        assert!(known_game(game).unwrap());
        let out = std::env::var_os("VODKA_TEST_ART_DIR").expect("VODKA_TEST_ART_DIR");
        for idx in [2, 5, 11, 107] {
            let bytes = texture_png(&game.join(STORE), mapping::texture_for(idx).unwrap()).unwrap();
            assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
            fs::write(Path::new(&out).join(format!("mission-{idx}.png")), bytes).unwrap();
        }
    }
}
