//! A single-file HTML map of a region run: a heat layer of the best chances
//! (share of 30 m cells with a high entrance score in each map pixel, shown as
//! a percentile within each run so states scored with different models are
//! comparable), the strongest suspected openings as points, and known
//! openings. Everything is embedded, so the file stays wherever it is kept.
//! Keep it private: it contains candidate cave locations.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

/// One run directory from `region-run`, with a label for the map.
pub struct RunInput {
    pub dir: PathBuf,
    pub label: String,
}

pub struct MapParams {
    /// Web Mercator zoom of the heat image (10 = about 120 m pixels at 37°N).
    pub zoom: u32,
    /// A 30 m cell is "hot" when its best score reaches this.
    pub hot_score: f32,
    /// Candidates kept per run (best first), and their minimum score.
    pub max_cands: usize,
    pub min_cand_score: f64,
    pub title: String,
    pub heat: HeatMode,
    /// Radius (pixels) of the moving window the heat is averaged over.
    pub smooth_px: u32,
}

/// Heat value per pixel: counts summed over a (2r+1)² window, then the
/// chosen ratio.
fn heat_values(
    m: &HashMap<(u32, u32), Px>,
    keys: &[(u32, u32)],
    mode: HeatMode,
    r: u32,
) -> Vec<f64> {
    let r = r as i64;
    keys.iter()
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
            match mode {
                HeatMode::Depressions => d,
                HeatMode::Score => h,
                HeatMode::Product => h * d,
            }
        })
        .collect()
}

const TILE: f64 = 256.0;

fn merc_px(lon: f64, lat: f64, zoom: u32) -> (f64, f64) {
    let n = TILE * (1u64 << zoom) as f64;
    let x = (lon + 180.0) / 360.0 * n;
    let s = lat.to_radians().sin();
    let y = (0.5 - ((1.0 + s) / (1.0 - s)).ln() / (4.0 * std::f64::consts::PI)) * n;
    (x, y)
}

fn px_lonlat(x: f64, y: f64, zoom: u32) -> (f64, f64) {
    let n = TILE * (1u64 << zoom) as f64;
    let lon = x / n * 360.0 - 180.0;
    let lat = (std::f64::consts::PI * (1.0 - 2.0 * y / n))
        .sinh()
        .atan()
        .to_degrees();
    (lon, lat)
}

#[derive(Default, Clone, Copy)]
struct Px {
    n: u32,
    hot: u32,
    /// 30 m bins holding part of a closed depression.
    dep: u32,
}

/// What the heat layer shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum HeatMode {
    /// Density of closed depressions (sinkholes) seen in the LiDAR.
    Depressions,
    /// Share of 30 m cells with a high entrance score.
    Score,
    /// Product of the two.
    Product,
}

