//! Region runs: score every LiDAR cell of a large area with the cave entrance
//! model, in resumable jobs that download their DEM tiles, score them and
//! delete them again, so a state fits on a small disk.
//!
//! A job is a group of DEM tiles (for KyFromAbove a block of tiles, for 3DEP
//! one 10 km tile). Each job is mosaicked, downsampled and cut into windows
//! with an overlap margin so window edges do not degrade the features. For
//! each job the run keeps:
//!
//! * `<id>.cells.bin`: per `bin_m` square, little-endian f32 lon, f32 lat,
//!   the best score, and the share of scored cells inside a closed
//!   depression at least `depression_m` deep (a karst-intensity measure
//!   from the same LiDAR), for the heat map;
//! * `<id>.cands.geojson`: local maxima at least `min_sep_m` apart with a
//!   score of at least `min_score`, at most `cands_per_km2` per km²;
//! * `<id>.done.json`: run statistics, written last, so a job with this file
//!   is complete and is skipped when the run is restarted.

use std::collections::HashMap;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context as _, Result, bail};
use karst_core::crs::Converter;
use karst_core::entrance;
use karst_core::geology::{ValuedPolygon, rasterise};
use karst_core::model::Model;
use karst_core::pipeline::load_dem;
use karst_core::raster::{GeoRef, GeoTransform, Raster};
use serde_json::{Value, json};

use crate::entrances::{PointContext, Tile, load_context_epsg};
use crate::fetch::{download_url, gpkg_envelope, to_web_mercator};

/// A unit of work: an id and the DEM tile URLs it mosaics.
#[derive(Clone, Debug)]
pub struct Job {
    pub id: String,
    pub urls: Vec<String>,
}

/// Jobs file: one job per line, `id<TAB>url<TAB>url...`.
pub fn read_jobs(path: &Path) -> Result<Vec<Job>> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    Ok(text
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| {
            let mut it = l.split('\t');
            Job {
                id: it.next().unwrap_or_default().to_string(),
                urls: it.map(|s| s.to_string()).collect(),
            }
        })
        .collect())
}

pub fn write_jobs(path: &Path, jobs: &[Job]) -> Result<()> {
    let mut f = BufWriter::new(std::fs::File::create(path)?);
    for j in jobs {
        writeln!(f, "{}\t{}", j.id, j.urls.join("\t"))?;
    }
    f.flush()?;
    Ok(())
}

/// Karst-rock mask on a Web Mercator grid, with each cell's distance (in
/// cells) to the nearest karst cell, so tiles near karst can be kept too.
pub struct Mask {
    gt: GeoTransform,
    width: usize,
    height: usize,
    dist: Vec<f32>,
}

