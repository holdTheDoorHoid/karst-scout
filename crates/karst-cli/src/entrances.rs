//! Cave entrance model: per-cell training samples and spatial cross-validation
//! scored as a ranking of whole LiDAR tiles.
//!
//! Known openings (cave entrances, swallets, karst windows) are points with a
//! few metres of position error. Training uses presence-background sampling,
//! as in species distribution modelling: cells within `pos_radius_m` of an
//! opening are presences, random cells on the same tiles (away from any
//! opening) are background. Taking background from the tiles that hold known
//! openings is the "target-group background" correction for survey bias
//! (Phillips et al. 2009).
//!
//! Evaluation asks the question a caver would: if you walk the tile from the
//! highest score down, how much of it do you cover before reaching the known
//! opening? Each held-out tile is scored on a grid; an opening's score is the
//! best score within `radius_m`, and its rank is the share of the tile whose
//! own best-within-radius score is higher.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, anyhow, bail};
use karst_core::crs::Converter;
use karst_core::entrance::{self, FeatureStack, RASTER_FEATURES};
use karst_core::fill::priority_flood_fill;
use karst_core::model::{Example, Model};
use karst_core::pipeline::load_dem;
use karst_core::raster::Raster;
use rayon::prelude::*;
use rstar::RTree;
use rstar::primitives::GeomWithData;
use serde::Serialize;
use serde_json::Value;

/// Context features computed from public point layers.
pub const CONTEXT_FEATURES: [&str; 3] = ["dist_sinkhole", "sinkholes_500", "dist_spring"];

/// An opening: position in lon/lat and its kind.
#[derive(Clone)]
pub struct Opening {
    pub lon: f64,
    pub lat: f64,
    pub kind: u8,
}

/// 1 cave entrance, 2 swallet, 3 karst window, 0 other.
pub fn kind_code(s: &str) -> u8 {
    let s = s.to_ascii_lowercase();
    if s.contains("cave") {
        1
    } else if s.contains("swallet") {
        2
    } else if s.contains("window") {
        3
    } else {
        0
    }
}

/// Read GeoJSON points (or polygon centroids by vertex mean) as lon/lat plus a
/// string property.
pub fn read_points(path: &Path, prop: Option<&str>) -> Result<Vec<(f64, f64, String)>> {
    let v: Value = serde_json::from_reader(BufReader::new(
        std::fs::File::open(path).with_context(|| format!("opening {}", path.display()))?,
    ))?;
    let mut out = Vec::new();
    for f in v["features"].as_array().context("no features array")? {
        let g = &f["geometry"];
        let c = &g["coordinates"];
        let label = prop
            .and_then(|p| f["properties"][p].as_str())
            .unwrap_or("")
            .to_string();
        let pt = match g["type"].as_str() {
            Some("Point") => c[0].as_f64().zip(c[1].as_f64()),
            Some("Polygon") => {
                let ring = c[0].as_array().cloned().unwrap_or_default();
                let n = ring.len().max(1) as f64;
                let sx: f64 = ring.iter().filter_map(|p| p[0].as_f64()).sum();
                let sy: f64 = ring.iter().filter_map(|p| p[1].as_f64()).sum();
                Some((sx / n, sy / n))
            }
            _ => None,
        };
        if let Some((x, y)) = pt {
            out.push((x, y, label));
        }
    }
    Ok(out)
}

type Pt = GeomWithData<[f64; 2], ()>;

/// Point layers projected once into the tiles' CRS (metres).
pub struct PointContext {
    sinkholes: RTree<Pt>,
    springs: RTree<Pt>,
    openings: Vec<([f64; 2], u8)>,
    openings_tree: RTree<GeomWithData<[f64; 2], usize>>,
}

