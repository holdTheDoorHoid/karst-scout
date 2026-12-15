//! One static web site for every region run: a tiled heat layer of the best
//! chances, suspected openings in tiles loaded as the map is zoomed in, the
//! best picks per state, and known openings, with a per-state check of how
//! many known openings the run found again.
//!
//! The site is a folder of plain files (no server code), so it can be served
//! by GitHub Pages or any static server, or opened locally with
//! `python3 -m http.server`. With a password every data file is encrypted
//! (AES-256-GCM, key from PBKDF2-SHA256) and the page decrypts it in the
//! browser, so the folder can sit on a public host without showing the
//! candidate locations.
//!
//! Layout of the output folder:
//! * `index.html`, `meta.json` (encryption parameters, or none);
//! * `heat/<z>/<x>/<y>.png`: 256 px Web Mercator tiles, z `min_zoom`..`heat_zoom`;
//! * `cands/<x>_<y>.bin`: suspected openings in the z`CAND_Z` tile x, y;
//! * `top.bin`: the best picks of every state; `known.json`; `states.json`.
//!
//! A `.bin` file is a list of 10-byte records: u16 x and u16 y inside the
//! tile (0..65535, Web Mercator), u8 state index, u8 percentile within the
//! state (255 = best), u8 model score × 255, u8 spare, u16 distance to the
//! nearest known opening in metres (65535 = farther). `top.bin` uses the
//! whole world as its tile.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use rayon::prelude::*;
use rstar::RTree;
use serde_json::{Value, json};

pub const CAND_Z: u32 = 9;
const TILE: usize = 256;

pub struct StateRun {
    pub label: String,
    pub dirs: Vec<PathBuf>,
    /// Ready-made heat images from a `region-map` HTML, for runs whose
    /// `.cells.bin` grids were not kept.
    pub heat_html: Option<PathBuf>,
}

pub struct Params {
    pub heat_zoom: u32,
    pub min_zoom: u32,
    pub hot_score: f32,
    pub smooth_px: u32,
    pub heat: crate::regionmap::HeatMode,
    /// Keep candidates in this top share of their state (0-1].
    pub keep_top: f64,
    /// Best picks per state.
    pub top_per_state: usize,
    /// A best pick must be at least this far from a known opening.
    pub top_min_known_m: f64,
    /// Best picks of one state are at least about this far apart.
    pub top_spacing_m: f64,
    pub title: String,
    pub password: Option<String>,
}

struct Cand {
    lon: f64,
    lat: f64,
    score: f32,
}

fn walk(dir: &Path, suffix: &str, out: &mut Vec<PathBuf>) -> Result<()> {
    for e in std::fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
        let p = e?.path();
        if p.is_dir() {
            walk(&p, suffix, out)?;
        } else if p.to_string_lossy().ends_with(suffix) {
            out.push(p);
        }
    }
    Ok(())
}

/// Files with this suffix under all dirs, one per file name (the same job
/// run twice gives the same result).
fn unique_files(dirs: &[PathBuf], suffix: &str) -> Result<Vec<PathBuf>> {
    let mut all = Vec::new();
    for d in dirs {
        walk(d, suffix, &mut all)?;
    }
    let mut seen = HashSet::new();
    all.sort();
    Ok(all
        .into_iter()
        .filter(|p| seen.insert(p.file_name().map(|n| n.to_owned())))
        .collect())
}