impl Mask {
    /// Polygons from a WGS84 GeoJSON whose `field` is one of `values` (case
    /// insensitive) are karst.
    pub fn from_geojson(path: &Path, field: &str, values: &[String], cell_m: f64) -> Result<Mask> {
        let v: Value = serde_json::from_slice(&std::fs::read(path)?)?;
        let wanted: Vec<String> = values.iter().map(|s| s.trim().to_lowercase()).collect();
        let mut polys = Vec::new();
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for f in v["features"].as_array().context("no features")? {
            let val = match &f["properties"][field] {
                Value::String(s) => s.trim().to_lowercase(),
                other => other.to_string(),
            };
            if !wanted.contains(&val) {
                continue;
            }
            let g = &f["geometry"];
            let parts: Vec<&Value> = match g["type"].as_str() {
                Some("Polygon") => vec![&g["coordinates"]],
                Some("MultiPolygon") => g["coordinates"].as_array().into_iter().flatten().collect(),
                _ => continue,
            };
            for part in parts {
                let rings: Vec<Vec<(f64, f64)>> = part
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|r| {
                        r.as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|p| Some(to_web_mercator(p[0].as_f64()?, p[1].as_f64()?)))
                            .collect()
                    })
                    .collect();
                for &(x, y) in rings.iter().flatten() {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
                polys.push(ValuedPolygon { rings, value: 1.0 });
            }
        }
        if polys.is_empty() {
            bail!("no polygons with {field} in {values:?}");
        }
        let pad = 50_000.0;
        let gt = GeoTransform {
            origin_x: x0 - pad,
            origin_y: y1 + pad,
            cell_x: cell_m,
            cell_y: cell_m,
        };
        let width = ((x1 - x0 + 2.0 * pad) / cell_m).ceil() as usize;
        let height = ((y1 - y0 + 2.0 * pad) / cell_m).ceil() as usize;
        let grid = Raster {
            width,
            height,
            data: Vec::new(),
            gt,
            georef: GeoRef {
                xy_unit_m: 1.0,
                ..Default::default()
            },
            nodata: None,
        };
        let r = rasterise(&polys, &grid);
        let karst: Vec<bool> = r.iter().map(|v| *v == 1.0).collect();
        let dist = entrance::distance_to(&karst, width, height);
        Ok(Mask {
            gt,
            width,
            height,
            dist,
        })
    }

    /// Whether a Web Mercator envelope `[minx, maxx, miny, maxy]` lies within
    /// `buffer_m` (ground metres) of karst.
    pub fn near(&self, env: [f64; 4], buffer_m: f64) -> bool {
        let lat = (2.0 * ((env[2] + env[3]) / 2.0 / 6_378_137.0).exp().atan()
            - std::f64::consts::FRAC_PI_2)
            .to_degrees();
        let buf = (buffer_m / lat.to_radians().cos() / self.gt.cell_x) as f32;
        let (c0, r1) = self.gt.to_cell(env[0], env[2]);
        let (c1, r0) = self.gt.to_cell(env[1], env[3]);
        let clamp = |v: f64, n: usize| (v.floor().max(0.0) as usize).min(n.saturating_sub(1));
        let (c0, c1) = (clamp(c0, self.width), clamp(c1, self.width));
        let (r0, r1) = (clamp(r0, self.height), clamp(r1, self.height));
        (r0..=r1).any(|r| (c0..=c1).any(|c| self.dist[r * self.width + c] <= buf))
    }
}

/// `NxxxEyyy` tile numbers.
fn ky_tile_numbers(name: &str) -> Option<(u32, u32)> {
    let n = name.strip_prefix('N')?;
    let e = n.find('E')?;
    Some((n[..e].parse().ok()?, n[e + 1..e + 4].parse().ok()?))
}

/// Jobs for KyFromAbove: tiles from the tile-grid GeoPackage near karst,
/// grouped into `block` x `block` tile blocks.
pub fn plan_ky(grid: &Path, mask: Option<&Mask>, buffer_m: f64, block: u32) -> Result<Vec<Job>> {
    let conn = rusqlite::Connection::open(grid)?;
    let table: String =
        conn.query_row("select table_name from gpkg_contents limit 1", [], |r| {
            r.get(0)
        })?;
    let mut stmt = conn.prepare(&format!("select tilename, aws_url, geom from \"{table}\""))?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, Vec<u8>>(2)?,
        ))
    })?;
    let mut blocks: std::collections::BTreeMap<(u32, u32), Vec<String>> = Default::default();
    let (mut total, mut kept) = (0usize, 0usize);
    for row in rows {
        let (name, url, geom) = row?;
        total += 1;
        let Some(env) = gpkg_envelope(&geom) else {
            continue;
        };
        if let Some(m) = mask
            && !m.near(env, buffer_m)
        {
            continue;
        }
        let Some((n, e)) = ky_tile_numbers(&name) else {
            continue;
        };
        kept += 1;
        blocks
            .entry((n / block * block, e / block * block))
            .or_default()
            .push(url);
    }
    eprintln!("{kept} of {total} tiles near karst, {} jobs", blocks.len());
    Ok(blocks
        .into_iter()
        .map(|((n, e), mut urls)| {
            urls.sort();
            Job {
                id: format!("ky_N{n:03}E{e:03}"),
                urls,
            }
        })
        .collect())
}

