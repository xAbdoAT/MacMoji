use crate::storage::{data_dir, EmojiCategory};
use rustybuzz::ttf_parser::{GlyphId, RasterImageFormat};
use rustybuzz::{Face, UnicodeBuffer};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::Mutex;

const EMBEDDED_CATALOG: &str = include_str!("../data/emoji_catalog.json");
// Prefer 64px strike (2x Retina for 30px display, contains all 6,261 glyphs, ~5x smaller in RAM than 96px)
const STRIKE_PPEMS: &[u16] = &[64, 72, 88, 56, 48, 32, u16::MAX];
const PAK_MAGIC: &[u8; 4] = b"AEP2";
const MAX_LRU_ENTRIES: usize = 320;

#[derive(Deserialize)]
struct CatalogFile {
    categories: Vec<EmojiCategory>,
}

pub struct FontEngine {
    pub font_path: Option<String>,
    pak_path: Option<PathBuf>,
    glyph_map: HashMap<String, u16>,
    system_keys: HashSet<String>,
    gid_offsets: HashMap<u16, (u64, u32)>,
    png_cache: Mutex<HashMap<u16, Vec<u8>>>,
    pub categories: Vec<EmojiCategory>,
}

pub fn emoji_to_hex_key(s: &str) -> String {
    s.chars()
        .map(|c| format!("{:x}", c as u32))
        .collect::<Vec<_>>()
        .join("-")
}

fn discover_font_path() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("AppleColorEmoji-Windows.ttf"));
            candidates.push(dir.join("AppleColorEmoji.ttf"));
            candidates.push(dir.join("resources").join("AppleColorEmoji-Windows.ttf"));
            candidates.push(dir.join("resources").join("AppleColorEmoji.ttf"));
        }
    }

    candidates.push(data_dir().join("AppleColorEmoji-Windows.ttf"));
    candidates.push(data_dir().join("AppleColorEmoji.ttf"));

    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let user_fonts = PathBuf::from(&local)
            .join("Microsoft")
            .join("Windows")
            .join("Fonts");
        candidates.push(user_fonts.join("AppleColorEmoji-Windows.ttf"));
        candidates.push(user_fonts.join("AppleColorEmoji.ttf"));
    }

    if !crate::win_native::is_font_pending_reboot_delete()
        && crate::win_native::is_system_apple_font_active()
    {
        candidates.push(PathBuf::from(
            r"C:\Windows\Fonts\AppleColorEmoji-Windows.ttf",
        ));
        candidates.push(PathBuf::from(r"C:\Windows\Fonts\AppleColorEmoji.ttf"));
    }

    candidates.into_iter().find(|p| p.is_file())
}

fn read_be_u16(b: &[u8], off: usize) -> Option<u16> {
    b.get(off..off + 2)
        .map(|s| u16::from_be_bytes([s[0], s[1]]))
}

fn read_be_u32(b: &[u8], off: usize) -> Option<u32> {
    b.get(off..off + 4)
        .map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

fn extract_sfnt_table<'a>(font: &'a [u8], tag: &[u8; 4]) -> Option<&'a [u8]> {
    let num_tables = read_be_u16(font, 4)? as usize;
    for i in 0..num_tables {
        let rec = 12 + i * 16;
        if font.get(rec..rec + 4)? == tag {
            let offset = read_be_u32(font, rec + 8)? as usize;
            let length = read_be_u32(font, rec + 12)? as usize;
            return font.get(offset..offset + length);
        }
    }
    None
}