fn read_cands(files: &[PathBuf]) -> Result<Vec<Cand>> {
    let per: Vec<Vec<Cand>> = files
        .par_iter()
        .map(|f| -> Result<Vec<Cand>> {
            let v: Value = serde_json::from_slice(&std::fs::read(f)?)
                .with_context(|| format!("parsing {}", f.display()))?;
            Ok(v["features"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| {
                    let g = &c["geometry"]["coordinates"];
                    Some(Cand {
                        lon: g[0].as_f64()?,
                        lat: g[1].as_f64()?,
                        score: c["properties"]["entrance_score"].as_f64()? as f32,
                    })
                })
                .collect())
        })
        .collect::<Result<_>>()?;
    // Fill jobs re-score the edge of their base tile: drop near-duplicates
    // (same ~15 m square), keeping the higher score.
    let mut best: HashMap<(i64, i64), Cand> = HashMap::new();
    for c in per.into_iter().flatten() {
        let k = (
            (c.lon * 6000.0).round() as i64,
            (c.lat * 7500.0).round() as i64,
        );
        match best.get(&k) {
            Some(o) if o.score >= c.score => {}
            _ => {
                best.insert(k, c);
            }
        }
    }
    Ok(best.into_values().collect())
}

fn merc(lon: f64, lat: f64) -> (f64, f64) {
    let x = (lon + 180.0) / 360.0;
    let s = lat.to_radians().sin().clamp(-0.9999, 0.9999);
    let y = 0.5 - ((1.0 + s) / (1.0 - s)).ln() / (4.0 * std::f64::consts::PI);
    (x, y)
}

fn unmerc(x: f64, y: f64) -> (f64, f64) {
    let lon = x * 360.0 - 180.0;
    let lat = (std::f64::consts::PI * (1.0 - 2.0 * y))
        .sinh()
        .atan()
        .to_degrees();
    (lon, lat)
}

/// Known openings: (lon, lat, name, kind), merged from several files with
/// points closer than ~30 m taken as one.
fn read_known(files: &[PathBuf]) -> Result<Vec<(f64, f64, String, String)>> {
    let mut out: Vec<(f64, f64, String, String)> = Vec::new();
    let mut seen: HashMap<(i64, i64), usize> = HashMap::new();
    for f in files {
        let v: Value = serde_json::from_slice(&std::fs::read(f)?)
            .with_context(|| format!("parsing {}", f.display()))?;
        for ft in v["features"].as_array().into_iter().flatten() {
            let g = &ft["geometry"]["coordinates"];
            let (Some(x), Some(y)) = (g[0].as_f64(), g[1].as_f64()) else {
                continue;
            };
            let p = &ft["properties"];
            let name = p["name"].as_str().unwrap_or("").to_string();
            let kind = p["kind"].as_str().unwrap_or("cave entrance").to_string();
            let k = ((x * 3000.0).round() as i64, (y * 3700.0).round() as i64);
            if let Some(&i) = seen.get(&k) {
                if out[i].2.is_empty() && !name.is_empty() {
                    out[i].2 = name;
                }
                continue;
            }
            seen.insert(k, out.len());
            out.push((x, y, name, kind));
        }
    }
    Ok(out)
}

/// Local metres (equirectangular around 38°N is not good enough nationwide,
/// so scale x by the point's own latitude).
fn local_m(lon: f64, lat: f64) -> [f64; 3] {
    // Unit sphere x, y, z scaled to metres: chord distance ≈ ground distance
    // for short ranges.
    let r = 6_371_000.0;
    let (lo, la) = (lon.to_radians(), lat.to_radians());
    [
        r * la.cos() * lo.cos(),
        r * la.cos() * lo.sin(),
        r * la.sin(),
    ]
}

// ---------- heat ----------

#[derive(Default, Clone, Copy)]
struct Px {
    n: u32,
    hot: u32,
    dep: u32,
}

/// RGBA heat tiles at `zoom`, keyed by tile x, y.
type Tiles = HashMap<(u32, u32), Vec<u8>>;

fn put_px(tiles: &mut Tiles, gx: u32, gy: u32, c: [u8; 4]) {
    if c[3] == 0 {
        return;
    }
    let t = tiles
        .entry((gx / TILE as u32, gy / TILE as u32))
        .or_insert_with(|| vec![0u8; TILE * TILE * 4]);
    let i = (((gy as usize) % TILE) * TILE + (gx as usize) % TILE) * 4;
    if c[3] >= t[i + 3] {
        t[i..i + 4].copy_from_slice(&c);
    }
}