/// Jobs for USGS 3DEP 1 m: one job per 10 km tile (newest project wins),
/// skipping tiles entirely west of `west_limit_lon` (e.g. a coastal plain
/// without carbonate rock). Tile EPSG codes are read from the files once and
/// cached in `epsg_cache` (CSV key,epsg).
pub fn plan_3dep(
    index_csv: &Path,
    epsg_cache: &Path,
    mask: Option<&Mask>,
    buffer_m: f64,
    west_limit_lon: Option<f64>,
) -> Result<Vec<Job>> {
    use crate::usgs3dep;
    let idx = usgs3dep::index(&[], index_csv)?;
    let mut cache: HashMap<String, u32> = HashMap::new();
    if epsg_cache.exists() {
        for l in std::fs::read_to_string(epsg_cache)?.lines() {
            if let Some((k, e)) = l.split_once(',')
                && let Ok(e) = e.parse()
            {
                cache.insert(k.to_string(), e);
            }
        }
    }
    let todo: Vec<&usgs3dep::TileKey> =
        idx.iter().filter(|t| !cache.contains_key(&t.key)).collect();
    if !todo.is_empty() {
        eprintln!("reading EPSG of {} tiles", todo.len());
        use rayon::prelude::*;
        let got: Vec<(String, Option<u32>)> = todo
            .par_iter()
            .with_max_len(1)
            .map(|t| (t.key.clone(), usgs3dep::remote_epsg(&t.key).ok()))
            .collect();
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(epsg_cache)?;
        for (k, e) in got {
            match e {
                Some(e) => {
                    writeln!(f, "{k},{e}")?;
                    cache.insert(k, e);
                }
                None => eprintln!("no EPSG for {k}"),
            }
        }
    }
    let mut best: std::collections::BTreeMap<(u32, u32, u32), &usgs3dep::TileKey> =
        Default::default();
    for t in &idx {
        let Some(&epsg) = cache.get(&t.key) else {
            continue;
        };
        let e = best.entry((epsg, t.x, t.y)).or_insert(t);
        if usgs3dep::project_year(&t.project) > usgs3dep::project_year(&e.project) {
            *e = t;
        }
    }
    let mut convs: HashMap<u32, Converter> = HashMap::new();
    let mut jobs = Vec::new();
    for ((epsg, x, y), t) in best {
        if let std::collections::hash_map::Entry::Vacant(e) = convs.entry(epsg) {
            e.insert(Converter::from_epsg(epsg)?);
        }
        let conv = &convs[&epsg];
        let (w, n) = (x as f64 * 10_000.0, y as f64 * 10_000.0);
        let mut env = [f64::MAX, f64::MIN, f64::MAX, f64::MIN];
        let mut lon_max = f64::MIN;
        for (e, nn) in [
            (w, n),
            (w + 10_000.0, n),
            (w, n - 10_000.0),
            (w + 10_000.0, n - 10_000.0),
        ] {
            let (lon, lat) = conv.to_lonlat(e, nn)?;
            lon_max = lon_max.max(lon);
            let (mx, my) = to_web_mercator(lon, lat);
            env = [
                env[0].min(mx),
                env[1].max(mx),
                env[2].min(my),
                env[3].max(my),
            ];
        }
        if west_limit_lon.is_some_and(|l| lon_max < l) {
            continue;
        }
        if let Some(m) = mask
            && !m.near(env, buffer_m)
        {
            continue;
        }
        jobs.push(Job {
            id: format!("3dep_{epsg}_x{x}y{y}"),
            urls: vec![format!("https://prd-tnm.s3.amazonaws.com/{}", t.key)],
        });
    }
    eprintln!("{} 3DEP tiles -> {} jobs", idx.len(), jobs.len());
    Ok(jobs)
}