fn parse_gsub_ligatures(font: &[u8]) -> HashMap<Vec<u16>, u16> {
    let mut map = HashMap::new();
    let Some(gsub) = extract_sfnt_table(font, b"GSUB") else {
        return map;
    };
    let Some(ll_off) = read_be_u16(gsub, 8).map(|v| v as usize) else {
        return map;
    };
    let Some(lookup_count) = read_be_u16(gsub, ll_off).map(|v| v as usize) else {
        return map;
    };

    for i in 0..lookup_count {
        let Some(rel_lo) = read_be_u16(gsub, ll_off + 2 + i * 2) else {
            continue;
        };
        let lo = ll_off + rel_lo as usize;
        let Some(ltype) = read_be_u16(gsub, lo) else {
            continue;
        };
        if ltype != 4 && ltype != 7 {
            continue;
        }
        let Some(st_count) = read_be_u16(gsub, lo + 4).map(|v| v as usize) else {
            continue;
        };
        for j in 0..st_count {
            let Some(rel_st) = read_be_u16(gsub, lo + 6 + j * 2) else {
                continue;
            };
            let raw_st = lo + rel_st as usize;
            let st = if ltype == 7 {
                if read_be_u16(gsub, raw_st) != Some(1) {
                    continue;
                }
                if read_be_u16(gsub, raw_st + 2) != Some(4) {
                    continue;
                }
                let Some(ext_off) = read_be_u32(gsub, raw_st + 4).map(|v| v as usize) else {
                    continue;
                };
                raw_st + ext_off
            } else {
                raw_st
            };
            if read_be_u16(gsub, st) != Some(1) {
                continue;
            }
            let Some(cov_rel) = read_be_u16(gsub, st + 2) else {
                continue;
            };
            let cov = st + cov_rel as usize;
            let Some(cfmt) = read_be_u16(gsub, cov) else {
                continue;
            };
            let mut cov_glyphs = Vec::new();
            if cfmt == 1 {
                if let Some(gc) = read_be_u16(gsub, cov + 2).map(|v| v as usize) {
                    for k in 0..gc {
                        if let Some(g) = read_be_u16(gsub, cov + 4 + k * 2) {
                            cov_glyphs.push(g);
                        }
                    }
                }
            } else if cfmt == 2 {
                if let Some(rc) = read_be_u16(gsub, cov + 2).map(|v| v as usize) {
                    for k in 0..rc {
                        if let (Some(sg), Some(eg)) = (
                            read_be_u16(gsub, cov + 4 + k * 6),
                            read_be_u16(gsub, cov + 6 + k * 6),
                        ) {
                            for g in sg..=eg {
                                cov_glyphs.push(g);
                            }
                        }
                    }
                }
            }

            let Some(ls_count) = read_be_u16(gsub, st + 4).map(|v| v as usize) else {
                continue;
            };
            for (idx, &fg) in cov_glyphs.iter().take(ls_count).enumerate() {
                let Some(lset_rel) = read_be_u16(gsub, st + 6 + idx * 2) else {
                    continue;
                };
                let lset = st + lset_rel as usize;
                let Some(lc) = read_be_u16(gsub, lset).map(|v| v as usize) else {
                    continue;
                };
                for m in 0..lc {
                    let Some(lig_rel) = read_be_u16(gsub, lset + 2 + m * 2) else {
                        continue;
                    };
                    let lig = lset + lig_rel as usize;
                    let (Some(lglyph), Some(cc)) = (
                        read_be_u16(gsub, lig),
                        read_be_u16(gsub, lig + 2).map(|v| v as usize),
                    ) else {
                        continue;
                    };
                    if cc == 0 {
                        continue;
                    }
                    let mut comps = Vec::with_capacity(cc);
                    comps.push(fg);
                    let mut ok = true;
                    for c in 0..(cc - 1) {
                        if let Some(cg) = read_be_u16(gsub, lig + 4 + c * 2) {
                            comps.push(cg);
                        } else {
                            ok = false;
                            break;
                        }
                    }
                    if ok {
                        map.entry(comps).or_insert(lglyph);
                    }
                }
            }
        }
    }
    map
}

fn resolve_system_emoji(face: &Face<'_>, ligatures: &HashMap<Vec<u16>, u16>, seq: &str) -> bool {
    let check_seq = |s: &str| -> bool {
        let mut gids = Vec::with_capacity(s.chars().count());
        let mut all_in_cmap = true;
        for ch in s.chars() {
            if let Some(gid) = face.glyph_index(ch).map(|g| g.0).filter(|&g| g != 0) {
                gids.push(gid);
            } else {
                all_in_cmap = false;
                break;
            }
        }
        if all_in_cmap {
            if gids.len() == 1 {
                return true;
            }
            if gids.len() > 1 && ligatures.contains_key(&gids) {
                return true;
            }
        }
        let mut buf = UnicodeBuffer::new();
        buf.push_str(s);
        let output = rustybuzz::shape(face, &[], buf);
        let infos = output.glyph_infos();
        infos.len() == 1 && infos[0].glyph_id != 0
    };

    if check_seq(seq) {
        return true;
    }
    let stripped = seq.replace('\u{FE0F}', "");
    stripped != seq && check_seq(&stripped)
}