impl PointContext {
    pub fn new(
        conv: &Converter,
        unit_m: f64,
        openings: &[Opening],
        sinkholes: &[(f64, f64)],
        springs: &[(f64, f64)],
    ) -> Result<PointContext> {
        let proj = |lon: f64, lat: f64| -> Result<[f64; 2]> {
            let (x, y) = conv.from_lonlat(lon, lat)?;
            Ok([x * unit_m, y * unit_m])
        };
        let tree = |pts: &[(f64, f64)]| -> Result<RTree<Pt>> {
            Ok(RTree::bulk_load(
                pts.iter()
                    .map(|(x, y)| Ok(Pt::new(proj(*x, *y)?, ())))
                    .collect::<Result<_>>()?,
            ))
        };
        let ops: Vec<([f64; 2], u8)> = openings
            .iter()
            .map(|o| Ok((proj(o.lon, o.lat)?, o.kind)))
            .collect::<Result<_>>()?;
        let openings_tree = RTree::bulk_load(
            ops.iter()
                .enumerate()
                .map(|(i, (p, _))| GeomWithData::new(*p, i))
                .collect(),
        );
        Ok(PointContext {
            sinkholes: tree(sinkholes)?,
            springs: tree(springs)?,
            openings: ops,
            openings_tree,
        })
    }

    /// Distance in metres to the nearest known opening.
    pub fn nearest_opening_m(&self, p: [f64; 2]) -> f64 {
        self.openings_tree
            .nearest_neighbor(&p)
            .map(|q| {
                let g = q.geom();
                (g[0] - p[0]).hypot(g[1] - p[1])
            })
            .unwrap_or(f64::INFINITY)
    }

    fn features(&self, p: [f64; 2]) -> [f64; 3] {
        let d = |t: &RTree<Pt>| {
            t.nearest_neighbor(&p)
                .map(|q| {
                    let g = q.geom();
                    ((g[0] - p[0]).powi(2) + (g[1] - p[1]).powi(2)).sqrt()
                })
                .unwrap_or(1e5)
                .min(1e5)
        };
        let n500 = self
            .sinkholes
            .locate_within_distance(p, 500.0 * 500.0)
            .count();
        [d(&self.sinkholes), n500 as f64, d(&self.springs)]
    }
}

/// A DEM tile prepared for sampling: features on a downsampled grid.
pub struct Tile {
    pub name: String,
    pub has_pc: bool,
    pub has_geo: bool,
    pub dem: Raster<f32>,
    pub stack: FeatureStack,
    unit_m: f64,
}

/// Where point-cloud features come from: KyFromAbove COPC tiles matching
/// each DEM tile's name, with computed layers cached on disk.
pub struct PcSource {
    pub cache_dir: PathBuf,
}

impl PcSource {
    /// Point-cloud layers for a DEM tile named like
    /// `N077E231_2023_DEM_Phase2_cog.tif`, from cache or by downloading
    /// `N077E231_LAS_Phase2.copc.laz` and binning it onto `dem`.
    fn layers(&self, name: &str, dem: &Raster<f32>) -> Result<Vec<Vec<f32>>> {
        use karst_core::geotiff::{read_geotiff, write_f32};
        use karst_core::pointcloud::{self, PC_FEATURES};
        let stem = name.split('.').next().unwrap_or(name);
        let dir = self.cache_dir.join(stem);
        let files: Vec<PathBuf> = PC_FEATURES
            .iter()
            .map(|f| dir.join(format!("{f}.tif")))
            .collect();
        if files.iter().all(|f| f.exists()) {
            return files
                .iter()
                .map(|f| {
                    let r = read_geotiff(f)?.raster;
                    if r.width != dem.width || r.height != dem.height {
                        bail!("{} does not match its DEM grid", f.display());
                    }
                    Ok(r.data)
                })
                .collect();
        }
        let tile_id = name.get(..8).context("unexpected tile name")?;
        let phase = name
            .split('_')
            .find(|p| p.starts_with("Phase"))
            .context("tile name has no phase")?;
        let url = format!(
            "https://kyfromabove.s3.us-west-2.amazonaws.com/elevation/PointCloud/{phase}/{tile_id}_LAS_{phase}.copc.laz"
        );
        std::fs::create_dir_all(&dir)?;
        let laz = dir.join("points.copc.laz");
        crate::fetch::download_url(&url, &laz)?;
        let z_to_m = dem.georef.xy_unit_m;
        let layers = pointcloud::features(&laz, dem, z_to_m, 1.0);
        let _ = std::fs::remove_file(&laz);
        let layers = layers?;
        for (f, data) in files.iter().zip(&layers) {
            let r = Raster {
                data: data.iter().map(|v| (v * 100.0).round() / 100.0).collect(),
                ..dem.clone_header()
            };
            write_f32(f, &r)?;
        }
        Ok(layers)
    }
}

