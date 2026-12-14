//! Compare candidates with reference features (known sinkholes or cave entrances).
//!
//! Reference data is GeoJSON in WGS84 (points, polygons or both). A candidate
//! matches a reference feature when its pit or centroid lies inside the
//! reference polygon or within `buffer_m` of it. Metrics follow the doline
//! literature (proj-dolines): precision, recall, F1 and F2 over a sweep of
//! score thresholds, plus ROC AUC and average precision of the ranking.

use std::path::Path;

use anyhow::{Context, Result, bail};
use geo::{Contains, Coord, Distance, Euclidean, LineString, Point, Polygon};
use rstar::{AABB, RTree, RTreeObject};
use serde::Serialize;
use serde_json::Value;

use crate::crs::Converter;
use crate::output::Candidate;
use crate::raster::Raster;

#[derive(Debug, Clone)]
pub enum RefGeom {
    Point(Point<f64>),
    Polygons(Vec<Polygon<f64>>),
}

#[derive(Debug, Clone)]
pub struct RefFeature {
    pub geom: RefGeom,
    pub props: serde_json::Map<String, Value>,
}

impl RefFeature {
    fn bbox(&self) -> ([f64; 2], [f64; 2]) {
        match &self.geom {
            RefGeom::Point(p) => ([p.x(), p.y()], [p.x(), p.y()]),
            RefGeom::Polygons(ps) => {
                let mut lo = [f64::INFINITY; 2];
                let mut hi = [f64::NEG_INFINITY; 2];
                for c in ps.iter().flat_map(|p| p.exterior().coords()) {
                    lo = [lo[0].min(c.x), lo[1].min(c.y)];
                    hi = [hi[0].max(c.x), hi[1].max(c.y)];
                }
                (lo, hi)
            }
        }
    }

    /// Distance in map units from a point to this feature (0 inside a polygon).
    fn distance(&self, p: &Point<f64>) -> f64 {
        match &self.geom {
            RefGeom::Point(q) => Euclidean.distance(p, q),
            RefGeom::Polygons(ps) => ps
                .iter()
                .map(|poly| {
                    if poly.contains(p) {
                        0.0
                    } else {
                        Euclidean.distance(p, poly.exterior())
                    }
                })
                .fold(f64::INFINITY, f64::min),
        }
    }
}

struct Indexed {
    idx: usize,
    lo: [f64; 2],
    hi: [f64; 2],
}

impl RTreeObject for Indexed {
    type Envelope = AABB<[f64; 2]>;
    fn envelope(&self) -> Self::Envelope {
        AABB::from_corners(self.lo, self.hi)
    }
}

fn ring(coords: &Value, conv: &Converter) -> Result<LineString<f64>> {
    let mut pts = Vec::new();
    for c in coords.as_array().context("ring is not an array")? {
        let a = c.as_array().context("coordinate is not an array")?;
        let (lon, lat) = (
            a[0].as_f64().unwrap_or(f64::NAN),
            a[1].as_f64().unwrap_or(f64::NAN),
        );
        let (x, y) = conv.from_lonlat(lon, lat)?;
        pts.push(Coord { x, y });
    }
    Ok(LineString::new(pts))
}

fn polygon(coords: &Value, conv: &Converter) -> Result<Polygon<f64>> {
    let rings = coords.as_array().context("polygon is not an array")?;
    let ext = ring(&rings[0], conv)?;
    let holes = rings[1..]
        .iter()
        .map(|r| ring(r, conv))
        .collect::<Result<Vec<_>>>()?;
    Ok(Polygon::new(ext, holes))
}

/// Read reference features from a WGS84 GeoJSON file and project them to the raster CRS.
pub fn read_reference(path: &Path, conv: &Converter) -> Result<Vec<RefFeature>> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let v: Value = serde_json::from_str(&text)?;
    let feats = v["features"]
        .as_array()
        .context("reference GeoJSON has no features array")?;
    let mut out = Vec::new();
    for f in feats {
        let g = &f["geometry"];
        let props = f["properties"].as_object().cloned().unwrap_or_default();
        let c = &g["coordinates"];
        match g["type"].as_str() {
            Some("Point") => {
                let (x, y) = conv.from_lonlat(
                    c[0].as_f64().unwrap_or(f64::NAN),
                    c[1].as_f64().unwrap_or(f64::NAN),
                )?;
                out.push(RefFeature {
                    geom: RefGeom::Point(Point::new(x, y)),
                    props,
                });
            }
            Some("MultiPoint") => {
                for p in c.as_array().into_iter().flatten() {
                    let (x, y) = conv.from_lonlat(
                        p[0].as_f64().unwrap_or(f64::NAN),
                        p[1].as_f64().unwrap_or(f64::NAN),
                    )?;
                    out.push(RefFeature {
                        geom: RefGeom::Point(Point::new(x, y)),
                        props: props.clone(),
                    });
                }
            }
            Some("Polygon") => out.push(RefFeature {
                geom: RefGeom::Polygons(vec![polygon(c, conv)?]),
                props,
            }),
            Some("MultiPolygon") => {
                let ps = c
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|p| polygon(p, conv))
                    .collect::<Result<Vec<_>>>()?;
                out.push(RefFeature {
                    geom: RefGeom::Polygons(ps),
                    props,
                });
            }
            _ => {}
        }
    }
    if out.is_empty() {
        bail!("{}: no point or polygon features", path.display());
    }
    Ok(out)
}