fn load_windows_fallback_categories(
    mut raw_categories: Vec<EmojiCategory>,
) -> (Vec<EmojiCategory>, HashSet<String>) {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".to_string());
    let segui_path = PathBuf::from(windir).join("Fonts").join("seguiemj.ttf");
    let mut supported_keys = HashSet::new();

    if let Ok(bytes) = fs::read(&segui_path) {
        if let Some(face) = Face::from_slice(&bytes, 0) {
            let ligatures = parse_gsub_ligatures(&bytes);
            let mut filtered = Vec::with_capacity(raw_categories.len());
            for mut cat in raw_categories.drain(..) {
                let mut valid = Vec::with_capacity(cat.emojis.len());
                for mut item in cat.emojis.drain(..) {
                    if !resolve_system_emoji(&face, &ligatures, &item.e) {
                        continue;
                    }
                    supported_keys.insert(emoji_to_hex_key(&item.e));
                    supported_keys.insert(emoji_to_hex_key(&item.e.replace('\u{FE0F}', "")));
                    item.v.retain(|vs| {
                        let ok = resolve_system_emoji(&face, &ligatures, vs);
                        if ok {
                            supported_keys.insert(emoji_to_hex_key(vs));
                            supported_keys.insert(emoji_to_hex_key(&vs.replace('\u{FE0F}', "")));
                        }
                        ok
                    });
                    if item.s.is_empty() {
                        if let Some(sc) = emojis::get(&item.e).and_then(|em| em.shortcode()) {
                            item.s = sc.to_string();
                        }
                    }
                    valid.push(item);
                }
                cat.emojis = valid;
                filtered.push(cat);
            }
            return (filtered, supported_keys);
        }
    }

    for cat in &mut raw_categories {
        for item in &mut cat.emojis {
            if item.s.is_empty() {
                if let Some(sc) = emojis::get(&item.e).and_then(|em| em.shortcode()) {
                    item.s = sc.to_string();
                }
            }
        }
    }
    (raw_categories, supported_keys)
}

fn find_png_strike<'a>(face: &'a Face<'a>, gid: u16) -> Option<&'a [u8]> {
    if gid == 0 {
        return None;
    }
    for &ppem in STRIKE_PPEMS {
        if let Some(img) = face.glyph_raster_image(GlyphId(gid), ppem) {
            if img.format == RasterImageFormat::PNG && !img.data.is_empty() {
                return Some(img.data);
            }
        }
    }
    None
}

fn resolve_via_gsub(face: &Face<'_>, ligatures: &HashMap<Vec<u16>, u16>, seq: &str) -> Option<u16> {
    let mut gids = Vec::with_capacity(seq.chars().count());
    for ch in seq.chars() {
        let gid = face.glyph_index(ch)?.0;
        gids.push(gid);
    }
    if gids.len() == 1 {
        let gid = gids[0];
        if find_png_strike(face, gid).is_some() {
            return Some(gid);
        }
    } else if gids.len() > 1 {
        if let Some(&lgid) = ligatures.get(&gids) {
            if find_png_strike(face, lgid).is_some() {
                return Some(lgid);
            }
        }
    }
    None
}

fn shape_once(face: &Face<'_>, text: &str) -> Option<u16> {
    let mut buf = UnicodeBuffer::new();
    buf.push_str(text);
    let output = rustybuzz::shape(face, &[], buf);
    let infos = output.glyph_infos();
    if infos.len() == 1 {
        let gid = infos[0].glyph_id as u16;
        if find_png_strike(face, gid).is_some() {
            return Some(gid);
        }
    }
    None
}

fn resolve_emoji_glyph(
    face: &Face<'_>,
    ligatures: &HashMap<Vec<u16>, u16>,
    emoji: &str,
) -> Option<u16> {
    if let Some(gid) = resolve_via_gsub(face, ligatures, emoji) {
        return Some(gid);
    }

    let stripped = emoji.replace('\u{FE0F}', "");
    if stripped != emoji {
        if let Some(gid) = resolve_via_gsub(face, ligatures, &stripped) {
            return Some(gid);
        }
    } else if emoji.chars().count() == 1 {
        let with_vs16 = format!("{}\u{FE0F}", emoji);
        if let Some(gid) = resolve_via_gsub(face, ligatures, &with_vs16) {
            return Some(gid);
        }
    }

    if let Some(gid) = shape_once(face, emoji) {
        return Some(gid);
    }
    if stripped != emoji {
        if let Some(gid) = shape_once(face, &stripped) {
            return Some(gid);
        }
    }

    None
}

