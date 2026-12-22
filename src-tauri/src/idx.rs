use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Clone, Debug)]
pub struct IdxEntry {
    pub name: String,
    pub offset: u32,
    pub size: u32,
}

pub fn list_entries(idx_path: &Path) -> Result<Vec<IdxEntry>, String> {
    let mut f = File::open(idx_path).map_err(|e| format!("Cannot open KonMenu.idx: {e}"))?;
    let mut hdr = [0u8; 16];
    f.read_exact(&mut hdr).map_err(|e| format!("Header read failed: {e}"))?;
    if &hdr[0..4] != b"IDX2" {
        return Err("Invalid IDX2 magic".into());
    }
    let count = u16::from_le_bytes([hdr[6], hdr[7]]) as usize;
    f.seek(SeekFrom::Start(0x420)).map_err(|e| e.to_string())?;

    let mut entries = Vec::with_capacity(count);
    let mut row = [0u8; 48];
    for _ in 0..count {
        f.read_exact(&mut row).map_err(|e| e.to_string())?;
        let offset = u32::from_le_bytes(row[0..4].try_into().unwrap());
        let size = u32::from_le_bytes(row[4..8].try_into().unwrap());
        let name_end = row[16..48].iter().position(|&b| b == 0).unwrap_or(32);
        let name = String::from_utf8_lossy(&row[16..16 + name_end]).to_string();
        entries.push(IdxEntry { name, offset, size });
    }
    Ok(entries)
}

pub fn read_entry(idx_path: &Path, entry_name: &str) -> Result<Vec<u8>, String> {
    let entries = list_entries(idx_path)?;
    let entry = entries
        .into_iter()
        .find(|e| e.name.eq_ignore_ascii_case(entry_name))
        .ok_or_else(|| format!("Entry not found in IDX2: {entry_name}"))?;
    let mut f = File::open(idx_path).map_err(|e| e.to_string())?;
    f.seek(SeekFrom::Start(entry.offset as u64))
        .map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; entry.size as usize];
    f.read_exact(&mut buf).map_err(|e| e.to_string())?;
    Ok(buf)
}