fn heat_from_cells(files: &[PathBuf], p: &Params, tiles: &mut Tiles) -> Result<u64> {
    let n = (TILE as f64) * (1u64 << p.heat_zoom) as f64;
    let parts: Vec<HashMap<(u32, u32), Px>> = files
        .par_iter()
        .map(|f| -> Result<HashMap<(u32, u32), Px>> {
            let b = std::fs::read(f)?;
            let mut m: HashMap<(u32, u32), Px> = HashMap::new();
            for rec in b.as_chunks::<16>().0 {
                let g = |k: usize| f32::from_le_bytes(rec[k..k + 4].try_into().unwrap());
                let (x, y) = merc(g(0) as f64, g(4) as f64);
                let e = m.entry(((x * n) as u32, (y * n) as u32)).or_default();
                e.n += 1;
                if g(8) >= p.hot_score {
                    e.hot += 1;
                }
                if g(12) > 0.0 {
                    e.dep += 1;
                }
            }
            Ok(m)
        })
        .collect::<Result<_>>()?;
    let mut m: HashMap<(u32, u32), Px> = HashMap::new();
    for part in parts {
        for (k, v) in part {
            let e = m.entry(k).or_default();
            e.n += v.n;
            e.hot += v.hot;
            e.dep += v.dep;
        }
    }
    let cells: u64 = m.values().map(|v| v.n as u64).sum();
    let keys: Vec<(u32, u32)> = m.keys().copied().collect();
    let r = p.smooth_px as i64;
    let vals: Vec<f64> = keys
        .par_iter()
        .map(|&(x, y)| {
            let (mut n, mut hot, mut dep) = (0u64, 0u64, 0u64);
            for dy in -r..=r {
                for dx in -r..=r {
                    let (xx, yy) = (x as i64 + dx, y as i64 + dy);
                    if xx < 0 || yy < 0 {
                        continue;
                    }
                    if let Some(v) = m.get(&(xx as u32, yy as u32)) {
                        n += v.n as u64;
                        hot += v.hot as u64;
                        dep += v.dep as u64;
                    }
                }
            }
            let n = n.max(1) as f64;
            let (h, d) = (hot as f64 / n, dep as f64 / n);
            match p.heat {
                crate::regionmap::HeatMode::Depressions => d,
                crate::regionmap::HeatMode::Score => h,
                crate::regionmap::HeatMode::Product => h * d,
            }
        })
        .collect();
    let pct = crate::regionmap::percentiles(&vals);
    for ((x, y), pc) in keys.into_iter().zip(pct) {
        put_px(tiles, x, y, crate::regionmap::ramp(pc));
    }
    Ok(cells)
}

/// Paste the heat images of a `region-map` HTML (made at the same zoom).
/// Returns the covered area in m².
fn heat_from_html(html: &Path, zoom: u32, tiles: &mut Tiles) -> Result<f64> {
    let mut area = 0.0;
    let px_m = 2.0 * std::f64::consts::PI * 6_378_137.0 / (TILE as f64 * (1u64 << zoom) as f64);
    let s = std::fs::read_to_string(html)?;
    let start = s
        .find("const images = ")
        .context("no heat images in map html")?
        + 15;
    let end = start + s[start..].find(";\n").context("bad images line")?;
    let imgs: Value = serde_json::from_str(&s[start..end])?;
    let n = (TILE as f64) * (1u64 << zoom) as f64;
    for im in imgs.as_array().into_iter().flatten() {
        let url = im["url"].as_str().unwrap_or("");
        let b64 = url.split_once("base64,").map(|x| x.1).unwrap_or("");
        let png_bytes = unbase64(b64);
        let dec = png::Decoder::new(std::io::Cursor::new(png_bytes));
        let mut rd = dec.read_info()?;
        let mut buf = vec![0u8; rd.output_buffer_size().context("png size")?];
        let info = rd.next_frame(&mut buf)?;
        if info.color_type != png::ColorType::Rgba {
            bail!("expected RGBA heat image in {}", html.display());
        }
        let c = &im["coordinates"][0];
        let (x0, y0) = merc(c[0].as_f64().unwrap(), c[1].as_f64().unwrap());
        let (gx0, gy0) = ((x0 * n).round() as u32, (y0 * n).round() as u32);
        for yy in 0..info.height {
            for xx in 0..info.width {
                let i = ((yy * info.width + xx) * 4) as usize;
                let px = [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]];
                if px[3] > 0 {
                    let (_, lat) = unmerc(0.0, (gy0 + yy) as f64 / n);
                    area += (px_m * lat.to_radians().cos()).powi(2);
                }
                put_px(tiles, gx0 + xx, gy0 + yy, px);
            }
        }
    }
    Ok(area)
}