/// Bedrock lithology for Kentucky tiles from the KGS 1:24,000 map, cached
/// per tile as GeoJSON in the tile's CRS.
pub struct GeoSource {
    pub cache_dir: PathBuf,
}

impl GeoSource {
    fn layers(&self, name: &str, dem: &Raster<f32>) -> Result<Vec<Vec<f32>>> {
        use karst_core::geology::{self, ValuedPolygon};
        let stem = name.split('.').next().unwrap_or(name);
        let file = self.cache_dir.join(format!("{stem}.litho.geojson"));
        let epsg = dem.georef.epsg.context("DEM has no EPSG code")?;
        let v: Value = if file.exists() {
            serde_json::from_slice(&std::fs::read(&file)?)?
        } else {
            let (w, h) = (dem.width as f64, dem.height as f64);
            let gt = dem.gt;
            let env = [
                gt.origin_x,
                gt.origin_y - h * gt.cell_y,
                gt.origin_x + w * gt.cell_x,
                gt.origin_y,
            ];
            let v = crate::fetch::fetch_ky_lithology(env, epsg)?;
            std::fs::create_dir_all(&self.cache_dir)?;
            std::fs::write(&file, serde_json::to_vec(&v)?)?;
            v
        };
        let ring = |r: &Value| -> Vec<(f64, f64)> {
            r.as_array()
                .into_iter()
                .flatten()
                .filter_map(|p| Some((p[0].as_f64()?, p[1].as_f64()?)))
                .collect()
        };
        let mut polys = Vec::new();
        for f in v["features"].as_array().into_iter().flatten() {
            let lith = f["properties"]["KLitho_txt_DOMINANT_LITHOLOGY"]
                .as_str()
                .unwrap_or("");
            let value = geology::carbonate_weight(lith);
            let g = &f["geometry"];
            let parts: Vec<&Value> = match g["type"].as_str() {
                Some("Polygon") => vec![&g["coordinates"]],
                Some("MultiPolygon") => g["coordinates"].as_array().into_iter().flatten().collect(),
                _ => continue,
            };
            for part in parts {
                let rings = part.as_array().into_iter().flatten().map(ring).collect();
                polys.push(ValuedPolygon { rings, value });
            }
        }
        let carb = geology::rasterise(&polys, dem);
        Ok(geology::features(&carb, dem))
    }
}

impl Tile {
    pub fn load(
        path: &Path,
        factor: usize,
        pc: Option<&PcSource>,
        geo: Option<&GeoSource>,
    ) -> Result<Tile> {
        let full = load_dem(&[path.to_path_buf()], None, None)?;
        let dem = entrance::downsample(&full, factor);
        drop(full);
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut tile = Tile::from_dem(name, dem);
        if let Some(pc) = pc {
            let l = pc.layers(&tile.name, &tile.dem)?;
            tile.stack.layers.extend(l);
            tile.has_pc = true;
        }
        if let Some(geo) = geo {
            let l = geo.layers(&tile.name, &tile.dem)?;
            tile.stack.layers.extend(l);
            tile.has_geo = true;
        }
        Ok(tile)
    }

    /// Terrain features for a DEM already at the working resolution.
    pub fn from_dem(name: String, dem: Raster<f32>) -> Tile {
        let filled = priority_flood_fill(&dem);
        let stack = entrance::compute(&dem, &filled);
        Tile {
            name,
            has_pc: false,
            has_geo: false,
            unit_m: dem.georef.xy_unit_m,
            dem,
            stack,
        }
    }

    /// Cell centre in metres.
    pub fn xy_m(&self, idx: usize) -> [f64; 2] {
        let (c, r) = (idx % self.dem.width, idx / self.dem.width);
        let (x, y) = self.dem.gt.cell_center(c as f64, r as f64);
        [x * self.unit_m, y * self.unit_m]
    }

    fn cell_of(&self, p: [f64; 2]) -> Option<(usize, usize)> {
        let (c, r) = self.dem.gt.to_cell(p[0] / self.unit_m, p[1] / self.unit_m);
        if c < 0.0 || r < 0.0 || c >= self.dem.width as f64 || r >= self.dem.height as f64 {
            None
        } else {
            Some((c as usize, r as usize))
        }
    }