fn insert_glyph_keys(map: &mut HashMap<String, u16>, seq: &str, gid: u16) {
    let exact = emoji_to_hex_key(seq);
    map.insert(exact, gid);
    let stripped = seq.replace('\u{FE0F}', "");
    if stripped != seq {
        map.entry(emoji_to_hex_key(&stripped)).or_insert(gid);
    }
}

type PakIndex = (HashMap<String, u16>, HashMap<u16, (u64, u32)>);

fn read_pak_index(pak_path: &std::path::Path, expected_font_len: u64) -> Option<PakIndex> {
    let file = File::open(pak_path).ok()?;
    let mut r = BufReader::new(file);
    let mut magic = [0u8; 4];
    r.read_exact(&mut magic).ok()?;
    if &magic != PAK_MAGIC {
        return None;
    }
    let mut len_buf = [0u8; 8];
    r.read_exact(&mut len_buf).ok()?;
    if u64::from_le_bytes(len_buf) != expected_font_len {
        return None;
    }

    let mut u32_buf = [0u8; 4];
    let mut u16_buf = [0u8; 2];

    r.read_exact(&mut u32_buf).ok()?;
    let key_count = u32::from_le_bytes(u32_buf) as usize;
    let mut glyph_map = HashMap::with_capacity(key_count);
    for _ in 0..key_count {
        r.read_exact(&mut u16_buf).ok()?;
        let klen = u16::from_le_bytes(u16_buf) as usize;
        let mut kb = vec![0u8; klen];
        r.read_exact(&mut kb).ok()?;
        r.read_exact(&mut u16_buf).ok()?;
        let gid = u16::from_le_bytes(u16_buf);
        if let Ok(k) = String::from_utf8(kb) {
            glyph_map.insert(k, gid);
        }
    }

    r.read_exact(&mut u32_buf).ok()?;
    let gid_count = u32::from_le_bytes(u32_buf) as usize;
    let mut gid_offsets = HashMap::with_capacity(gid_count);
    for _ in 0..gid_count {
        r.read_exact(&mut u16_buf).ok()?;
        let gid = u16::from_le_bytes(u16_buf);
        r.read_exact(&mut u32_buf).ok()?;
        let plen = u32::from_le_bytes(u32_buf);
        let pos = r.stream_position().ok()?;
        gid_offsets.insert(gid, (pos, plen));
        r.seek(SeekFrom::Current(plen as i64)).ok()?;
    }

    Some((glyph_map, gid_offsets))
}

fn write_pak_entries(
    pak_path: &std::path::Path,
    font_len: u64,
    glyph_map: &HashMap<String, u16>,
    valid_strikes: &[(u16, &[u8])],
) -> Option<HashMap<u16, (u64, u32)>> {
    let dir = pak_path.parent()?;
    let _ = fs::create_dir_all(dir);
    let tmp_path = pak_path.with_extension("pak.tmp");
    let file = File::create(&tmp_path).ok()?;
    let mut w = BufWriter::new(file);

    w.write_all(PAK_MAGIC).ok()?;
    w.write_all(&font_len.to_le_bytes()).ok()?;

    w.write_all(&(glyph_map.len() as u32).to_le_bytes()).ok()?;
    for (k, &gid) in glyph_map {
        let kb = k.as_bytes();
        w.write_all(&(kb.len() as u16).to_le_bytes()).ok()?;
        w.write_all(kb).ok()?;
        w.write_all(&gid.to_le_bytes()).ok()?;
    }

    w.write_all(&(valid_strikes.len() as u32).to_le_bytes())
        .ok()?;
    let mut gid_offsets = HashMap::with_capacity(valid_strikes.len());
    for &(gid, data) in valid_strikes {
        w.write_all(&gid.to_le_bytes()).ok()?;
        w.write_all(&(data.len() as u32).to_le_bytes()).ok()?;
        let pos = w.stream_position().ok()?;
        w.write_all(data).ok()?;
        gid_offsets.insert(gid, (pos, data.len() as u32));
    }

    w.flush().ok()?;
    drop(w);
    let _ = fs::rename(&tmp_path, pak_path);
    Some(gid_offsets)
}