fn unbase64(s: &str) -> Vec<u8> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.bytes() {
        if let Some(v) = val(c) {
            acc = (acc << 6) | v;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push((acc >> bits) as u8);
            }
        }
    }
    out
}

/// One zoom level down: each pixel takes the most opaque of its four children,
/// so small hot spots stay visible when zoomed out.
fn downsample(t: &Tiles) -> Tiles {
    let mut out: Tiles = HashMap::new();
    for (&(tx, ty), buf) in t {
        let o = out
            .entry((tx / 2, ty / 2))
            .or_insert_with(|| vec![0u8; TILE * TILE * 4]);
        let (ox, oy) = ((tx % 2) as usize * TILE / 2, (ty % 2) as usize * TILE / 2);
        for y in 0..TILE / 2 {
            for x in 0..TILE / 2 {
                let mut best = [0u8; 4];
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let i = ((2 * y + dy) * TILE + 2 * x + dx) * 4;
                    if buf[i + 3] > best[3] {
                        best.copy_from_slice(&buf[i..i + 4]);
                    }
                }
                let j = ((oy + y) * TILE + ox + x) * 4;
                if best[3] > o[j + 3] {
                    o[j..j + 4].copy_from_slice(&best);
                }
            }
        }
    }
    out
}

// ---------- encryption ----------

struct Sealer {
    key: Option<aes_gcm::Aes256Gcm>,
}

impl Sealer {
    fn seal(&self, data: Vec<u8>) -> Result<Vec<u8>> {
        use aes_gcm::aead::Aead;
        let Some(k) = &self.key else { return Ok(data) };
        let mut nonce = [0u8; 12];
        getrandom::fill(&mut nonce).map_err(|e| anyhow::anyhow!("random: {e}"))?;
        let ct = k
            .encrypt(aes_gcm::Nonce::from_slice(&nonce), data.as_slice())
            .map_err(|_| anyhow::anyhow!("encrypt failed"))?;
        let mut out = nonce.to_vec();
        out.extend(ct);
        Ok(out)
    }

    fn write(&self, path: &Path, data: Vec<u8>) -> Result<()> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(path, self.seal(data)?)?;
        Ok(())
    }
}

const PBKDF2_ROUNDS: u32 = 250_000;

fn sealer(password: Option<&str>) -> Result<(Sealer, Value)> {
    use aes_gcm::KeyInit;
    let Some(pw) = password else {
        return Ok((Sealer { key: None }, json!({"encrypted": false})));
    };
    let mut salt = [0u8; 16];
    getrandom::fill(&mut salt).map_err(|e| anyhow::anyhow!("random: {e}"))?;
    let mut key = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<sha2::Sha256>(pw.as_bytes(), &salt, PBKDF2_ROUNDS, &mut key);
    let s = Sealer {
        key: Some(aes_gcm::Aes256Gcm::new_from_slice(&key)?),
    };
    // A known plaintext lets the page tell a wrong password at once.
    let check = s.seal(b"karst-scout".to_vec())?;
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    Ok((
        s,
        json!({"encrypted": true, "salt": hex(&salt), "rounds": PBKDF2_ROUNDS, "check": hex(&check)}),
    ))
}

// ---------- site ----------