    fn cell_m(&self) -> f64 {
        self.dem.cell_size_m()
    }

    /// Feature row: raster features then context features.
    pub fn row(&self, idx: usize, ctx: &PointContext) -> Option<Vec<f64>> {
        let mut v = self.stack.row(idx);
        if v.iter().any(|x| !x.is_finite()) {
            return None;
        }
        v.extend(ctx.features(self.xy_m(idx)));
        Some(v)
    }

    /// Openings whose position falls on this tile: (opening index, col, row).
    fn openings(&self, ctx: &PointContext) -> Vec<(usize, usize, usize)> {
        ctx.openings
            .iter()
            .enumerate()
            .filter_map(|(i, (p, _))| self.cell_of(*p).map(|(c, r)| (i, c, r)))
            .collect()
    }
}

/// Small deterministic RNG (SplitMix64).
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn hash_str(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100_0000_01b3)
    })
}

pub struct SampleParams {
    pub pos_radius_m: f64,
    pub pos_per_opening: usize,
    pub background_per_tile: usize,
    pub exclude_m: f64,
}

/// Header of the samples CSV.
/// Names of all per-sample features, in row order.
pub fn feature_names(with_pc: bool, with_geo: bool) -> Vec<&'static str> {
    let mut v: Vec<&'static str> = RASTER_FEATURES.to_vec();
    if with_pc {
        v.extend(karst_core::pointcloud::PC_FEATURES);
    }
    if with_geo {
        v.extend(karst_core::geology::GEO_FEATURES);
    }
    v.extend(CONTEXT_FEATURES);
    v
}

pub fn sample_header(with_pc: bool, with_geo: bool) -> String {
    let mut cols = vec![
        "tile".to_string(),
        "label".into(),
        "kind".into(),
        "opening".into(),
        "e_m".into(),
        "n_m".into(),
    ];
    cols.extend(
        feature_names(with_pc, with_geo)
            .iter()
            .map(|s| s.to_string()),
    );
    cols.join(",")
}

/// Training rows for one tile.
pub fn sample_tile(tile: &Tile, ctx: &PointContext, p: &SampleParams) -> Vec<String> {
    let mut rng = Rng(hash_str(&tile.name));
    let (w, h) = (tile.dem.width, tile.dem.height);
    let rad = (p.pos_radius_m / tile.cell_m()).ceil() as isize;
    let mut out = Vec::new();
    let fmt = |label: u8, kind: u8, opening: i64, idx: usize, row: &[f64]| {
        let xy = tile.xy_m(idx);
        let f: Vec<String> = row.iter().map(|v| format!("{v:.4}")).collect();
        format!(
            "{},{label},{kind},{opening},{:.1},{:.1},{}",
            tile.name,
            xy[0],
            xy[1],
            f.join(",")
        )
    };
    for (oi, c0, r0) in tile.openings(ctx) {
        let mut cells = Vec::new();
        for dr in -rad..=rad {
            for dc in -rad..=rad {
                let (c, r) = (c0 as isize + dc, r0 as isize + dr);
                let d = ((dc * dc + dr * dr) as f64).sqrt() * tile.cell_m();
                if c >= 0 && r >= 0 && (c as usize) < w && (r as usize) < h && d <= p.pos_radius_m {
                    cells.push(r as usize * w + c as usize);
                }
            }
        }
        for _ in 0..p.pos_per_opening.min(cells.len()) {
            let k = rng.below(cells.len());
            let idx = cells.swap_remove(k);
            if let Some(row) = tile.row(idx, ctx) {
                out.push(fmt(1, ctx.openings[oi].1, oi as i64, idx, &row));
            }
        }
    }
    let mut tries = 0;
    let mut n = 0;
    while n < p.background_per_tile && tries < p.background_per_tile * 20 {
        tries += 1;
        let idx = rng.below(w * h);
        let xy = tile.xy_m(idx);
        if ctx
            .openings_tree
            .locate_within_distance(xy, p.exclude_m * p.exclude_m)
            .next()
            .is_some()
        {
            continue;
        }
        if let Some(row) = tile.row(idx, ctx) {
            out.push(fmt(0, 0, -1, idx, &row));
            n += 1;
        }
    }
    out
}

