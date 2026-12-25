use sha2::{Digest, Sha256};

pub const MAX_CLIPBOARD_IMAGE_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_RAW_IMAGE_BYTES: usize = 32 * 1024 * 1024;
pub const THUMB_MAX_DIM: u32 = 128;

const PNG_SIG: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
const LEN_BASE: [usize; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [usize; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

pub struct PreparedClipboardImage {
    pub png_bytes: Vec<u8>,
    pub thumb_bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub sha256: String,
}

fn read_le_u16(b: &[u8], off: usize) -> Option<u16> {
    b.get(off..off + 2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
}

fn read_le_u32(b: &[u8], off: usize) -> Option<u32> {
    b.get(off..off + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_le_i32(b: &[u8], off: usize) -> Option<i32> {
    b.get(off..off + 4)
        .map(|s| i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

pub fn decode_png_to_rgba(png_bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if png_bytes.len() > MAX_RAW_IMAGE_BYTES {
        return None;
    }
    let img = tauri::image::Image::from_bytes(png_bytes).ok()?;
    let w = img.width();
    let h = img.height();
    if w == 0 || h == 0 || (w as u64) * (h as u64) > 64_000_000 {
        return None;
    }
    Some((w, h, img.rgba().to_vec()))
}

fn extract_masked_channel(word: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let shifted_mask = mask >> shift;
    let bits = (shifted_mask.count_ones()).max(1);
    let raw = (word & mask) >> shift;
    if bits >= 8 {
        (raw >> (bits - 8)) as u8
    } else {
        ((raw * 255) / ((1u32 << bits) - 1)) as u8
    }
}

pub fn decode_dib_to_rgba(dib: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if dib.len() < 40 || dib.len() > MAX_RAW_IMAGE_BYTES {
        return None;
    }
    let header_size = read_le_u32(dib, 0)? as usize;
    if header_size < 40 || header_size > dib.len() {
        return None;
    }
    let width_i = read_le_i32(dib, 4)?;
    let height_i = read_le_i32(dib, 8)?;
    if width_i <= 0 || height_i == 0 {
        return None;
    }
    let width = width_i as u32;
    let top_down = height_i < 0;
    let height = height_i.unsigned_abs();
    if width > 16_384 || height > 16_384 || (width as u64) * (height as u64) > 64_000_000 {
        return None;
    }

    let bpp = read_le_u16(dib, 14)?;
    if bpp != 24 && bpp != 32 {
        return None;
    }
    let compression = read_le_u32(dib, 16)?;
    let clr_used = read_le_u32(dib, 32)? as usize;
    let extra_masks = if compression == 3 && header_size == 40 {
        12usize
    } else {
        0usize
    };
    if compression != 0 && !(compression == 3 && bpp == 32) {
        return None;
    }

    let pixel_offset = header_size
        .checked_add(extra_masks)?
        .checked_add(clr_used.checked_mul(4)?)?;
    if pixel_offset > dib.len() {
        return None;
    }

    let (r_mask, g_mask, b_mask, a_mask) = if compression == 3 {
        let r = read_le_u32(dib, 40)?;
        let g = read_le_u32(dib, 44)?;
        let b = read_le_u32(dib, 48)?;
        let a = if header_size >= 56 {
            read_le_u32(dib, 52).unwrap_or(0)
        } else {
            0
        };
        (r, g, b, a)
    } else {
        (0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000)
    };

    let stride = if bpp == 24 {
        (width as usize * 3 + 3) & !3
    } else {
        width as usize * 4
    };
    let needed = pixel_offset.checked_add(stride.checked_mul(height as usize)?)?;
    if needed > dib.len() {
        return None;
    }

    let pixels = &dib[pixel_offset..];
    let total_px = (width as usize) * (height as usize);
    let mut rgba = vec![0u8; total_px * 4];
    let mut any_nonzero_alpha = false;

    for y in 0..height as usize {
        let src_y = if top_down { y } else { height as usize - 1 - y };
        let row = &pixels[src_y * stride..src_y * stride + stride];
        let dst_row = &mut rgba[y * width as usize * 4..(y + 1) * width as usize * 4];

        if bpp == 24 {
            for x in 0..width as usize {
                let s = x * 3;
                let d = x * 4;
                dst_row[d] = row[s + 2];
                dst_row[d + 1] = row[s + 1];
                dst_row[d + 2] = row[s];
                dst_row[d + 3] = 255;
            }
            any_nonzero_alpha = true;
        } else {
            for x in 0..width as usize {
                let s = x * 4;
                let d = x * 4;
                if compression == 3 {
                    let word = u32::from_le_bytes([row[s], row[s + 1], row[s + 2], row[s + 3]]);
                    dst_row[d] = extract_masked_channel(word, r_mask);
                    dst_row[d + 1] = extract_masked_channel(word, g_mask);
                    dst_row[d + 2] = extract_masked_channel(word, b_mask);
                    let a = if a_mask != 0 {
                        extract_masked_channel(word, a_mask)
                    } else {
                        255
                    };
                    if a != 0 {
                        any_nonzero_alpha = true;
                    }
                    dst_row[d + 3] = a;
                } else {
                    dst_row[d] = row[s + 2];
                    dst_row[d + 1] = row[s + 1];
                    dst_row[d + 2] = row[s];
                    let a = row[s + 3];
                    if a != 0 {
                        any_nonzero_alpha = true;
                    }
                    dst_row[d + 3] = a;
                }
            }
        }
    }

    // GDI 32bpp BI_RGB screenshots often leave alpha bytes as 0; treat as fully opaque
    if !any_nonzero_alpha {
        for px in rgba.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
    }

    Some((width, height, rgba))
}

pub fn encode_dib_from_rgba(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let pixel_bytes = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)?;
    if rgba.len() < pixel_bytes {
        return None;
    }
    let mut out = Vec::with_capacity(40 + pixel_bytes);
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(height as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    let stride = width as usize * 4;
    for y in (0..height as usize).rev() {
        let row = &rgba[y * stride..(y + 1) * stride];
        for px in row.as_chunks::<4>().0 {
            out.push(px[2]);
            out.push(px[1]);
            out.push(px[0]);
            out.push(px[3]);
        }
    }
    Some(out)
}

pub fn downscale_rgba(rgba: &[u8], w: u32, h: u32, max_w: u32, max_h: u32) -> (u32, u32, Vec<u8>) {
    if w == 0 || h == 0 || (w <= max_w && h <= max_h) {
        return (w, h, rgba.to_vec());
    }
    let scale = (max_w as f64 / w as f64).min(max_h as f64 / h as f64);
    let nw = ((w as f64 * scale).round() as u32).max(1);
    let nh = ((h as f64 * scale).round() as u32).max(1);
    let mut out = vec![0u8; (nw as usize) * (nh as usize) * 4];

    for dy in 0..nh {
        let y0 = (dy as f64 * h as f64 / nh as f64).floor() as u32;
        let y1 = (((dy + 1) as f64 * h as f64 / nh as f64).ceil() as u32).min(h);
        let y1 = y1.max(y0 + 1);
        for dx in 0..nw {
            let x0 = (dx as f64 * w as f64 / nw as f64).floor() as u32;
            let x1 = (((dx + 1) as f64 * w as f64 / nw as f64).ceil() as u32).min(w);
            let x1 = x1.max(x0 + 1);
            let mut sum = [0u64; 4];
            let mut count = 0u64;
            for sy in y0..y1 {
                let row_base = (sy as usize * w as usize) * 4;
                for sx in x0..x1 {
                    let i = row_base + (sx as usize) * 4;
                    sum[0] += rgba[i] as u64;
                    sum[1] += rgba[i + 1] as u64;
                    sum[2] += rgba[i + 2] as u64;
                    sum[3] += rgba[i + 3] as u64;
                    count += 1;
                }
            }
            let di = ((dy as usize * nw as usize) + dx as usize) * 4;
            out[di] = (sum[0] / count) as u8;
            out[di + 1] = (sum[1] / count) as u8;
            out[di + 2] = (sum[2] / count) as u8;
            out[di + 3] = (sum[3] / count) as u8;
        }
    }
    (nw, nh, out)
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn append_png_chunk(out: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    let crc_start = out.len();
    out.extend_from_slice(tag);
    out.extend_from_slice(payload);
    let c = crc32(&out[crc_start..]);
    out.extend_from_slice(&c.to_be_bytes());
}

struct BitWriter<'a> {
    out: &'a mut Vec<u8>,
    buf: u32,
    count: u8,
}

impl<'a> BitWriter<'a> {
    fn new(out: &'a mut Vec<u8>) -> Self {
        Self {
            out,
            buf: 0,
            count: 0,
        }
    }

    fn write_lsb(&mut self, val: u32, bits: u8) {
        self.buf |= val << self.count;
        self.count += bits;
        while self.count >= 8 {
            self.out.push((self.buf & 0xFF) as u8);
            self.buf >>= 8;
            self.count -= 8;
        }
    }

    fn write_msb(&mut self, val: u32, bits: u8) {
        for i in (0..bits).rev() {
            self.write_lsb((val >> i) & 1, 1);
        }
    }

    fn emit_lit_len(&mut self, sym: usize) {
        if sym <= 143 {
            self.write_msb((0x30 + sym) as u32, 8);
        } else if sym <= 255 {
            self.write_msb((0x190 + (sym - 144)) as u32, 9);
        } else if sym <= 279 {
            self.write_msb((sym - 256) as u32, 7);
        } else {
            self.write_msb((0xC0 + (sym - 280)) as u32, 8);
        }
    }

    fn finish(&mut self) {
        if self.count > 0 {
            self.out.push((self.buf & 0xFF) as u8);
            self.buf = 0;
            self.count = 0;
        }
    }
}

fn hash4(input: &[u8], i: usize) -> usize {
    let h = (input[i] as u32).wrapping_mul(73_856_093)
        ^ (input[i + 1] as u32).wrapping_mul(19_349_663)
        ^ (input[i + 2] as u32).wrapping_mul(83_492_791)
        ^ (input[i + 3] as u32).wrapping_mul(16_777_619);
    (h as usize) & 0xFFFF
}

fn compress_zlib_fixed(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len() / 2 + 16);
    out.push(0x78);
    out.push(0x01);

    {
        let mut bw = BitWriter::new(&mut out);
        bw.write_lsb(0b011, 3); // BFINAL = 1, BTYPE = 01 (fixed Huffman)

        let mut head = vec![-1i32; 65536];
        let mut i = 0usize;
        while i < input.len() {
            let mut best_len = 0usize;
            let mut best_dist = 0usize;

            if i + 3 < input.len() {
                let h = hash4(input, i);
                let cand = head[h];
                head[h] = i as i32;
                if cand >= 0 {
                    let cu = cand as usize;
                    let dist = i - cu;
                    if dist > 0 && dist <= 32_768 {
                        let max_l = (input.len() - i).min(258);
                        let mut l = 0usize;
                        while l < max_l && input[cu + l] == input[i + l] {
                            l += 1;
                        }
                        if l >= 4 {
                            best_len = l;
                            best_dist = dist;
                        }
                    }
                }
            }

            if best_len >= 4 {
                let mut li = 0usize;
                while li + 1 < LEN_BASE.len() && best_len >= LEN_BASE[li + 1] {
                    li += 1;
                }
                bw.emit_lit_len(257 + li);
                if LEN_EXTRA[li] > 0 {
                    bw.write_lsb((best_len - LEN_BASE[li]) as u32, LEN_EXTRA[li]);
                }

                let mut di = 0usize;
                while di + 1 < DIST_BASE.len() && best_dist >= DIST_BASE[di + 1] {
                    di += 1;
                }
                bw.write_msb(di as u32, 5);
                if DIST_EXTRA[di] > 0 {
                    bw.write_lsb((best_dist - DIST_BASE[di]) as u32, DIST_EXTRA[di]);
                }

                for k in 1..best_len {
                    if i + k + 3 < input.len() {
                        let hk = hash4(input, i + k);
                        head[hk] = (i + k) as i32;
                    }
                }
                i += best_len;
            } else {
                bw.emit_lit_len(input[i] as usize);
                i += 1;
            }
        }

        bw.emit_lit_len(256);
        bw.finish();
    }

    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &b in input {
        s1 = (s1 + b as u32) % 65_521;
        s2 = (s2 + s1) % 65_521;
    }
    let adler = (s2 << 16) | s1;
    out.extend_from_slice(&adler.to_be_bytes());
    out
}

pub fn encode_rgba_to_png(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let row_bytes = (width as usize).checked_mul(4)?;
    let expected = row_bytes.checked_mul(height as usize)?;
    if width == 0 || height == 0 || rgba.len() < expected {
        return None;
    }

    // Apply PNG Sub filter per scanline to improve fixed-Huffman screenshot compression
    let mut filtered = Vec::with_capacity((row_bytes + 1) * height as usize);
    for y in 0..height as usize {
        filtered.push(1); // Sub filter
        let row = &rgba[y * row_bytes..(y + 1) * row_bytes];
        for x in 0..row_bytes {
            let left = if x >= 4 { row[x - 4] } else { 0 };
            filtered.push(row[x].wrapping_sub(left));
        }
    }

    let idat = compress_zlib_fixed(&filtered);
    let mut out = Vec::with_capacity(64 + idat.len());
    out.extend_from_slice(&PNG_SIG);

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // 8-bit depth
    ihdr[9] = 6; // RGBA
    ihdr[10] = 0;
    ihdr[11] = 0;
    ihdr[12] = 0;
    append_png_chunk(&mut out, b"IHDR", &ihdr);
    append_png_chunk(&mut out, b"IDAT", &idat);
    append_png_chunk(&mut out, b"IEND", &[]);
    Some(out)
}

pub fn sha256_image_key(width: u32, height: u32, rgba: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(width.to_le_bytes());
    h.update(height.to_le_bytes());
    h.update(rgba);
    h.finalize().iter().map(|b| format!("{:02x}", b)).collect()
}

pub fn prepare_stored_image_and_thumb(
    raw_png: Option<&[u8]>,
    raw_dib: Option<&[u8]>,
) -> Option<PreparedClipboardImage> {
    let (decoded_w, decoded_h, decoded_rgba, precompressed_png) = match (raw_png, raw_dib) {
        (Some(png), _) => {
            let (w, h, rgba) = decode_png_to_rgba(png)?;
            (w, h, rgba, Some(png))
        }
        (None, Some(dib)) => {
            let (w, h, rgba) = decode_dib_to_rgba(dib)?;
            (w, h, rgba, None)
        }
        (None, None) => return None,
    };

    let sha256 = sha256_image_key(decoded_w, decoded_h, &decoded_rgba);
    let (tw, th, t_rgba) = downscale_rgba(
        &decoded_rgba,
        decoded_w,
        decoded_h,
        THUMB_MAX_DIM,
        THUMB_MAX_DIM,
    );
    let thumb_bytes = encode_rgba_to_png(tw, th, &t_rgba)?;

    if let Some(png) = precompressed_png {
        if png.len() <= MAX_CLIPBOARD_IMAGE_BYTES {
            return Some(PreparedClipboardImage {
                png_bytes: png.to_vec(),
                thumb_bytes,
                width: decoded_w,
                height: decoded_h,
                sha256,
            });
        }
    }

    let mut cur_w = decoded_w;
    let mut cur_h = decoded_h;
    let mut cur_rgba = decoded_rgba;
    if let Some(encoded) = encode_rgba_to_png(cur_w, cur_h, &cur_rgba) {
        if encoded.len() <= MAX_CLIPBOARD_IMAGE_BYTES {
            return Some(PreparedClipboardImage {
                png_bytes: encoded,
                thumb_bytes,
                width: cur_w,
                height: cur_h,
                sha256,
            });
        }
    }

    for cap in [1920u32, 1280u32, 960u32] {
        let (nw, nh, next_rgba) = downscale_rgba(&cur_rgba, cur_w, cur_h, cap, cap);
        cur_w = nw;
        cur_h = nh;
        cur_rgba = next_rgba;
        if let Some(encoded) = encode_rgba_to_png(cur_w, cur_h, &cur_rgba) {
            if encoded.len() <= MAX_CLIPBOARD_IMAGE_BYTES {
                return Some(PreparedClipboardImage {
                    png_bytes: encoded,
                    thumb_bytes,
                    width: cur_w,
                    height: cur_h,
                    sha256,
                });
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_and_decodes_rgba_png_roundtrip() {
        let mut rgba = vec![0u8; 32 * 24 * 4];
        for y in 0..24u32 {
            for x in 0..32u32 {
                let i = ((y * 32 + x) * 4) as usize;
                rgba[i] = (x * 8) as u8;
                rgba[i + 1] = (y * 10) as u8;
                rgba[i + 2] = ((x + y) * 4) as u8;
                rgba[i + 3] = 255;
            }
        }
        let png = encode_rgba_to_png(32, 24, &rgba).expect("png encode");
        assert!(png.starts_with(&PNG_SIG));
        let (dw, dh, decoded) = decode_png_to_rgba(&png).expect("png decode");
        assert_eq!((dw, dh), (32, 24));
        assert_eq!(decoded, rgba);
    }

    #[test]
    fn converts_dib_roundtrip_and_promotes_opaque_gdi_alpha() {
        let rgba = vec![
            10, 20, 30, 0, // zero alpha everywhere (typical GDI screenshot)
            40, 50, 60, 0, //
            70, 80, 90, 0, //
            110, 120, 130, 0,
        ];
        let dib = encode_dib_from_rgba(2, 2, &rgba).expect("dib encode");
        let (dw, dh, out) = decode_dib_to_rgba(&dib).expect("dib decode");
        assert_eq!((dw, dh), (2, 2));
        assert_eq!(out[0..4], [10, 20, 30, 255]);
        assert_eq!(out[12..16], [110, 120, 130, 255]);
    }

    #[test]
    fn downscales_large_image_and_produces_thumbnail() {
        let rgba = vec![120u8; 640 * 320 * 4];
        let dib = encode_dib_from_rgba(640, 320, &rgba).unwrap();
        let prepared = prepare_stored_image_and_thumb(None, Some(&dib)).expect("prepared");
        assert_eq!((prepared.width, prepared.height), (640, 320));
        assert!(prepared.png_bytes.len() <= MAX_CLIPBOARD_IMAGE_BYTES);
        let (tw, th, _) = decode_png_to_rgba(&prepared.thumb_bytes).unwrap();
        assert_eq!((tw, th), (128, 64));
    }
}