#[allow(clippy::too_many_arguments)]
fn record(
    x: f64,
    y: f64,
    z: u32,
    tx: u32,
    ty: u32,
    st: u8,
    pct: u8,
    score: f32,
    d: f64,
) -> [u8; 10] {
    let n = (1u64 << z) as f64;
    let fx = ((x * n - tx as f64) * 65535.0).round().clamp(0.0, 65535.0) as u16;
    let fy = ((y * n - ty as f64) * 65535.0).round().clamp(0.0, 65535.0) as u16;
    let mut r = [0u8; 10];
    r[0..2].copy_from_slice(&fx.to_le_bytes());
    r[2..4].copy_from_slice(&fy.to_le_bytes());
    r[4] = st;
    r[5] = pct;
    r[6] = (score.clamp(0.0, 1.0) * 255.0).round() as u8;
    r[8..10].copy_from_slice(&(d.round().clamp(0.0, 65535.0) as u16).to_le_bytes());
    r
}

/// Write the site. `meta` maps a state label to its display name and notes.
pub fn build(
    runs: &[StateRun],
    known_files: &[PathBuf],
    meta: &Value,
    p: &Params,
    out: &Path,
) -> Result<()> {
    if runs.len() > 255 {
        bail!("at most 255 states");
    }
    std::fs::create_dir_all(out)?;
    let (seal, enc_meta) = sealer(p.password.as_deref())?;

    let known = read_known(known_files)?;
    eprintln!("{} known openings", known.len());
    let ktree = RTree::bulk_load(
        known
            .iter()
            .enumerate()
            .map(|(i, k)| rstar::primitives::GeomWithData::new(local_m(k.0, k.1), i))
            .collect(),
    );

    let mut tiles: Tiles = HashMap::new();
    let mut cand_tiles: HashMap<(u32, u32), Vec<u8>> = HashMap::new();
    let mut top = Vec::new();
    let mut states = Vec::new();
    let mut known_used = vec![false; known.len()];

    for (si, r) in runs.iter().enumerate() {
        let t0 = std::time::Instant::now();
        let cells_files = unique_files(&r.dirs, ".cells.bin")?;
        let cand_files = unique_files(&r.dirs, ".cands.geojson")?;
        let (cells, html_area) = if !cells_files.is_empty() {
            (heat_from_cells(&cells_files, p, &mut tiles)?, 0.0)
        } else if let Some(h) = &r.heat_html {
            (0, heat_from_html(h, p.heat_zoom, &mut tiles)?)
        } else {
            (0, 0.0)
        };
        let mut cands = read_cands(&cand_files)?;
        cands.sort_by(|a, b| b.score.total_cmp(&a.score));
        let total = cands.len();
        let keep = ((total as f64) * p.keep_top).ceil() as usize;
        cands.truncate(keep);
        // Distance to the nearest known opening.
        let dist: Vec<f64> = cands
            .par_iter()
            .map(|c| {
                ktree
                    .nearest_neighbor(&local_m(c.lon, c.lat))
                    .map(|n| {
                        let q = local_m(c.lon, c.lat);
                        let g = n.geom();
                        ((q[0] - g[0]).powi(2) + (q[1] - g[1]).powi(2) + (q[2] - g[2]).powi(2))
                            .sqrt()
                    })
                    .unwrap_or(1e9)
            })
            .collect();
        let (mut bx0, mut by0, mut bx1, mut by1) = (180.0f64, 90.0f64, -180.0f64, -90.0f64);
        let mut n_top = 0;
        let mut pick_cells: HashSet<(i64, i64)> = HashSet::new();
        let pick_cell = |lon: f64, lat: f64| {
            let dy = p.top_spacing_m / 110_570.0;
            let dx = p.top_spacing_m / (111_320.0 * lat.to_radians().cos().max(0.1));
            ((lon / dx).floor() as i64, (lat / dy).floor() as i64)
        };
        let cz = (1u64 << CAND_Z) as f64;
        for (rank, (c, d)) in cands.iter().zip(&dist).enumerate() {
            let pctf = 1.0 - rank as f64 / total.max(1) as f64;
            let pct = (pctf * 255.0).round() as u8;
            let (x, y) = merc(c.lon, c.lat);
            let (tx, ty) = ((x * cz) as u32, (y * cz) as u32);
            cand_tiles
                .entry((tx, ty))
                .or_default()
                .extend(record(x, y, CAND_Z, tx, ty, si as u8, pct, c.score, *d));
            if n_top < p.top_per_state && *d >= p.top_min_known_m && {
                // One pick per spacing square and its neighbours.
                let (cx, cy) = pick_cell(c.lon, c.lat);
                let free =
                    (-1..=1).all(|a| (-1..=1).all(|b| !pick_cells.contains(&(cx + a, cy + b))));
                if free {
                    pick_cells.insert((cx, cy));
                }
                free
            } {
                top.extend(record(x, y, 0, 0, 0, si as u8, pct, c.score, *d));
                n_top += 1;
            }
            bx0 = bx0.min(c.lon);
            by0 = by0.min(c.lat);
            bx1 = bx1.max(c.lon);
            by1 = by1.max(c.lat);
        }
        // Check against known openings: those within 1 km of a kept
        // candidate are in the scored area; how many have one within 50 m?
        let ctree = RTree::bulk_load(cands.iter().map(|c| local_m(c.lon, c.lat)).collect());
        let (mut in_area, mut hit50) = (0usize, 0usize);
        for (i, k) in known.iter().enumerate() {
            if k.0 < bx0 - 0.02 || k.0 > bx1 + 0.02 || k.1 < by0 - 0.02 || k.1 > by1 + 0.02 {
                continue;
            }
            let q = local_m(k.0, k.1);
            if let Some(n) = ctree.nearest_neighbor(&q) {
                let d =
                    ((q[0] - n[0]).powi(2) + (q[1] - n[1]).powi(2) + (q[2] - n[2]).powi(2)).sqrt();
                if d <= 1000.0 {
                    in_area += 1;
                    known_used[i] = true;
                    if d <= 50.0 {
                        hit50 += 1;
                    }
                }
            }
        }
        // Chance of a random point in the scored area having a candidate
        // within 50 m: candidates × π·50² / area, area from the 30 m cells
        // (or, without cells, the candidates' bounding box).
        let area_m2 = if cells > 0 {
            cells as f64 * 900.0
        } else if html_area > 0.0 {
            html_area
        } else {
            let w = (bx1 - bx0) * 111_320.0 * ((by0 + by1) / 2.0).to_radians().cos();
            w * (by1 - by0) * 110_570.0
        };
        let chance = (keep as f64 * std::f64::consts::PI * 2500.0 / area_m2.max(1.0)).min(1.0);
        let m = &meta[&r.label];
        states.push(json!({
            "id": r.label,
            "name": m["name"].as_str().unwrap_or(&r.label),
            "kind": m["kind"].as_str().unwrap_or(""),
            "note": m["note"].as_str().unwrap_or(""),
            "bounds": [[bx0, by0], [bx1, by1]],
            "candidates": total,
            "shown": keep,
            "area_km2": (area_m2 / 1e6).round(),
            "known_in_area": in_area,
            "known_hit50": hit50,
            "chance50": (chance * 1000.0).round() / 1000.0,
            "heat": if cells > 0 { "cells" } else if r.heat_html.is_some() { "image" } else { "none" },
        }));
        eprintln!(
            "{}: {} cands ({} kept), {} cells, known {}/{} within 50 m (chance {:.1}%), {:.0?}",
            r.label,
            total,
            keep,
            cells,
            hit50,
            in_area,
            chance * 100.0,
            t0.elapsed()
        );
    }

    // Heat tile pyramid.
    let mut z = p.heat_zoom;
    let mut level = tiles;
    let mut n_heat = 0;
    loop {
        let written: Vec<Result<()>> = level
            .par_iter()
            .map(|(&(x, y), buf)| {
                if buf.as_chunks::<4>().0.iter().all(|c| c[3] == 0) {
                    return Ok(());
                }
                let png = crate::regionmap::png_rgba(TILE as u32, TILE as u32, buf)?;
                seal.write(&out.join(format!("heat/{z}/{x}/{y}.png")), png)
            })
            .collect();
        for w in written {
            w?;
        }
        n_heat += level.len();
        if z == p.min_zoom {
            break;
        }
        level = downsample(&level);
        z -= 1;
    }

    for ((x, y), recs) in &cand_tiles {
        seal.write(&out.join(format!("cands/{x}_{y}.bin")), recs.clone())?;
    }
    seal.write(&out.join("top.bin"), top)?;

    // Known openings: all those in or near a scored area, plus the rest
    // (shown smaller) so the national picture is complete.
    let kf: Vec<Value> = known
        .iter()
        .zip(&known_used)
        .map(|(k, used)| {
            json!([
                (k.0 * 1e5).round() / 1e5,
                (k.1 * 1e5).round() / 1e5,
                k.2,
                k.3,
                if *used { 1 } else { 0 }
            ])
        })
        .collect();
    seal.write(&out.join("known.json"), serde_json::to_vec(&kf)?)?;
    let st = json!({"title": p.title, "cand_z": CAND_Z, "heat_zoom": p.heat_zoom,
        "min_zoom": p.min_zoom, "keep_top": p.keep_top, "states": states,
        "tiles": cand_tiles.keys().map(|(x, y)| format!("{x}_{y}")).collect::<Vec<_>>()});
    seal.write(&out.join("states.json"), serde_json::to_vec(&st)?)?;
    std::fs::write(out.join("meta.json"), serde_json::to_vec(&enc_meta)?)?;
    std::fs::write(out.join("index.html"), INDEX.replace("__TITLE__", &p.title))?;
    eprintln!(
        "site -> {}: {} heat tiles, {} candidate tiles, {} known",
        out.display(),
        n_heat,
        cand_tiles.len(),
        known.len()
    );
    Ok(())
}