/// Fold of a tile: spatial blocks of `block_m`, hashed to `folds`.
fn fold_of(e_m: f64, n_m: f64, block_m: f64, folds: usize) -> usize {
    let bx = (e_m / block_m).floor() as i64;
    let by = (n_m / block_m).floor() as i64;
    let h = (bx.wrapping_mul(73_856_093) ^ by.wrapping_mul(19_349_663)) as u64;
    (h.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 33) as usize % folds
}

/// Training samples read back from CSV, with each row's tile.
pub struct Samples {
    pub names: Vec<String>,
    pub tiles: Vec<String>,
    pub ex: Vec<Example>,
}

/// Number of feature columns in a samples CSV.
pub fn sample_feature_count(path: &Path) -> Result<usize> {
    let mut line = String::new();
    BufReader::new(std::fs::File::open(path)?).read_line(&mut line)?;
    Ok(line.trim().split(',').count().saturating_sub(6))
}

pub fn read_samples(path: &Path, keep: &[usize]) -> Result<Samples> {
    let r = BufReader::new(std::fs::File::open(path)?);
    let mut lines = r.lines();
    let header = lines.next().context("empty samples file")??;
    let cols: Vec<&str> = header.split(',').collect();
    let first = 6;
    let all: Vec<String> = cols[first..].iter().map(|s| s.to_string()).collect();
    if keep.iter().any(|&i| i >= all.len()) {
        bail!(
            "{} has {} feature columns, fewer than requested",
            path.display(),
            all.len()
        );
    }
    let names = keep.iter().map(|&i| all[i].clone()).collect();
    let (mut tiles, mut ex) = (Vec::new(), Vec::new());
    for line in lines {
        let line = line?;
        let v: Vec<&str> = line.split(',').collect();
        if v.len() != cols.len() {
            bail!("bad row: {line}");
        }
        let num = |i: usize| v[i].parse::<f64>().map_err(|e| anyhow!("{e}: {}", v[i]));
        let feats: Vec<f64> = keep
            .iter()
            .map(|&i| num(first + i))
            .collect::<Result<_>>()?;
        tiles.push(v[0].to_string());
        ex.push(Example {
            x: feats,
            y: num(1)? as u32,
            e_m: num(4)?,
            n_m: num(5)?,
        });
    }
    Ok(Samples { names, tiles, ex })
}

#[derive(Serialize, Clone)]
pub struct RankRow {
    pub tile: String,
    pub kind: u8,
    /// Share of the tile ranked above the opening, per scorer (0 = top). Ties
    /// count half, so coarse or saturated scores are not flattered.
    pub share_above: Vec<f64>,
}

#[derive(Serialize)]
pub struct RankSummary {
    pub scorer: String,
    pub n: usize,
    pub median_share_above: f64,
    pub mean_share_above: f64,
    pub top_1pct: usize,
    pub top_5pct: usize,
    pub top_10pct: usize,
}

/// Single-feature baselines: (feature name, sign so that higher = more cave-like).
pub const BASELINES: [(&str, f64); 8] = [
    ("pos_open_10", -1.0),
    ("svf_10", -1.0),
    ("below_max_5", 1.0),
    ("max_log_acc_10", 1.0),
    ("fill_depth", 1.0),
    ("steep_frac_15", 1.0),
    ("steep_frac_40", 1.0),
    ("mean_slope_15", 1.0),
];