fn write_pak_file(
    pak_path: &std::path::Path,
    font_len: u64,
    glyph_map: &HashMap<String, u16>,
    face: &Face<'_>,
) -> Option<HashMap<u16, (u64, u32)>> {
    let mut unique_gids: Vec<u16> = glyph_map.values().copied().collect();
    unique_gids.sort_unstable();
    unique_gids.dedup();

    let mut valid_strikes: Vec<(u16, &[u8])> = Vec::with_capacity(unique_gids.len());
    for gid in unique_gids {
        if let Some(data) = find_png_strike(face, gid) {
            valid_strikes.push((gid, data));
        }
    }

    write_pak_entries(pak_path, font_len, glyph_map, &valid_strikes)
}

impl FontEngine {
    pub fn load() -> Self {
        let font_path = discover_font_path();
        let pak_path = data_dir().join("emoji_textures_64_v2.pak");

        let parsed_catalog: CatalogFile =
            serde_json::from_str(EMBEDDED_CATALOG).unwrap_or(CatalogFile {
                categories: Vec::new(),
            });

        let Some(ref fpath) = font_path else {
            let (categories, system_keys) =
                load_windows_fallback_categories(parsed_catalog.categories);
            return Self {
                font_path: None,
                pak_path: None,
                glyph_map: HashMap::new(),
                system_keys,
                gid_offsets: HashMap::new(),
                png_cache: Mutex::new(HashMap::new()),
                categories,
            };
        };

        let font_len = fs::metadata(fpath).map(|m| m.len()).unwrap_or(0);
        let font_path_str = fpath.to_string_lossy().to_string();

        // Fast path: use already-extracted 64px texture pack without reading 256MB TTF into RAM
        if let Some((glyph_map, gid_offsets)) = read_pak_index(&pak_path, font_len) {
            let mut categories = Vec::with_capacity(parsed_catalog.categories.len());
            for mut cat in parsed_catalog.categories {
                let mut valid_items = Vec::with_capacity(cat.emojis.len());
                for mut item in cat.emojis.drain(..) {
                    let exact = emoji_to_hex_key(&item.e);
                    let stripped = emoji_to_hex_key(&item.e.replace('\u{FE0F}', ""));
                    if !glyph_map.contains_key(&exact) && !glyph_map.contains_key(&stripped) {
                        continue;
                    }
                    item.v.retain(|vs| {
                        let ve = emoji_to_hex_key(vs);
                        let vs_s = emoji_to_hex_key(&vs.replace('\u{FE0F}', ""));
                        glyph_map.contains_key(&ve) || glyph_map.contains_key(&vs_s)
                    });
                    if item.s.is_empty() {
                        if let Some(sc) = emojis::get(&item.e).and_then(|em| em.shortcode()) {
                            item.s = sc.to_string();
                        }
                    }
                    valid_items.push(item);
                }
                cat.emojis = valid_items;
                categories.push(cat);
            }

            return Self {
                font_path: Some(font_path_str),
                pak_path: Some(pak_path),
                glyph_map,
                system_keys: HashSet::new(),
                gid_offsets,
                png_cache: Mutex::new(HashMap::new()),
                categories,
            };
        }

        // Cold build path: load TTF temporarily in a scoped block, build 64px .pak, then drop 256MB buffer
        let mut glyph_map: HashMap<String, u16> = HashMap::new();
        let mut gid_offsets: HashMap<u16, (u64, u32)> = HashMap::new();
        let mut categories = Vec::with_capacity(parsed_catalog.categories.len());
        let mut pak_ok = false;

        if let Ok(bytes) = fs::read(fpath) {
            if let Some(face) = Face::from_slice(&bytes, 0) {
                let ligatures = parse_gsub_ligatures(&bytes);
                for mut cat in parsed_catalog.categories {
                    let mut valid_items = Vec::with_capacity(cat.emojis.len());
                    for mut item in cat.emojis.drain(..) {
                        if let Some(gid) = resolve_emoji_glyph(&face, &ligatures, &item.e) {
                            insert_glyph_keys(&mut glyph_map, &item.e, gid);
                        } else {
                            continue;
                        }
                        let mut valid_variants = Vec::with_capacity(item.v.len());
                        for var_seq in item.v.drain(..) {
                            if let Some(gid) = resolve_emoji_glyph(&face, &ligatures, &var_seq) {
                                insert_glyph_keys(&mut glyph_map, &var_seq, gid);
                                valid_variants.push(var_seq);
                            }
                        }
                        item.v = valid_variants;
                        if item.s.is_empty() {
                            if let Some(sc) = emojis::get(&item.e).and_then(|em| em.shortcode()) {
                                item.s = sc.to_string();
                            }
                        }
                        valid_items.push(item);
                    }
                    cat.emojis = valid_items;
                    categories.push(cat);
                }

                if let Some(offsets) = write_pak_file(&pak_path, font_len, &glyph_map, &face) {
                    gid_offsets = offsets;
                    pak_ok = true;
                }
            }
            // `bytes` (256MB) is dropped right here at scope exit
        }

        Self {
            font_path: if pak_ok { Some(font_path_str) } else { None },
            pak_path: if pak_ok { Some(pak_path) } else { None },
            glyph_map,
            system_keys: HashSet::new(),
            gid_offsets,
            png_cache: Mutex::new(HashMap::new()),
            categories,
        }
    }