/// Decodes an EL01 image (mode 0x04 RLE or 0x08 palette-RLE + optional XOR filters)
/// into a standard 24-bit Windows BMP byte buffer.
pub fn decode_el01_to_bmp(data: &[u8]) -> Result<Vec<u8>, String> {
    if data.len() < 32 || &data[0..4] != b"EL01" {
        return Err("Not an EL01 image".into());
    }
    let a = u16::from_le_bytes([data[0x0a], data[0x0b]]) as usize;
    let c = u16::from_le_bytes([data[0x0c], data[0x0d]]) as usize;
    if a + 4 > data.len() {
        return Err("Truncated EL01 header".into());
    }
    let rel = u32::from_le_bytes(data[a..a + 4].try_into().unwrap()) as usize;
    let layer_off = rel + c;
    if layer_off + 0x14 > data.len() {
        return Err("Invalid EL01 layer offset".into());
    }
    let layer = &data[layer_off..];
    let flag = layer[2];
    let width = u16::from_le_bytes([layer[0x0c], layer[0x0d]]) as usize;
    let height = u16::from_le_bytes([layer[0x0e], layer[0x0f]]) as usize;
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return Err(format!("Invalid EL01 dimensions: {width}x{height}"));
    }

    let total_pixels = width * height;
    // Pixels stored as 0x00RRGGBB (matching little-endian BGR0 from KonMenu.exe DIB)
    let mut pixels = vec![0u32; total_pixels];
    let mode = flag & 0x2c;
    let escape = layer[0x12];

    match mode {
        0x04 => {
            // Direct RLE (0x40fd50)
            let mut p = 0x14usize;
            let mut idx = 0usize;
            while p < layer.len() && idx < total_pixels {
                let b = layer[p];
                p += 1;
                if b == escape {
                    if p >= layer.len() {
                        break;
                    }
                    let count = layer[p];
                    p += 1;
                    if count == 0xff {
                        if p + 2 > layer.len() {
                            break;
                        }
                        let val = (b as u32) | ((layer[p] as u32) << 8) | ((layer[p + 1] as u32) << 16);
                        p += 2;
                        pixels[idx] = val;
                        idx += 1;
                    } else if count == 0 {
                        break;
                    } else {
                        if p + 3 > layer.len() {
                            break;
                        }
                        let val = (layer[p] as u32)
                            | ((layer[p + 1] as u32) << 8)
                            | ((layer[p + 2] as u32) << 16);
                        p += 3;
                        let n = (count as usize).min(total_pixels - idx);
                        for k in 0..n {
                            pixels[idx + k] = val;
                        }
                        idx += n;
                    }
                } else {
                    if p + 2 > layer.len() {
                        break;
                    }
                    let val = (b as u32) | ((layer[p] as u32) << 8) | ((layer[p + 1] as u32) << 16);
                    p += 2;
                    pixels[idx] = val;
                    idx += 1;
                }
            }
        }
        0x08 => {
            // Palette RLE (0x40ffe0)
            let pal_count = layer[0x11] as usize;
            let pal_start = 0x14usize;
            let mut p = pal_start + pal_count * 4;
            let mut idx = 0usize;
            while p < layer.len() && idx < total_pixels {
                let b = layer[p];
                p += 1;
                if b == escape {
                    if p >= layer.len() {
                        break;
                    }
                    let a_byte = layer[p];
                    p += 1;
                    if a_byte == 0xff {
                        if p + 2 > layer.len() {
                            break;
                        }
                        let val = (b as u32) | ((layer[p] as u32) << 8) | ((layer[p + 1] as u32) << 16);
                        p += 2;
                        pixels[idx] = val;
                        idx += 1;
                    } else {
                        let (pal_idx, count) = if pal_count == 1 {
                            (0usize, a_byte)
                        } else {
                            if p >= layer.len() {
                                break;
                            }
                            let cnt = layer[p];
                            p += 1;
                            (a_byte as usize, cnt)
                        };
                        if count == 0 {
                            break;
                        }
                        let poff = pal_start + pal_idx * 4;
                        if poff + 3 > layer.len() {
                            break;
                        }
                        let val = (layer[poff] as u32)
                            | ((layer[poff + 1] as u32) << 8)
                            | ((layer[poff + 2] as u32) << 16);
                        let n = (count as usize).min(total_pixels - idx);
                        for k in 0..n {
                            pixels[idx + k] = val;
                        }
                        idx += n;
                    }
                } else {
                    if p + 2 > layer.len() {
                        break;
                    }
                    let val = (b as u32) | ((layer[p] as u32) << 8) | ((layer[p + 1] as u32) << 16);
                    p += 2;
                    pixels[idx] = val;
                    idx += 1;
                }
            }
        }
        other => return Err(format!("Unsupported EL01 mode: 0x{other:02x}")),
    }

    // Horizontal XOR filter (0x40fc00)
    if (flag & 0x01) != 0 {
        for y in 0..height {
            let row = y * width;
            for x in 1..width {
                pixels[row + x] = (pixels[row + x] ^ pixels[row + x - 1]) & 0x00ff_ffff;
            }
        }
    }

    // Vertical XOR filter (0x40fc60)
    if (flag & 0x02) != 0 {
        for y in 1..height {
            let row = y * width;
            let prev = (y - 1) * width;
            for x in 0..width {
                pixels[row + x] = (pixels[row + x] ^ pixels[prev + x]) & 0x00ff_ffff;
            }
        }
    }

    Ok(encode_bgr_to_bmp(&pixels, width, height))
}

fn encode_bgr_to_bmp(pixels: &[u32], width: usize, height: usize) -> Vec<u8> {
    let row_stride = (width * 3 + 3) & !3;
    let img_size = row_stride * height;
    let file_size = 54 + img_size;
    let mut out = vec![0u8; file_size];

    // BITMAPFILEHEADER (14 bytes)
    out[0..2].copy_from_slice(b"BM");
    out[2..6].copy_from_slice(&(file_size as u32).to_le_bytes());
    out[10..14].copy_from_slice(&54u32.to_le_bytes());

    // BITMAPINFOHEADER (40 bytes) — positive height = bottom-up DIB (matches KonMenu.exe)
    out[14..18].copy_from_slice(&40u32.to_le_bytes());
    out[18..22].copy_from_slice(&(width as i32).to_le_bytes());
    out[22..26].copy_from_slice(&(height as i32).to_le_bytes());
    out[26..28].copy_from_slice(&1u16.to_le_bytes());
    out[28..30].copy_from_slice(&24u16.to_le_bytes());
    out[34..38].copy_from_slice(&(img_size as u32).to_le_bytes());

    for y in 0..height {
        let dst_row = 54 + y * row_stride;
        let src_row = y * width;
        for x in 0..width {
            let p = pixels[src_row + x];
            let d = dst_row + x * 3;
            out[d] = (p & 0xff) as u8;
            out[d + 1] = ((p >> 8) & 0xff) as u8;
            out[d + 2] = ((p >> 16) & 0xff) as u8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_real_wp01_if_present() {
        let path = &Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\data\KonMenu.idx");
        if !path.exists() {
            return;
        }
        let raw = read_entry(path, "wp01_800.el").expect("wp01_800.el should exist");
        let bmp = decode_el01_to_bmp(&raw).expect("EL01 decode should succeed");
        assert_eq!(&bmp[0..2], b"BM");
        assert_eq!(bmp.len(), 54 + 800 * 600 * 3);
    }
}