/// Score one tile with `model` (and the baselines) on a grid of `stride`
/// cells, and rank each opening on it.
pub fn rank_tile(
    tile: &Tile,
    ctx: &PointContext,
    models: &[(&Model, &[usize])],
    stride: usize,
    radius_m: f64,
) -> Result<Vec<RankRow>> {
    let (w, h) = (tile.dem.width, tile.dem.height);
    let (gw, gh) = (w.div_ceil(stride), h.div_ceil(stride));
    let all_names = feature_names(tile.has_pc, tile.has_geo);
    let mut valid = Vec::with_capacity(gw * gh);
    for gr in 0..gh {
        for gc in 0..gw {
            let idx = (gr * stride).min(h - 1) * w + (gc * stride).min(w - 1);
            valid.push(tile.row(idx, ctx));
        }
    }
    let nm = models.len();
    let mut scorers: Vec<Vec<f32>> = vec![vec![f32::NAN; gw * gh]; nm + BASELINES.len()];
    for (m, (model, keep)) in models.iter().enumerate() {
        let rows: Vec<Vec<f64>> = valid
            .iter()
            .flatten()
            .map(|r| keep.iter().map(|&i| r[i]).collect())
            .collect();
        let p = model.predict_par(&rows)?;
        let mut k = 0;
        for (g, v) in valid.iter().enumerate() {
            if v.is_some() {
                scorers[m][g] = p[k] as f32;
                k += 1;
            }
        }
    }
    for (g, v) in valid.iter().enumerate() {
        if let Some(r) = v {
            for (b, (name, sign)) in BASELINES.iter().enumerate() {
                let fi = all_names.iter().position(|n| n == name).unwrap_or(0);
                scorers[nm + b][g] = (r[fi] * sign) as f32;
            }
        }
    }
    let rad = ((radius_m / (tile.cell_m() * stride as f64)).round() as usize).max(1);
    let focal: Vec<Vec<f32>> = scorers.iter().map(|s| focal_max(s, gw, gh, rad)).collect();
    let mut out = Vec::new();
    for (oi, c, r) in tile.openings(ctx) {
        let g = (r / stride).min(gh - 1) * gw + (c / stride).min(gw - 1);
        let mut shares = Vec::new();
        for f in &focal {
            let v = f[g];
            let (mut above, mut n) = (0f64, 0usize);
            for x in f.iter().filter(|x| !x.is_nan()) {
                n += 1;
                if *x > v {
                    above += 1.0;
                } else if *x == v {
                    above += 0.5;
                }
            }
            shares.push(if v.is_nan() || n == 0 {
                1.0
            } else {
                above / n as f64
            });
        }
        out.push(RankRow {
            tile: tile.name.clone(),
            kind: ctx.openings[oi].1,
            share_above: shares,
        });
    }
    Ok(out)
}

fn focal_max(s: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let mut out = vec![f32::NAN; w * h];
    out.par_chunks_mut(w).enumerate().for_each(|(row, line)| {
        for (col, o) in line.iter_mut().enumerate() {
            let mut m = f32::NAN;
            for rr in row.saturating_sub(r)..(row + r + 1).min(h) {
                for cc in col.saturating_sub(r)..(col + r + 1).min(w) {
                    let v = s[rr * w + cc];
                    if !v.is_nan() && (m.is_nan() || v > m) {
                        m = v;
                    }
                }
            }
            *o = m;
        }
    });
    out
}

pub fn summarise(rows: &[RankRow], scorer_names: &[String], kind: Option<u8>) -> Vec<RankSummary> {
    let sel: Vec<&RankRow> = rows
        .iter()
        .filter(|r| kind.is_none_or(|k| r.kind == k))
        .collect();
    scorer_names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let mut v: Vec<f64> = sel.iter().map(|r| r.share_above[i]).collect();
            v.sort_by(f64::total_cmp);
            let n = v.len();
            RankSummary {
                scorer: name.clone(),
                n,
                median_share_above: if n == 0 { f64::NAN } else { v[n / 2] },
                mean_share_above: v.iter().sum::<f64>() / n.max(1) as f64,
                top_1pct: v.iter().filter(|x| **x < 0.01).count(),
                top_5pct: v.iter().filter(|x| **x < 0.05).count(),
                top_10pct: v.iter().filter(|x| **x < 0.10).count(),
            }
        })
        .collect()
}

/// Load the context layers and openings for a set of tiles (all tiles must share a CRS).
pub fn load_context(
    first_tile: &Path,
    openings: &Path,
    sinkholes: &Path,
    springs: &Path,
) -> Result<PointContext> {
    let probe = load_dem(&[first_tile.to_path_buf()], None, None)?;
    let epsg = probe.georef.epsg.context("tile has no EPSG code")?;
    load_context_epsg(
        epsg,
        probe.georef.xy_unit_m,
        openings,
        Some(sinkholes),
        Some(springs),
    )
}