/// Where context points come from (openings always; sinkholes and springs
/// only for models trained with them).
pub struct ContextSource {
    pub openings: PathBuf,
    pub sinkholes: Option<PathBuf>,
    pub springs: Option<PathBuf>,
}

pub struct RunParams {
    pub work: PathBuf,
    pub out: PathBuf,
    pub factor: usize,
    pub window: usize,
    pub margin: usize,
    pub stride: usize,
    pub bin_m: f64,
    pub min_sep_m: f64,
    pub min_score: f64,
    pub cands_per_km2: f64,
    pub depression_m: f32,
}

struct Candidate {
    lon: f64,
    lat: f64,
    score: f64,
    nearest_known_m: f64,
}

/// Run jobs `shard.0`, `shard.0 + shard.1`, ... skipping finished ones.
pub fn run(
    jobs: &[Job],
    shard: (usize, usize),
    model: &Model,
    src: &ContextSource,
    p: &RunParams,
) -> Result<()> {
    std::fs::create_dir_all(&p.out)?;
    std::fs::create_dir_all(&p.work)?;
    let mut contexts: HashMap<u32, PointContext> = HashMap::new();
    let mine: Vec<&Job> = jobs
        .iter()
        .enumerate()
        .filter(|(i, _)| i % shard.1 == shard.0)
        .map(|(_, j)| j)
        .collect();
    let todo: Vec<&&Job> = mine
        .iter()
        .filter(|j| !p.out.join(format!("{}.done.json", j.id)).exists())
        .collect();
    eprintln!(
        "shard {}/{}: {} jobs, {} to do",
        shard.0,
        shard.1,
        mine.len(),
        todo.len()
    );
    for (k, job) in todo.iter().enumerate() {
        // Another machine may share the output folder (or its done markers are
        // copied in while this runs): skip jobs finished since we started.
        if p.out.join(format!("{}.done.json", job.id)).exists() {
            eprintln!(
                "[{}/{}] {}: already done, skipped",
                k + 1,
                todo.len(),
                job.id
            );
            continue;
        }
        let t0 = Instant::now();
        match run_job(job, model, src, &mut contexts, p) {
            Ok(stats) => eprintln!(
                "[{}/{}] {}: {} tiles, {} cells, {} candidates, {:.0} s",
                k + 1,
                todo.len(),
                job.id,
                stats["tiles"],
                stats["bins"],
                stats["candidates"],
                t0.elapsed().as_secs_f64()
            ),
            Err(e) => eprintln!("[{}/{}] {} failed: {e:#}", k + 1, todo.len(), job.id),
        }
        let _ = std::fs::remove_dir_all(p.work.join(&job.id));
    }
    Ok(())
}