/// Keep reference features whose representative point falls on valid DEM cells.
pub fn clip_to_raster(refs: Vec<RefFeature>, dem: &Raster<f32>) -> Vec<RefFeature> {
    refs.into_iter()
        .filter(|r| {
            let (lo, hi) = r.bbox();
            let (x, y) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
            let (c, rr) = dem.gt.to_cell(x, y);
            if c < 0.0 || rr < 0.0 || c >= dem.width as f64 || rr >= dem.height as f64 {
                return false;
            }
            !dem.get(c as usize, rr as usize).is_nan()
        })
        .collect()
}

#[derive(Debug, Clone, Serialize)]
pub struct ThresholdRow {
    pub threshold: f64,
    pub n_candidates: usize,
    pub true_pos: usize,
    pub false_pos: usize,
    pub refs_found: usize,
    pub precision: f64,
    pub recall: f64,
    pub f1: f64,
    pub f2: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub score_field: String,
    pub n_candidates: usize,
    pub n_reference: usize,
    pub buffer_m: f64,
    /// Share of reference features matched by any candidate, before thresholds.
    pub max_recall: f64,
    pub roc_auc: f64,
    pub average_precision: f64,
    pub best_f2: ThresholdRow,
    pub sweep: Vec<ThresholdRow>,
}

/// For each candidate, the reference features it matches.
pub fn match_candidates(
    cands: &[Candidate],
    refs: &[RefFeature],
    buffer_map: f64,
) -> Vec<Vec<usize>> {
    let tree = RTree::bulk_load(
        refs.iter()
            .enumerate()
            .map(|(idx, r)| {
                let (lo, hi) = r.bbox();
                Indexed {
                    idx,
                    lo: [lo[0] - buffer_map, lo[1] - buffer_map],
                    hi: [hi[0] + buffer_map, hi[1] + buffer_map],
                }
            })
            .collect(),
    );
    cands
        .iter()
        .map(|c| {
            let pts = [
                Point::new(c.depression.pit_x, c.depression.pit_y),
                Point::new(c.depression.centroid_x, c.depression.centroid_y),
            ];
            let mut hits: Vec<usize> = Vec::new();
            for p in &pts {
                for e in tree.locate_in_envelope_intersecting(&AABB::from_point([p.x(), p.y()])) {
                    if !hits.contains(&e.idx) && refs[e.idx].distance(p) <= buffer_map {
                        hits.push(e.idx);
                    }
                }
            }
            hits
        })
        .collect()
}

pub fn roc_auc(scores: &[(f64, bool)]) -> f64 {
    let pos = scores.iter().filter(|s| s.1).count() as f64;
    let neg = scores.len() as f64 - pos;
    if pos == 0.0 || neg == 0.0 {
        return f64::NAN;
    }
    let mut v = scores.to_vec();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Rank-sum (Mann-Whitney U) with average ranks for ties.
    let mut rank_sum = 0.0;
    let mut i = 0;
    while i < v.len() {
        let mut j = i;
        while j + 1 < v.len() && v[j + 1].0 == v[i].0 {
            j += 1;
        }
        let avg = (i + j) as f64 / 2.0 + 1.0;
        rank_sum += avg * v[i..=j].iter().filter(|s| s.1).count() as f64;
        i = j + 1;
    }
    (rank_sum - pos * (pos + 1.0) / 2.0) / (pos * neg)
}

pub fn average_precision(scores: &[(f64, bool)]) -> f64 {
    let pos = scores.iter().filter(|s| s.1).count();
    if pos == 0 {
        return f64::NAN;
    }
    let mut v = scores.to_vec();
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (mut tp, mut ap) = (0usize, 0.0);
    for (k, s) in v.iter().enumerate() {
        if s.1 {
            tp += 1;
            ap += tp as f64 / (k + 1) as f64;
        }
    }
    ap / pos as f64
}

/// A point on the precision-recall curve.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct F1Point {
    pub threshold: f64,
    pub precision: f64,
    pub recall: f64,
    pub f1: f64,
}