/// Point context projected into `epsg` (map units of `unit_m` metres).
/// `sinkholes` and `springs` may be absent (terrain-only models).
pub fn load_context_epsg(
    epsg: u32,
    unit_m: f64,
    openings: &Path,
    sinkholes: Option<&Path>,
    springs: Option<&Path>,
) -> Result<PointContext> {
    let conv = Converter::from_epsg(epsg)?;
    let ops: Vec<Opening> = read_points(openings, Some("kind"))?
        .into_iter()
        .map(|(lon, lat, k)| Opening {
            lon,
            lat,
            kind: kind_code(&k),
        })
        .collect();
    let pts = |p: Option<&Path>| -> Result<Vec<(f64, f64)>> {
        Ok(match p {
            Some(p) => read_points(p, None)?
                .into_iter()
                .map(|(x, y, _)| (x, y))
                .collect(),
            None => Vec::new(),
        })
    };
    PointContext::new(&conv, unit_m, &ops, &pts(sinkholes)?, &pts(springs)?)
}

pub struct CvParams {
    pub folds: usize,
    pub block_m: f64,
    pub n_trees: u16,
    pub stride: usize,
    pub radius_m: f64,
    pub factor: usize,
    /// Named feature subsets (indices into the samples' feature columns); one
    /// model set is trained and scored per subset.
    pub feature_sets: Vec<(String, Vec<usize>)>,
    pub pc: Option<PcSource>,
    pub geo: Option<GeoSource>,
}

/// Spatial-block CV: fit one model per fold on the samples outside it, then
/// rank the openings on every tile inside it.
pub fn cross_validate(
    samples: &Samples,
    tiles: &[PathBuf],
    ctx: &PointContext,
    p: &CvParams,
) -> Result<(Vec<String>, Vec<RankRow>)> {
    // Fold per tile from the mean position of its samples.
    let mut pos: HashMap<&str, (f64, f64, usize)> = HashMap::new();
    for (t, e) in samples.tiles.iter().zip(&samples.ex) {
        let s = pos.entry(t.as_str()).or_insert((0.0, 0.0, 0));
        s.0 += e.e_m;
        s.1 += e.n_m;
        s.2 += 1;
    }
    let tile_fold: HashMap<String, usize> = pos
        .iter()
        .map(|(t, (e, n, c))| {
            (
                t.to_string(),
                fold_of(e / *c as f64, n / *c as f64, p.block_m, p.folds),
            )
        })
        .collect();
    let jobs: Vec<(usize, usize)> = (0..p.feature_sets.len())
        .flat_map(|s| (0..p.folds).map(move |k| (s, k)))
        .collect();
    let fitted: Vec<Model> = jobs
        .par_iter()
        .map(|&(s, k)| {
            let keep = &p.feature_sets[s].1;
            let train: Vec<Example> = samples
                .ex
                .iter()
                .zip(&samples.tiles)
                .filter(|(_, t)| tile_fold.get(t.as_str()) != Some(&k))
                .map(|(e, _)| Example {
                    x: keep.iter().map(|&i| e.x[i]).collect(),
                    ..e.clone()
                })
                .collect();
            eprintln!(
                "{} fold {k}: training on {} samples",
                p.feature_sets[s].0,
                train.len()
            );
            let names = keep.iter().map(|&i| samples.names[i].clone()).collect();
            Model::fit_with(&train, names, p.n_trees, 42 + k as u64)
        })
        .collect::<Result<_>>()?;
    // models[set][fold]
    let mut models: Vec<Vec<Model>> = (0..p.feature_sets.len()).map(|_| Vec::new()).collect();
    for ((s, _), m) in jobs.iter().zip(fitted) {
        models[*s].push(m);
    }
    let mut rows = Vec::new();
    for (i, path) in tiles.iter().enumerate() {
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let Some(&k) = tile_fold.get(&name) else {
            continue;
        };
        let tile = match Tile::load(path, p.factor, p.pc.as_ref(), p.geo.as_ref()) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("skipping {}: {e:#}", path.display());
                continue;
            }
        };
        let set: Vec<(&Model, &[usize])> = models
            .iter()
            .zip(&p.feature_sets)
            .map(|(m, (_, keep))| (&m[k], keep.as_slice()))
            .collect();
        rows.extend(rank_tile(&tile, ctx, &set, p.stride, p.radius_m)?);
        if i % 50 == 0 {
            eprintln!("ranked {} / {} tiles", i + 1, tiles.len());
        }
    }
    let mut names: Vec<String> = p
        .feature_sets
        .iter()
        .map(|(n, _)| format!("model_{n}"))
        .collect();
    names.extend(BASELINES.iter().map(|(n, _)| n.to_string()));
    Ok((names, rows))
}