fn run_job(
    job: &Job,
    model: &Model,
    src: &ContextSource,
    contexts: &mut HashMap<u32, PointContext>,
    p: &RunParams,
) -> Result<Value> {
    let t0 = Instant::now();
    let dir = p.work.join(&job.id);
    std::fs::create_dir_all(&dir)?;
    let mut paths = Vec::new();
    let mut missing = 0;
    for url in &job.urls {
        let name = url.rsplit('/').next().unwrap_or("tile.tif");
        let dest = dir.join(name);
        if !dest.exists()
            && let Err(e) = download_url(url, &dest)
        {
            if format!("{e:#}").contains("404") {
                missing += 1;
                continue;
            }
            return Err(e);
        }
        paths.push(dest);
    }
    let t_dl = t0.elapsed().as_secs_f64();
    let done = |stats: Value| -> Result<Value> {
        std::fs::write(
            p.out.join(format!("{}.done.json", job.id)),
            serde_json::to_vec(&stats)?,
        )?;
        Ok(stats)
    };
    if paths.is_empty() {
        return done(json!({"tiles": 0, "missing": missing, "bins": 0, "candidates": 0}));
    }
    let dem = load_dem(&paths, None, None)?;
    std::fs::remove_dir_all(&dir)?;
    let ds = entrance::downsample(&dem, p.factor);
    drop(dem);
    let epsg = ds.georef.epsg.context("DEM has no EPSG code")?;
    let unit = ds.georef.xy_unit_m;
    let conv = Converter::from_epsg(epsg)?;
    if let std::collections::hash_map::Entry::Vacant(e) = contexts.entry(epsg) {
        let ctx = load_context_epsg(
            epsg,
            unit,
            &src.openings,
            src.sinkholes.as_deref(),
            src.springs.as_deref(),
        )?;
        e.insert(ctx);
    }
    let ctx = &contexts[&epsg];
    let nf = model.feature_names.len();
    let cell_m = ds.cell_size_m();
    let (w, h) = (ds.width, ds.height);
    let fill_layer = entrance::RASTER_FEATURES
        .iter()
        .position(|n| *n == "fill_depth")
        .context("no fill_depth feature")?;
    // Per bin: best score, scored cells, cells in a depression.
    let mut bins: HashMap<(i64, i64), (f32, u32, u32)> = HashMap::new();
    let mut cands: Vec<Candidate> = Vec::new();
    let mut scored = 0usize;
    let (mut t_feat, mut t_pred) = (0f64, 0f64);
    let t_load = t0.elapsed().as_secs_f64() - t_dl;
    for wr in (0..h).step_by(p.window) {
        for wc in (0..w).step_by(p.window) {
            let (c0, r0) = (wc.saturating_sub(p.margin), wr.saturating_sub(p.margin));
            let c1 = (wc + p.window + p.margin).min(w);
            let r1 = (wr + p.window + p.margin).min(h);
            let win = ds.crop(c0, r0, c1 - c0, r1 - r0);
            let finite = win.data.iter().filter(|v| v.is_finite()).count();
            if finite < win.data.len() / 100 {
                continue;
            }
            let ww = win.width;
            let tf = Instant::now();
            let tile = Tile::from_dem(job.id.clone(), win);
            let (cc0, cc1) = (wc - c0, (wc + p.window).min(w) - c0);
            let (cr0, cr1) = (wr - r0, (wr + p.window).min(h) - r0);
            let mut idxs = Vec::new();
            let mut rows = Vec::new();
            for r in (cr0..cr1).step_by(p.stride) {
                for c in (cc0..cc1).step_by(p.stride) {
                    let idx = r * ww + c;
                    if let Some(row) = tile.row(idx, ctx) {
                        rows.push(row.into_iter().take(nf).collect::<Vec<f64>>());
                        idxs.push(idx);
                    }
                }
            }
            t_feat += tf.elapsed().as_secs_f64();
            if rows.is_empty() {
                continue;
            }
            let tp = Instant::now();
            let scores = model.predict_par(&rows)?;
            t_pred += tp.elapsed().as_secs_f64();
            drop(rows);
            scored += scores.len();
            let xy: Vec<[f64; 2]> = idxs.iter().map(|i| tile.xy_m(*i)).collect();
            let fill = &tile.stack.layers[fill_layer];
            for ((q, s), i) in xy.iter().zip(&scores).zip(&idxs) {
                let key = (
                    (q[0] / p.bin_m).floor() as i64,
                    (q[1] / p.bin_m).floor() as i64,
                );
                let e = bins.entry(key).or_insert((0.0, 0, 0));
                e.0 = e.0.max(*s as f32);
                e.1 += 1;
                if fill[*i] >= p.depression_m {
                    e.2 += 1;
                }
            }
            // Local maxima, best first, at least min_sep_m apart.
            let area_km2 = scores.len() as f64 * (p.stride as f64 * cell_m).powi(2) / 1e6;
            let cap = (area_km2 * p.cands_per_km2).ceil() as usize;
            let mut order: Vec<usize> = (0..scores.len())
                .filter(|&k| scores[k] >= p.min_score)
                .collect();
            order.sort_by(|a, b| scores[*b].total_cmp(&scores[*a]));
            let mut taken: HashMap<(i64, i64), Vec<[f64; 2]>> = HashMap::new();
            let mut n = 0;
            for k in order {
                if n >= cap {
                    break;
                }
                let q = xy[k];
                let g = (
                    (q[0] / p.min_sep_m).floor() as i64,
                    (q[1] / p.min_sep_m).floor() as i64,
                );
                let close = (-1..=1).any(|dx| {
                    (-1..=1).any(|dy| {
                        taken.get(&(g.0 + dx, g.1 + dy)).is_some_and(|v| {
                            v.iter()
                                .any(|o| (o[0] - q[0]).hypot(o[1] - q[1]) < p.min_sep_m)
                        })
                    })
                });
                if close {
                    continue;
                }
                taken.entry(g).or_default().push(q);
                let (lon, lat) = conv.to_lonlat(q[0] / unit, q[1] / unit)?;
                cands.push(Candidate {
                    lon,
                    lat,
                    score: scores[k],
                    nearest_known_m: ctx.nearest_opening_m(q),
                });
                n += 1;
            }
        }
    }
    // Bins.
    let mut f = BufWriter::new(std::fs::File::create(
        p.out.join(format!("{}.cells.bin", job.id)),
    )?);
    let mut keys: Vec<_> = bins.into_iter().collect();
    keys.sort_by_key(|(k, _)| *k);
    for ((bx, by), (s, n, dep)) in &keys {
        let (x, y) = ((*bx as f64 + 0.5) * p.bin_m, (*by as f64 + 0.5) * p.bin_m);
        let (lon, lat) = conv.to_lonlat(x / unit, y / unit)?;
        f.write_all(&(lon as f32).to_le_bytes())?;
        f.write_all(&(lat as f32).to_le_bytes())?;
        f.write_all(&s.to_le_bytes())?;
        f.write_all(&(*dep as f32 / (*n).max(1) as f32).to_le_bytes())?;
    }
    f.flush()?;
    // Candidates.
    let feats: Vec<Value> = cands
        .iter()
        .map(|c| {
            json!({
                "type": "Feature",
                "geometry": {"type": "Point", "coordinates": [
                    (c.lon * 1e6).round() / 1e6, (c.lat * 1e6).round() / 1e6]},
                "properties": {
                    "entrance_score": (c.score * 1e4).round() / 1e4,
                    "nearest_known_m": c.nearest_known_m.min(1e6).round(),
                    "job": job.id,
                }
            })
        })
        .collect();
    std::fs::write(
        p.out.join(format!("{}.cands.geojson", job.id)),
        serde_json::to_vec(&json!({"type": "FeatureCollection", "features": feats}))?,
    )?;
    done(json!({
        "tiles": paths.len(),
        "missing": missing,
        "epsg": epsg,
        "scored_cells": scored,
        "bins": keys.len(),
        "candidates": cands.len(),
        "download_s": (t_dl * 10.0).round() / 10.0,
        "load_s": (t_load * 10.0).round() / 10.0,
        "features_s": (t_feat * 10.0).round() / 10.0,
        "predict_s": (t_pred * 10.0).round() / 10.0,
        "total_s": (t0.elapsed().as_secs_f64() * 10.0).round() / 10.0,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_numbers() {
        assert_eq!(ky_tile_numbers("N016E292"), Some((16, 292)));
        assert_eq!(ky_tile_numbers("X"), None);
    }

    #[test]
    fn jobs_round_trip() {
        let dir = std::env::temp_dir().join("karst_jobs_test.tsv");
        let jobs = vec![Job {
            id: "a".into(),
            urls: vec!["u1".into(), "u2".into()],
        }];
        write_jobs(&dir, &jobs).unwrap();
        let back = read_jobs(&dir).unwrap();
        assert_eq!(back[0].id, "a");
        assert_eq!(back[0].urls, vec!["u1", "u2"]);
    }
}