const INDEX: &str = include_str!("national_index.html");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merc_round_trip() {
        let (x, y) = merc(-86.1, 37.2);
        let (lon, lat) = unmerc(x, y);
        assert!((lon + 86.1).abs() < 1e-9 && (lat - 37.2).abs() < 1e-9);
    }

    #[test]
    fn base64_round_trip() {
        assert_eq!(unbase64("TWFu"), b"Man");
        assert_eq!(unbase64("TWE="), b"Ma");
    }

    #[test]
    fn record_layout() {
        let (x, y) = merc(-86.0, 37.0);
        let n = 512.0;
        let (tx, ty) = ((x * n) as u32, (y * n) as u32);
        let r = record(x, y, 9, tx, ty, 3, 200, 0.5, 1234.0);
        let fx = u16::from_le_bytes([r[0], r[1]]) as f64 / 65535.0;
        let fy = u16::from_le_bytes([r[2], r[3]]) as f64 / 65535.0;
        let (lon, lat) = unmerc((tx as f64 + fx) / n, (ty as f64 + fy) / n);
        assert!((lon + 86.0).abs() < 1e-4 && (lat - 37.0).abs() < 1e-4);
        assert_eq!((r[4], r[5], r[6]), (3, 200, 128));
        assert_eq!(u16::from_le_bytes([r[8], r[9]]), 1234);
    }

    #[test]
    fn encryption_round_trip() {
        use aes_gcm::aead::Aead;
        let (s, _) = sealer(Some("pw")).unwrap();
        let c = s.seal(b"hello".to_vec()).unwrap();
        let k = s.key.as_ref().unwrap();
        let p = k
            .decrypt(aes_gcm::Nonce::from_slice(&c[..12]), &c[12..])
            .unwrap();
        assert_eq!(p, b"hello");
    }
}