    pub fn has_hd_font(&self) -> bool {
        self.pak_path.is_some() && !self.glyph_map.is_empty()
    }

    pub fn pak_cache_path() -> PathBuf {
        data_dir().join("emoji_textures_64_v2.pak")
    }

    pub fn local_font_path() -> PathBuf {
        data_dir().join("AppleColorEmoji-Windows.ttf")
    }

    pub fn has_emoji(&self, seq: &str) -> bool {
        let key = emoji_to_hex_key(seq);
        let stripped = emoji_to_hex_key(&seq.replace('\u{FE0F}', ""));
        if !self.has_hd_font() {
            if self.system_keys.is_empty() {
                return true;
            }
            return self.system_keys.contains(&key) || self.system_keys.contains(&stripped);
        }
        self.glyph_map.contains_key(&key) || self.glyph_map.contains_key(&stripped)
    }

    pub fn clear_png_cache(&self) {
        if let Ok(mut cache) = self.png_cache.lock() {
            cache.clear();
            cache.shrink_to_fit();
        }
    }

    pub fn get_png_bytes(&self, hex_key: &str) -> Option<Vec<u8>> {
        let gid = self.glyph_map.get(hex_key).copied().or_else(|| {
            let no_vs16 = hex_key
                .split('-')
                .filter(|&p| p != "fe0f")
                .collect::<Vec<_>>()
                .join("-");
            self.glyph_map.get(&no_vs16).copied()
        })?;

        if let Ok(cache) = self.png_cache.lock() {
            if let Some(bytes) = cache.get(&gid) {
                return Some(bytes.clone());
            }
        }

        let pak = self.pak_path.as_ref()?;
        let &(offset, len) = self.gid_offsets.get(&gid)?;
        let mut file = File::open(pak).ok()?;
        file.seek(SeekFrom::Start(offset)).ok()?;
        let mut buf = vec![0u8; len as usize];
        file.read_exact(&mut buf).ok()?;

        if let Ok(mut cache) = self.png_cache.lock() {
            if cache.len() >= MAX_LRU_ENTRIES {
                cache.clear();
            }
            cache.insert(gid, buf.clone());
        }
        Some(buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_emoji_sequences_to_hex_keys() {
        assert_eq!(emoji_to_hex_key("😀"), "1f600");
        assert_eq!(emoji_to_hex_key("❤️"), "2764-fe0f");
        assert_eq!(emoji_to_hex_key("👋🏽"), "1f44b-1f3fd");
        assert_eq!(emoji_to_hex_key("🏳️‍🌈"), "1f3f3-fe0f-200d-1f308");
    }

    #[test]
    fn parses_gsub_lookup_type4_and_type7_ligatures() {
        // Minimal SFNT container with 1 table: GSUB
        let mut gsub = Vec::new();
        // GSUB header: version(4), scriptList(2), featureList(2), lookupListOffset(2)
        gsub.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        gsub.extend_from_slice(&10u16.to_be_bytes());
        gsub.extend_from_slice(&10u16.to_be_bytes());
        gsub.extend_from_slice(&10u16.to_be_bytes()); // LookupList at offset 10

        // LookupList (offset 10): 1 Lookup (Type 7 wrapping Type 4) at relative offset 4 (abs 14)
        gsub.extend_from_slice(&1u16.to_be_bytes());
        gsub.extend_from_slice(&4u16.to_be_bytes());

        // Lookup (abs 14): ltype=7, flag=0, subTableCount=1, subtable[0]=8 (abs 22)
        gsub.extend_from_slice(&7u16.to_be_bytes());
        gsub.extend_from_slice(&0u16.to_be_bytes());
        gsub.extend_from_slice(&1u16.to_be_bytes());
        gsub.extend_from_slice(&8u16.to_be_bytes());

        // ExtensionSubstFormat1 (abs 22): format=1, extLookupType=4, extOffset=8 (abs 30)
        gsub.extend_from_slice(&1u16.to_be_bytes());
        gsub.extend_from_slice(&4u16.to_be_bytes());
        gsub.extend_from_slice(&8u32.to_be_bytes());

        // LigatureSubstFormat1 (abs 30, 8 bytes): format=1, coverage=8 (abs 38), ligSetCount=1, ligSet[0]=14 (abs 44)
        gsub.extend_from_slice(&1u16.to_be_bytes());
        gsub.extend_from_slice(&8u16.to_be_bytes());
        gsub.extend_from_slice(&1u16.to_be_bytes());
        gsub.extend_from_slice(&14u16.to_be_bytes());

        // CoverageFormat1 (abs 38, 6 bytes): format=1, count=1, glyph[0]=10
        gsub.extend_from_slice(&1u16.to_be_bytes());
        gsub.extend_from_slice(&1u16.to_be_bytes());
        gsub.extend_from_slice(&10u16.to_be_bytes());

        // LigatureSet (abs 44, 4 bytes): ligCount=1, lig[0]=4 (abs 48)
        gsub.extend_from_slice(&1u16.to_be_bytes());
        gsub.extend_from_slice(&4u16.to_be_bytes());

        // Ligature (abs 48): ligGlyph=99, compCount=2, comp[1]=20
        gsub.extend_from_slice(&99u16.to_be_bytes());
        gsub.extend_from_slice(&2u16.to_be_bytes());
        gsub.extend_from_slice(&20u16.to_be_bytes());

        let mut sfnt = Vec::new();
        sfnt.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        sfnt.extend_from_slice(&1u16.to_be_bytes()); // numTables = 1
        sfnt.extend_from_slice(&[0u8; 6]); // searchRange/entrySelector/rangeShift
        sfnt.extend_from_slice(b"GSUB");
        sfnt.extend_from_slice(&0u32.to_be_bytes());
        sfnt.extend_from_slice(&28u32.to_be_bytes()); // table offset = 12 + 16
        sfnt.extend_from_slice(&(gsub.len() as u32).to_be_bytes());
        sfnt.extend_from_slice(&gsub);

        let ligs = parse_gsub_ligatures(&sfnt);
        assert_eq!(ligs.get(&vec![10u16, 20u16]), Some(&99u16));
    }

    #[test]
    fn pak_index_round_trip_and_length_guard() {
        let dir = std::env::temp_dir().join(format!("macmoji_pak_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let pak = dir.join("test_cache.pak");

        let mut glyph_map = HashMap::new();
        glyph_map.insert("1f600".to_string(), 7u16);
        glyph_map.insert("1f44b-1f3fd".to_string(), 12u16);

        let fake_png_a = b"\x89PNG\r\n\x1a\nAAAA".as_slice();
        let fake_png_b = b"\x89PNG\r\n\x1a\nBBBBCC".as_slice();
        let strikes = vec![(7u16, fake_png_a), (12u16, fake_png_b)];

        let written = write_pak_entries(&pak, 123_456, &glyph_map, &strikes).expect("write pak");
        assert_eq!(written.len(), 2);

        // Wrong font length invalidates cached pak
        assert!(read_pak_index(&pak, 999_999).is_none());

        let (read_map, read_offsets) = read_pak_index(&pak, 123_456).expect("read pak");
        assert_eq!(read_map.get("1f600"), Some(&7));
        assert_eq!(read_map.get("1f44b-1f3fd"), Some(&12));

        let &(off, len) = read_offsets.get(&12).unwrap();
        let mut f = File::open(&pak).unwrap();
        f.seek(SeekFrom::Start(off)).unwrap();
        let mut payload = vec![0u8; len as usize];
        f.read_exact(&mut payload).unwrap();
        assert_eq!(payload, fake_png_b);

        let _ = fs::remove_dir_all(&dir);
    }
}