/// The threshold that maximises F1 (score >= threshold counts as positive).
pub fn best_f1(scores: &[(f64, bool)]) -> F1Point {
    let pos = scores.iter().filter(|s| s.1).count();
    let mut best = F1Point {
        threshold: f64::NAN,
        precision: 0.0,
        recall: 0.0,
        f1: 0.0,
    };
    if pos == 0 {
        return best;
    }
    let mut v = scores.to_vec();
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut tp = 0usize;
    let mut i = 0;
    while i < v.len() {
        // Take all tied scores together: a threshold cannot split them.
        let mut j = i;
        while j < v.len() && v[j].0 == v[i].0 {
            tp += v[j].1 as usize;
            j += 1;
        }
        let precision = tp as f64 / j as f64;
        let recall = tp as f64 / pos as f64;
        let f1 = if tp > 0 {
            2.0 * precision * recall / (precision + recall)
        } else {
            0.0
        };
        if f1 > best.f1 {
            best = F1Point {
                threshold: v[i].0,
                precision,
                recall,
                f1,
            };
        }
        i = j;
    }
    best
}

/// Label candidates (1 matched, 0 not) and compute metrics for `score`.
pub fn evaluate(
    cands: &mut [Candidate],
    refs: &[RefFeature],
    buffer_m: f64,
    xy_unit_m: f64,
    score_field: &str,
    score: impl Fn(&Candidate) -> f64,
) -> Report {
    let matches = match_candidates(cands, refs, buffer_m / xy_unit_m);
    for (c, m) in cands.iter_mut().zip(&matches) {
        c.label = if m.is_empty() { 0 } else { 1 };
    }
    let mut any = vec![false; refs.len()];
    for m in &matches {
        for &i in m {
            any[i] = true;
        }
    }
    let max_recall = any.iter().filter(|x| **x).count() as f64 / refs.len().max(1) as f64;
    let scored: Vec<(f64, bool)> = cands
        .iter()
        .zip(&matches)
        .map(|(c, m)| (score(c), !m.is_empty()))
        .collect();

    let mut sweep = Vec::new();
    for k in 0..20 {
        let t = k as f64 * 0.05;
        let mut found = vec![false; refs.len()];
        let (mut n, mut tp) = (0, 0);
        for ((s, _), m) in scored.iter().zip(&matches) {
            if *s < t {
                continue;
            }
            n += 1;
            if !m.is_empty() {
                tp += 1;
                for &i in m {
                    found[i] = true;
                }
            }
        }
        let refs_found = found.iter().filter(|x| **x).count();
        let precision = if n > 0 { tp as f64 / n as f64 } else { 0.0 };
        let recall = refs_found as f64 / refs.len().max(1) as f64;
        let fb = |b: f64| {
            let d = b * b * precision + recall;
            if d > 0.0 {
                (1.0 + b * b) * precision * recall / d
            } else {
                0.0
            }
        };
        sweep.push(ThresholdRow {
            threshold: t,
            n_candidates: n,
            true_pos: tp,
            false_pos: n - tp,
            refs_found,
            precision,
            recall,
            f1: fb(1.0),
            f2: fb(2.0),
        });
    }
    let best_f2 = sweep
        .iter()
        .max_by(|a, b| a.f2.total_cmp(&b.f2))
        .cloned()
        .unwrap();
    Report {
        score_field: score_field.to_string(),
        n_candidates: cands.len(),
        n_reference: refs.len(),
        buffer_m,
        max_recall,
        roc_auc: roc_auc(&scored),
        average_precision: average_precision(&scored),
        best_f2,
        sweep,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn best_f1_simple() {
        let s = [(0.9, true), (0.8, true), (0.7, false), (0.1, false)];
        let b = best_f1(&s);
        assert_eq!(b.f1, 1.0);
        assert_eq!(b.threshold, 0.8);
        let s = [(0.9, false), (0.8, true)];
        let b = best_f1(&s);
        assert!((b.f1 - 2.0 / 3.0).abs() < 1e-12);
    }

    #[test]
    fn auc_perfect_and_random() {
        let perfect = vec![(0.9, true), (0.8, true), (0.2, false), (0.1, false)];
        assert!((roc_auc(&perfect) - 1.0).abs() < 1e-12);
        assert!((average_precision(&perfect) - 1.0).abs() < 1e-12);
        let tied = vec![(0.5, true), (0.5, false)];
        assert!((roc_auc(&tied) - 0.5).abs() < 1e-12);
    }

    #[test]
    fn polygon_distance() {
        let sq = Polygon::new(
            LineString::from(vec![
                (0.0, 0.0),
                (10.0, 0.0),
                (10.0, 10.0),
                (0.0, 10.0),
                (0.0, 0.0),
            ]),
            vec![],
        );
        let f = RefFeature {
            geom: RefGeom::Polygons(vec![sq]),
            props: Default::default(),
        };
        assert_eq!(f.distance(&Point::new(5.0, 5.0)), 0.0);
        assert!((f.distance(&Point::new(13.0, 5.0)) - 3.0).abs() < 1e-12);
    }
}
