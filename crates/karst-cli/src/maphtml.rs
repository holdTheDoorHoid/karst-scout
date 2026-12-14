//! A single-file, offline-shareable HTML map of known and suspected cave
//! openings. All data is embedded in the file, so it stays wherever the file
//! is kept; the page only fetches the MapLibre library and public USGS base
//! map tiles. Keep generated maps private: they contain candidate locations.

use std::path::Path;

use anyhow::{Context, Result};
use serde_json::{Value, json};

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
           border-radius: 6px; box-shadow: 0 1px 4px rgba(0,0,0,.3); max-width: 280px; }
  #panel h1 { font-size: 15px; margin: 0 0 6px; }
  #panel label { display: block; margin: 3px 0; }
  .sw { display: inline-block; width: 10px; height: 10px; border-radius: 50%; margin-right: 6px; }
  #panel small { color: #555; }
</style>
</head>
<body>
<div id="map"></div>
<div id="panel">
  <h1>__TITLE__</h1>
  <label><input type="checkbox" id="t-heat" checked> Best chances (heat)</label>
  <label><input type="checkbox" id="t-cand" checked><span class="sw" style="background:#d7301f"></span>Suspected openings</label>
  <label><input type="checkbox" id="t-known" checked><span class="sw" style="background:#2166ac"></span>Known openings</label>
  <label>Minimum score <input type="range" id="minscore" min="0" max="1" step="0.05" value="0.5"> <span id="minv">0.5</span></label>
  <label><input type="radio" name="base" value="topo" checked> Topo <input type="radio" name="base" value="relief"> Shaded relief <input type="radio" name="base" value="imagery"> Imagery</label>
  <small>__NOTE__</small>
</div>
<script>
const known = __KNOWN__;
const cands = __CANDS__;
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
map.on('load', () => {
  map.addSource('cands', { type: 'geojson', data: cands });
  map.addSource('known', { type: 'geojson', data: known });
  map.addLayer({ id: 'heat', type: 'heatmap', source: 'cands', maxzoom: 15, paint: {
    'heatmap-weight': ['interpolate', ['linear'], ['get', 'entrance_score'], 0.3, 0, 1, 1],
    'heatmap-radius': ['interpolate', ['linear'], ['zoom'], 6, 4, 12, 20, 15, 40],
    'heatmap-opacity': ['interpolate', ['linear'], ['zoom'], 12, 0.75, 15, 0.25] } });
  map.addLayer({ id: 'cand', type: 'circle', source: 'cands', minzoom: 11,
    filter: ['>=', ['get', 'entrance_score'], 0.5], paint: {
    'circle-radius': ['interpolate', ['linear'], ['get', 'entrance_score'], 0.5, 3, 1, 8],
    'circle-color': '#d7301f', 'circle-stroke-color': '#fff', 'circle-stroke-width': 1 } });
  map.addLayer({ id: 'known', type: 'circle', source: 'known', paint: {
    'circle-radius': 5, 'circle-color': '#2166ac', 'circle-stroke-color': '#fff', 'circle-stroke-width': 1.5 } });
  const popup = (layer, html) => {
    map.on('click', layer, (e) => new maplibregl.Popup().setLngLat(e.lngLat).setHTML(html(e.features[0].properties)).addTo(map));
    map.on('mouseenter', layer, () => map.getCanvas().style.cursor = 'pointer');
    map.on('mouseleave', layer, () => map.getCanvas().style.cursor = '');
  };
  popup('cand', p => `<b>Suspected opening</b><br>score ${(+p.entrance_score).toFixed(2)}<br>` +
    `top ${(100 * p.tile_share_above).toFixed(2)}% of its area<br>` +
    `nearest known: ${(+p.nearest_known_m).toFixed(0)} m`);
  popup('known', p => `<b>${p.name || 'Known opening'}</b><br>${p.kind || ''}`);
  const vis = (id, on) => map.setLayoutProperty(id, 'visibility', on ? 'visible' : 'none');
  document.getElementById('t-heat').onchange = e => vis('heat', e.target.checked);
  document.getElementById('t-cand').onchange = e => vis('cand', e.target.checked);
  document.getElementById('t-known').onchange = e => vis('known', e.target.checked);
  document.getElementById('minscore').oninput = e => {
    document.getElementById('minv').textContent = e.target.value;
    map.setFilter('cand', ['>=', ['get', 'entrance_score'], +e.target.value]);
  };
  document.querySelectorAll('input[name=base]').forEach(r => r.onchange = () =>
    ['topo', 'relief', 'imagery'].forEach(b => vis(b, b === r.value)));
});
</script>
</body>
</html>
"#;

fn read_fc(path: &Path) -> Result<Vec<Value>> {
    let v: Value = serde_json::from_slice(
        &std::fs::read(path).with_context(|| format!("reading {}", path.display()))?,
    )?;
    Ok(v["features"].as_array().cloned().unwrap_or_default())
}

/// Write the map. `known` and `candidates` are WGS84 GeoJSON point files;
/// candidates carry `entrance_score`, `tile_share_above`, `nearest_known_m`.
pub fn write(known: &[&Path], candidates: &[&Path], title: &str, out: &Path) -> Result<()> {
    let mut k = Vec::new();
    for p in known {
        k.extend(read_fc(p)?);
    }
    let mut c = Vec::new();
    for p in candidates {
        c.extend(read_fc(p)?);
    }
    let (mut lo, mut hi) = ([180f64, 90f64], [-180f64, -90f64]);
    for f in &c {
        let g = &f["geometry"]["coordinates"];
        if let (Some(x), Some(y)) = (g[0].as_f64(), g[1].as_f64()) {
            lo = [lo[0].min(x), lo[1].min(y)];
            hi = [hi[0].max(x), hi[1].max(y)];
        }
    }
    if lo[0] > hi[0] {
        lo = [-125.0, 24.0];
        hi = [-66.0, 50.0];
    }
    // Only keep known openings near the mapped area, to keep the file small.
    let pad = 0.05;
    k.retain(|f| {
        let g = &f["geometry"]["coordinates"];
        match (g[0].as_f64(), g[1].as_f64()) {
            (Some(x), Some(y)) => {
                x >= lo[0] - pad && x <= hi[0] + pad && y >= lo[1] - pad && y <= hi[1] + pad
            }
            _ => false,
        }
    });
    // Escape "</" so embedded names cannot close the script element.
    let fc = |v: Vec<Value>| {
        json!({"type": "FeatureCollection", "features": v})
            .to_string()
            .replace("</", "<\\/")
    };
    let note = format!(
        "{} suspected and {} known openings. Private: contains candidate cave locations.",
        c.len(),
        k.len()
    );
    let html = TEMPLATE
        .replace("__TITLE__", title)
        .replace("__NOTE__", &note)
        .replace("__BOUNDS__", &json!([lo, hi]).to_string())
        .replace("__KNOWN__", &fc(k))
        .replace("__CANDS__", &fc(c));
    std::fs::write(out, html)?;
    Ok(())
}