fn files_with(dir: &Path, suffix: &str) -> Result<Vec<PathBuf>> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .with_context(|| format!("reading {}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.to_string_lossy().ends_with(suffix))
        .collect();
    v.sort();
    Ok(v)
}

/// Heat pixels of one run: (x, y) -> counts.
fn heat_pixels(dir: &Path, zoom: u32, hot: f32) -> Result<HashMap<(u32, u32), Px>> {
    let mut m: HashMap<(u32, u32), Px> = HashMap::new();
    for f in files_with(dir, ".cells.bin")? {
        let b = std::fs::read(&f)?;
        for rec in b.as_chunks::<16>().0 {
            let g = |k: usize| f32::from_le_bytes(rec[k..k + 4].try_into().unwrap());
            let (lon, lat, s, d) = (g(0) as f64, g(4) as f64, g(8), g(12));
            let (x, y) = merc_px(lon, lat, zoom);
            let e = m.entry((x as u32, y as u32)).or_default();
            e.n += 1;
            if s >= hot {
                e.hot += 1;
            }
            if d > 0.0 {
                e.dep += 1;
            }
        }
    }
    Ok(m)
}

/// Colour ramp for a percentile in [0, 1]: pale yellow to dark red, more
/// opaque as it rises; the lower half is nearly transparent.
pub fn ramp(p: f64) -> [u8; 4] {
    let stops: [(f64, [f64; 4]); 5] = [
        (0.0, [255.0, 255.0, 204.0, 0.0]),
        (0.5, [255.0, 237.0, 160.0, 40.0]),
        (0.8, [254.0, 178.0, 76.0, 120.0]),
        (0.95, [240.0, 59.0, 32.0, 190.0]),
        (1.0, [128.0, 0.0, 38.0, 230.0]),
    ];
    let p = p.clamp(0.0, 1.0);
    for w in stops.windows(2) {
        let ((a, ca), (b, cb)) = (w[0], w[1]);
        if p <= b {
            let t = if b > a { (p - a) / (b - a) } else { 0.0 };
            let mut out = [0u8; 4];
            for k in 0..4 {
                out[k] = (ca[k] + t * (cb[k] - ca[k])).round() as u8;
            }
            return out;
        }
    }
    [128, 0, 38, 230]
}

fn base64(data: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let b = [c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        for k in 0..4 {
            if k <= c.len() {
                s.push(A[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

pub fn png_rgba(w: u32, h: u32, rgba: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::High);
        let mut wr = enc.write_header()?;
        wr.write_image_data(rgba)?;
    }
    Ok(out)
}

/// Percentile rank (0-1) of each value among `values`, ties sharing the mean rank.
pub fn percentiles(values: &[f64]) -> Vec<f64> {
    let mut idx: Vec<usize> = (0..values.len()).collect();
    idx.sort_by(|a, b| values[*a].total_cmp(&values[*b]));
    let mut out = vec![0.0; values.len()];
    let n = values.len().max(1) as f64;
    let mut i = 0;
    while i < idx.len() {
        let mut j = i;
        while j + 1 < idx.len() && values[idx[j + 1]] == values[idx[i]] {
            j += 1;
        }
        let p = ((i + j) as f64 / 2.0 + 0.5) / n;
        for k in &idx[i..=j] {
            out[*k] = p;
        }
        i = j + 1;
    }
    out
}

pub fn write(runs: &[RunInput], known: &[PathBuf], p: &MapParams, out: &Path) -> Result<()> {
    // Heat: per-run percentiles of the hot share, then one RGBA canvas.
    let mut pixels: Vec<((u32, u32), f64)> = Vec::new();
    let mut summary = Vec::new();
    for r in runs {
        let m = heat_pixels(&r.dir, p.zoom, p.hot_score)?;
        let keys: Vec<(u32, u32)> = m.keys().copied().collect();
        let share = heat_values(&m, &keys, p.heat, p.smooth_px);
        let pct = percentiles(&share);
        let cells: u64 = m.values().map(|v| v.n as u64).sum();
        summary.push(json!({"label": r.label, "pixels": keys.len(), "cells_30m": cells}));
        pixels.extend(keys.into_iter().zip(pct));
    }
    if pixels.is_empty() {
        bail!("no scored cells found");
    }
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for ((x, y), _) in &pixels {
        x0 = x0.min(*x);
        y0 = y0.min(*y);
        x1 = x1.max(*x);
        y1 = y1.max(*y);
    }
    let (w, h) = ((x1 - x0 + 1) as usize, (y1 - y0 + 1) as usize);
    let mut canvas = vec![0u8; w * h * 4];
    for ((x, y), pc) in &pixels {
        let i = ((y - y0) as usize * w + (x - x0) as usize) * 4;
        // Where runs overlap keep the higher percentile.
        let c = ramp(*pc);
        if c[3] >= canvas[i + 3] {
            canvas[i..i + 4].copy_from_slice(&c);
        }
    }
    // Split into images of at most 4096 px a side (WebGL texture limit).
    let chunk = 4096usize;
    let mut images = Vec::new();
    for cy in (0..h).step_by(chunk) {
        for cx in (0..w).step_by(chunk) {
            let (cw, ch) = (chunk.min(w - cx), chunk.min(h - cy));
            let mut buf = Vec::with_capacity(cw * ch * 4);
            for r in cy..cy + ch {
                buf.extend_from_slice(&canvas[(r * w + cx) * 4..(r * w + cx + cw) * 4]);
            }
            if buf.as_chunks::<4>().0.iter().all(|c| c[3] == 0) {
                continue;
            }
            let png = png_rgba(cw as u32, ch as u32, &buf)?;
            let gx0 = (x0 as usize + cx) as f64;
            let gy0 = (y0 as usize + cy) as f64;
            let (gx1, gy1) = (gx0 + cw as f64, gy0 + ch as f64);
            let nw = px_lonlat(gx0, gy0, p.zoom);
            let se = px_lonlat(gx1, gy1, p.zoom);
            images.push(json!({
                "url": format!("data:image/png;base64,{}", base64(&png)),
                "coordinates": [[nw.0, nw.1], [se.0, nw.1], [se.0, se.1], [nw.0, se.1]],
            }));
        }
    }
    let nw = px_lonlat(x0 as f64, y0 as f64, p.zoom);
    let se = px_lonlat((x1 + 1) as f64, (y1 + 1) as f64, p.zoom);
    let bounds = [[nw.0, se.1], [se.0, nw.1]];

    // Candidates: best per run, with their percentile among that run's candidates.
    let mut cands = Vec::new();
    for r in runs {
        let mut all: Vec<(f64, f64, f64, f64)> = Vec::new();
        for f in files_with(&r.dir, ".cands.geojson")? {
            let v: Value = serde_json::from_slice(&std::fs::read(&f)?)?;
            for c in v["features"].as_array().into_iter().flatten() {
                let g = &c["geometry"]["coordinates"];
                let pr = &c["properties"];
                if let (Some(x), Some(y), Some(s)) =
                    (g[0].as_f64(), g[1].as_f64(), pr["entrance_score"].as_f64())
                {
                    all.push((x, y, s, pr["nearest_known_m"].as_f64().unwrap_or(-1.0)));
                }
            }
        }
        let total = all.len();
        all.sort_by(|a, b| b.2.total_cmp(&a.2));
        for (rank, (x, y, s, d)) in all.into_iter().enumerate() {
            if rank >= p.max_cands || s < p.min_cand_score {
                break;
            }
            cands.push(json!({
                "type": "Feature",
                "geometry": {"type": "Point", "coordinates": [
                    (x * 1e5).round() / 1e5, (y * 1e5).round() / 1e5]},
                "properties": {
                    "s": (s * 100.0).round() / 100.0,
                    "top": ((rank as f64 + 1.0) / total.max(1) as f64 * 1e4).round() / 1e2,
                    "d": d.round(),
                    "r": r.label,
                }
            }));
        }
    }

    // Known openings within the mapped area.
    let mut known_f = Vec::new();
    for k in known {
        let v: Value = serde_json::from_slice(&std::fs::read(k)?)?;
        for f in v["features"].as_array().into_iter().flatten() {
            let g = &f["geometry"]["coordinates"];
            if let (Some(x), Some(y)) = (g[0].as_f64(), g[1].as_f64())
                && x >= bounds[0][0]
                && x <= bounds[1][0]
                && y >= bounds[0][1]
                && y <= bounds[1][1]
            {
                let pr = &f["properties"];
                known_f.push(json!({
                    "type": "Feature",
                    "geometry": {"type": "Point", "coordinates": [x, y]},
                    "properties": {
                        "kind": pr["kind"].as_str().unwrap_or("opening"),
                        "name": pr["name"].as_str().unwrap_or(""),
                    }
                }));
            }
        }
    }

    let fc = |v: Vec<Value>| {
        json!({"type": "FeatureCollection", "features": v})
            .to_string()
            .replace("</", "<\\/")
    };
    let n_c = cands.len();
    let n_k = known_f.len();
    let html = TEMPLATE
        .replace("__TITLE__", &p.title)
        .replace(
            "__NOTE__",
            &format!(
                "{n_c} strongest suspected openings, {n_k} known openings. Private: contains candidate cave locations."
            ),
        )
        .replace("__BOUNDS__", &json!(bounds).to_string())
        .replace("__IMAGES__", &Value::Array(images).to_string())
        .replace("__KNOWN__", &fc(known_f))
        .replace("__CANDS__", &fc(cands));
    std::fs::write(out, html)?;
    eprintln!(
        "{} ({} x {} heat px at z{}), {} candidates, {} known -> {}",
        serde_json::to_string(&summary)?,
        w,
        h,
        p.zoom,
        n_c,
        n_k,
        out.display()
    );
    Ok(())
}

const TEMPLATE: &str = r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>__TITLE__</title>
<link href="https://unpkg.com/maplibre-gl@4.7.1/dist/maplibre-gl.css" rel="stylesheet">
<script src="https://unpkg.com/maplibre-gl@4.7.1/dist/maplibre-gl.js"></script>
<style>
  html, body, #map { margin: 0; height: 100%; font: 14px/1.4 system-ui, sans-serif; }
  #panel { position: absolute; top: 10px; left: 10px; background: #fff; padding: 10px 12px;
           border-radius: 6px; box-shadow: 0 1px 4px rgba(0,0,0,.3); max-width: 300px; }
  #panel h1 { font-size: 15px; margin: 0 0 6px; }
  #panel label { display: block; margin: 3px 0; }
  .sw { display: inline-block; width: 10px; height: 10px; border-radius: 50%; margin-right: 6px; }
  .ramp { height: 8px; margin: 2px 0 0; background: linear-gradient(90deg, rgba(255,237,160,.3), #feb24c, #f03b20, #800026); }
  #panel small { color: #555; display: block; margin-top: 6px; }
</style>
</head>
<body>
<div id="map"></div>
<div id="panel">
  <h1>__TITLE__</h1>
  <label><input type="checkbox" id="t-heat" checked> Best chances (heat)</label>
  <div class="ramp"></div><small style="margin-top:0">lower &#8594; higher, ranked within each state</small>
  <label><input type="checkbox" id="t-cand" checked><span class="sw" style="background:#d7301f"></span>Suspected openings (zoom in)</label>
  <label><input type="checkbox" id="t-known" checked><span class="sw" style="background:#2166ac"></span>Known openings</label>
  <label>Minimum score <input type="range" id="minscore" min="0.5" max="1" step="0.01" value="0.8"> <span id="minv">0.80</span></label>
  <label><input type="radio" name="base" value="topo" checked> Topo <input type="radio" name="base" value="relief"> Shaded relief <input type="radio" name="base" value="imagery"> Imagery</label>
  <small>__NOTE__</small>
</div>
<script>
const known = __KNOWN__;
const cands = __CANDS__;
const images = __IMAGES__;
const usgs = (svc) => `https://basemap.nationalmap.gov/arcgis/rest/services/${svc}/MapServer/tile/{z}/{y}/{x}`;
const map = new maplibregl.Map({
  container: 'map',
  style: { version: 8, sources: {
      topo: { type: 'raster', tiles: [usgs('USGSTopo')], tileSize: 256, maxzoom: 16, attribution: 'USGS The National Map' },
      relief: { type: 'raster', tiles: [usgs('USGSShadedReliefOnly')], tileSize: 256, maxzoom: 16, attribution: 'USGS The National Map' },
      imagery: { type: 'raster', tiles: [usgs('USGSImageryOnly')], tileSize: 256, maxzoom: 16, attribution: 'USGS The National Map' } },
    layers: [
      { id: 'topo', type: 'raster', source: 'topo' },
      { id: 'relief', type: 'raster', source: 'relief', layout: { visibility: 'none' } },
      { id: 'imagery', type: 'raster', source: 'imagery', layout: { visibility: 'none' } } ] },
  bounds: __BOUNDS__, fitBoundsOptions: { padding: 40 }
});
map.addControl(new maplibregl.NavigationControl());
map.addControl(new maplibregl.ScaleControl({ unit: 'imperial' }));
const heatIds = [];
map.on('load', () => {
  images.forEach((im, i) => {
    map.addSource('heat' + i, { type: 'image', url: im.url, coordinates: im.coordinates });
    map.addLayer({ id: 'heat' + i, type: 'raster', source: 'heat' + i,
      paint: { 'raster-opacity': ['interpolate', ['linear'], ['zoom'], 12, 0.85, 15, 0.35], 'raster-resampling': 'nearest' } });
    heatIds.push('heat' + i);
  });
  map.addSource('cands', { type: 'geojson', data: cands });
  map.addSource('known', { type: 'geojson', data: known });
  const minS = () => +document.getElementById('minscore').value;
  map.addLayer({ id: 'cand', type: 'circle', source: 'cands', minzoom: 11,
    filter: ['>=', ['get', 's'], minS()], paint: {
    'circle-radius': ['interpolate', ['linear'], ['zoom'], 11, 2.5, 16, 7],
    'circle-color': '#d7301f', 'circle-stroke-color': '#fff', 'circle-stroke-width': 1 } });
  map.addLayer({ id: 'known', type: 'circle', source: 'known', paint: {
    'circle-radius': ['interpolate', ['linear'], ['zoom'], 6, 2.5, 14, 6],
    'circle-color': '#2166ac', 'circle-stroke-color': '#fff', 'circle-stroke-width': 1.2 } });
  const popup = (layer, html) => {
    map.on('click', layer, (e) => new maplibregl.Popup().setLngLat(e.lngLat).setHTML(html(e.features[0].properties, e.lngLat)).addTo(map));
    map.on('mouseenter', layer, () => map.getCanvas().style.cursor = 'pointer');
    map.on('mouseleave', layer, () => map.getCanvas().style.cursor = '');
  };
  popup('cand', (p, ll) => `<b>Suspected opening</b> (${p.r})<br>score ${(+p.s).toFixed(2)}, top ${p.top}% of candidates<br>` +
    `nearest known opening: ${p.d >= 0 ? (+p.d).toFixed(0) + ' m' : 'none'}<br>${ll.lat.toFixed(5)}, ${ll.lng.toFixed(5)}`);
  popup('known', p => `<b>${p.name || 'Known opening'}</b><br>${p.kind || ''}`);
  const vis = (id, on) => map.setLayoutProperty(id, 'visibility', on ? 'visible' : 'none');
  document.getElementById('t-heat').onchange = e => heatIds.forEach(id => vis(id, e.target.checked));
  document.getElementById('t-cand').onchange = e => vis('cand', e.target.checked);
  document.getElementById('t-known').onchange = e => vis('known', e.target.checked);
  document.getElementById('minscore').oninput = e => {
    document.getElementById('minv').textContent = (+e.target.value).toFixed(2);
    map.setFilter('cand', ['>=', ['get', 's'], +e.target.value]);
  };
  document.querySelectorAll('input[name=base]').forEach(r => r.onchange = () =>
    ['topo', 'relief', 'imagery'].forEach(b => vis(b, b === r.value)));
});
</script>
</body>
</html>
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mercator_round_trip() {
        let (x, y) = merc_px(-86.1, 37.2, 10);
        let (lon, lat) = px_lonlat(x, y, 10);
        assert!((lon + 86.1).abs() < 1e-9 && (lat - 37.2).abs() < 1e-9);
    }

    #[test]
    fn base64_matches_known() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
    }

    #[test]
    fn percentiles_share_ties() {
        let p = percentiles(&[1.0, 2.0, 2.0, 3.0]);
        assert_eq!(p, vec![0.125, 0.5, 0.5, 0.875]);
    }
}