/// Write rows as CSV lines.
pub fn write_lines(path: &Path, header: &str, lines: &[String]) -> Result<()> {
    let mut w = BufWriter::new(std::fs::File::create(path)?);
    writeln!(w, "{header}")?;
    for l in lines {
        writeln!(w, "{l}")?;
    }
    w.flush()?;
    Ok(())
}

/// A mapped candidate opening.
#[derive(Serialize)]
pub struct EntranceCandidate {
    pub lon: f64,
    pub lat: f64,
    pub score: f64,
    /// Rank of the score within its tile (0 = best cell of the tile).
    pub tile_share_above: f64,
    pub tile: String,
    /// Distance to the nearest known opening, metres.
    pub nearest_known_m: f64,
}

/// Score a tile and keep local maxima at least `min_sep_m` apart, best first.
pub fn map_tile(
    tile: &Tile,
    ctx: &PointContext,
    model: &Model,
    conv: &Converter,
    stride: usize,
    min_sep_m: f64,
    top: usize,
) -> Result<Vec<EntranceCandidate>> {
    let (w, h) = (tile.dem.width, tile.dem.height);
    let (gw, gh) = (w.div_ceil(stride), h.div_ceil(stride));
    let mut idxs = Vec::new();
    let mut rows = Vec::new();
    for gr in 0..gh {
        for gc in 0..gw {
            let idx = (gr * stride).min(h - 1) * w + (gc * stride).min(w - 1);
            if let Some(r) = tile.row(idx, ctx) {
                let keep: Vec<f64> = r.into_iter().take(model.feature_names.len()).collect();
                rows.push(keep);
                idxs.push(idx);
            }
        }
    }
    let p = model.predict_par(&rows)?;
    let mut order: Vec<usize> = (0..p.len()).collect();
    order.sort_by(|a, b| p[*b].total_cmp(&p[*a]));
    let n = p.len().max(1) as f64;
    let mut chosen: Vec<[f64; 2]> = Vec::new();
    let mut out = Vec::new();
    for (rank, &k) in order.iter().enumerate() {
        if out.len() >= top {
            break;
        }
        let xy = tile.xy_m(idxs[k]);
        if chosen
            .iter()
            .any(|c| (c[0] - xy[0]).hypot(c[1] - xy[1]) < min_sep_m)
        {
            continue;
        }
        chosen.push(xy);
        let (lon, lat) = conv.to_lonlat(xy[0] / tile.unit_m, xy[1] / tile.unit_m)?;
        let nearest = ctx
            .openings_tree
            .nearest_neighbor(&xy)
            .map(|q| {
                let g = q.geom();
                (g[0] - xy[0]).hypot(g[1] - xy[1])
            })
            .unwrap_or(f64::INFINITY);
        out.push(EntranceCandidate {
            lon,
            lat,
            score: p[k],
            tile_share_above: rank as f64 / n,
            tile: tile.name.clone(),
            nearest_known_m: nearest,
        });
    }
    Ok(out)
}

/// Write candidates as WGS84 GeoJSON points.
pub fn write_candidates(path: &Path, cands: &[EntranceCandidate]) -> Result<()> {
    let feats: Vec<Value> = cands
        .iter()
        .map(|c| {
            serde_json::json!({
                "type": "Feature",
                "geometry": {"type": "Point", "coordinates": [c.lon, c.lat]},
                "properties": {
                    "entrance_score": c.score,
                    "tile_share_above": c.tile_share_above,
                    "tile": c.tile,
                    "nearest_known_m": c.nearest_known_m,
                }
            })
        })
        .collect();
    std::fs::write(
        path,
        serde_json::to_vec(&serde_json::json!({"type": "FeatureCollection", "features": feats}))?,
    )?;
    Ok(())
}
