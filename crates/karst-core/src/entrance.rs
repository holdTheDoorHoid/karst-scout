//! Per-cell terrain features for cave entrances that are not closed depressions:
//! bluff and cliff-base openings, swallets where streams sink, and shafts.
//!
//! The feature set borrows from several fields:
//!
//! * Archaeological LiDAR visualisation: local relief models (Hesse 2010; used
//!   for Maya cave entrances by Moyes and Montgomery 2016, 2019), terrain
//!   openness (Yokoyama, Shirasawa and Pike 2002) and sky-view factor (Zakšek,
//!   Oštir and Kokalj 2011). Negative openness and a low sky-view factor pick
//!   out pits, shafts and overhung cliff-base hollows.
//! * Mine-shaft and planetary pit detection: depth-to-width and steep inner
//!   walls at metre scale (Gallwey et al. 2019 transferred a lunar pit detector
//!   to mine shafts).
//! * Karst hydrology: swallets are where a stream's catchment ends in a pit, so
//!   the D8 flow accumulation reaching a local low point is a feature.
//! * Species distribution modelling: a Kentucky MaxEnt study (Blitch, Sovie and
//!   Tobin 2023, Int. J. Speleology 52(2)) found distance to sinkholes and
//!   springs the strongest predictors of entrances, so context distances are
//!   added per sample from public KGS layers.
//!
//! All neighbourhood sizes are in metres and converted to cells.

use rayon::prelude::*;

use crate::fill::NEIGHBOURS;
use crate::raster::Raster;
use crate::terrain::slope_degrees;

/// Names of the raster features, in the order `compute` stores them.
pub const RASTER_FEATURES: [&str; 27] = [
    "slope",
    "tpi_5",
    "tpi_15",
    "tpi_40",
    "below_max_5",
    "above_min_5",
    "below_max_15",
    "above_min_15",
    "height_above_min_100",
    "below_max_100",
    "neg_open_10",
    "pos_open_10",
    "neg_open_30",
    "pos_open_30",
    "svf_10",
    "curv_3",
    "fill_depth",
    "log_acc",
    "max_log_acc_10",
    "steep_frac_15",
    "dist_cliff",
    "slope_max_5",
    "steep_frac_5",
    "steep_frac_40",
    "min_pos_open_5",
    "max_fill_depth_10",
    "mean_slope_15",
];

/// A stack of feature rasters on the DEM grid.
pub struct FeatureStack {
    pub width: usize,
    pub height: usize,
    pub layers: Vec<Vec<f32>>,
}

impl FeatureStack {
    pub fn row(&self, idx: usize) -> Vec<f64> {
        self.layers.iter().map(|l| l[idx] as f64).collect()
    }
}

/// Average `f` x `f` blocks (ignoring NaN). Keeps the georeferencing.
pub fn downsample(dem: &Raster<f32>, f: usize) -> Raster<f32> {
    if f <= 1 {
        return dem.clone();
    }
    let (w, h) = (dem.width / f, dem.height / f);
    let mut data = vec![f32::NAN; w * h];
    data.par_chunks_mut(w).enumerate().for_each(|(r, line)| {
        for (c, o) in line.iter_mut().enumerate() {
            let (mut s, mut n) = (0.0f64, 0);
            for dr in 0..f {
                for dc in 0..f {
                    let v = dem.data[(r * f + dr) * dem.width + c * f + dc];
                    if !v.is_nan() {
                        s += v as f64;
                        n += 1;
                    }
                }
            }
            if n > 0 {
                *o = (s / n as f64) as f32;
            }
        }
    });
    let mut gt = dem.gt;
    gt.cell_x *= f as f64;
    gt.cell_y *= f as f64;
    Raster {
        width: w,
        height: h,
        data,
        gt,
        georef: dem.georef.clone(),
        nodata: dem.nodata,
    }
}

/// Box mean of radius `r` cells via summed-area tables, ignoring NaN.
pub fn box_mean(z: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let mut s = vec![0f64; (w + 1) * (h + 1)];
    let mut n = vec![0u32; (w + 1) * (h + 1)];
    for row in 0..h {
        let (mut rs, mut rn) = (0f64, 0u32);
        for col in 0..w {
            let v = z[row * w + col];
            if !v.is_nan() {
                rs += v as f64;
                rn += 1;
            }
            let i = (row + 1) * (w + 1) + col + 1;
            s[i] = s[i - (w + 1)] + rs;
            n[i] = n[i - (w + 1)] + rn;
        }
    }
    let mut out = vec![f32::NAN; w * h];
    out.par_chunks_mut(w).enumerate().for_each(|(row, line)| {
        let (r0, r1) = (row.saturating_sub(r), (row + r + 1).min(h));
        for (col, o) in line.iter_mut().enumerate() {
            let (c0, c1) = (col.saturating_sub(r), (col + r + 1).min(w));
            let a = |rr: usize, cc: usize| rr * (w + 1) + cc;
            let sum = s[a(r1, c1)] - s[a(r0, c1)] - s[a(r1, c0)] + s[a(r0, c0)];
            let cnt = n[a(r1, c1)] + n[a(r0, c0)] - n[a(r0, c1)] - n[a(r1, c0)];
            if cnt > 0 {
                *o = (sum / cnt as f64) as f32;
            }
        }
    });
    out
}

/// Separable box max (or min, with `max = false`) of radius `r` cells, ignoring NaN.
pub fn box_extreme(z: &[f32], w: usize, h: usize, r: usize, max: bool) -> Vec<f32> {
    let pick = |a: f32, b: f32| {
        if a.is_nan() {
            b
        } else if b.is_nan() {
            a
        } else if max {
            a.max(b)
        } else {
            a.min(b)
        }
    };
    let mut tmp = vec![f32::NAN; w * h];
    tmp.par_chunks_mut(w).enumerate().for_each(|(row, line)| {
        let src = &z[row * w..(row + 1) * w];
        for (col, o) in line.iter_mut().enumerate() {
            let mut m = f32::NAN;
            for v in &src[col.saturating_sub(r)..(col + r + 1).min(w)] {
                m = pick(m, *v);
            }
            *o = m;
        }
    });
    let mut out = vec![f32::NAN; w * h];
    out.par_chunks_mut(w).enumerate().for_each(|(row, line)| {
        for rr in row.saturating_sub(r)..(row + r + 1).min(h) {
            let src = &tmp[rr * w..(rr + 1) * w];
            for (o, v) in line.iter_mut().zip(src) {
                *o = pick(*o, *v);
            }
        }
    });
    out
}

/// Openness and sky-view factor from 8 horizon scans out to `r` cells.
/// Returns (negative openness, positive openness, sky-view factor), in degrees
/// for openness (Yokoyama et al. 2002) and 0-1 for SVF (Zakšek et al. 2011).
fn openness(z: &[f32], w: usize, h: usize, r: usize, cell_m: f32) -> [Vec<f32>; 3] {
    let mut neg = vec![f32::NAN; w * h];
    let mut pos = vec![f32::NAN; w * h];
    let mut svf = vec![f32::NAN; w * h];
    let rows: Vec<(usize, Vec<[f32; 3]>)> = (0..h)
        .into_par_iter()
        .map(|row| {
            let mut line = vec![[f32::NAN; 3]; w];
            for (col, o) in line.iter_mut().enumerate() {
                let zc = z[row * w + col];
                if zc.is_nan() {
                    continue;
                }
                let (mut sn, mut sp, mut ss, mut nd) = (0f32, 0f32, 0f32, 0);
                for (dc, dr) in NEIGHBOURS {
                    let step = cell_m * ((dc * dc + dr * dr) as f32).sqrt();
                    let (mut hi, mut lo) = (f32::NEG_INFINITY, f32::INFINITY);
                    for k in 1..=r as isize {
                        let (c, rr) = (col as isize + dc * k, row as isize + dr * k);
                        if c < 0 || rr < 0 || c >= w as isize || rr >= h as isize {
                            break;
                        }
                        let v = z[rr as usize * w + c as usize];
                        if v.is_nan() {
                            continue;
                        }
                        let a = ((v - zc) / (step * k as f32)).atan();
                        hi = hi.max(a);
                        lo = lo.min(a);
                    }
                    if hi.is_finite() {
                        let half_pi = std::f32::consts::FRAC_PI_2;
                        sp += half_pi - hi;
                        sn += half_pi + lo;
                        ss += 1.0 - hi.max(0.0).sin();
                        nd += 1;
                    }
                }
                if nd > 0 {
                    let n = nd as f32;
                    *o = [(sn / n).to_degrees(), (sp / n).to_degrees(), ss / n];
                }
            }
            (row, line)
        })
        .collect();
    for (row, line) in rows {
        for (col, v) in line.into_iter().enumerate() {
            let i = row * w + col;
            neg[i] = v[0];
            pos[i] = v[1];
            svf[i] = v[2];
        }
    }
    [neg, pos, svf]
}

/// D8 flow accumulation (cells, including itself) on the unfilled DEM: flow
/// stops in pits, so a swallet collects its stream's catchment.
fn flow_accumulation(z: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut order: Vec<usize> = (0..w * h).filter(|&i| !z[i].is_nan()).collect();
    order.par_sort_unstable_by(|a, b| z[*b].total_cmp(&z[*a]));
    let mut acc = vec![1f32; w * h];
    for &i in &order {
        let (col, row) = ((i % w) as isize, (i / w) as isize);
        let mut best = (0f32, usize::MAX);
        for (dc, dr) in NEIGHBOURS {
            let (c, r) = (col + dc, row + dr);
            if c < 0 || r < 0 || c >= w as isize || r >= h as isize {
                continue;
            }
            let j = r as usize * w + c as usize;
            if z[j].is_nan() {
                continue;
            }
            let drop = (z[i] - z[j]) / ((dc * dc + dr * dr) as f32).sqrt();
            if drop > best.0 {
                best = (drop, j);
            }
        }
        if best.1 != usize::MAX {
            acc[best.1] += acc[i];
        }
    }
    for (a, v) in acc.iter_mut().zip(z) {
        if v.is_nan() {
            *a = f32::NAN;
        }
    }
    acc
}

/// Approximate Euclidean distance (cells) to the nearest `true` cell, two-pass chamfer.
pub fn distance_to(mask: &[bool], w: usize, h: usize) -> Vec<f32> {
    let big = 1e9f32;
    let mut d: Vec<f32> = mask.iter().map(|m| if *m { 0.0 } else { big }).collect();
    let (a, b) = (1.0f32, std::f32::consts::SQRT_2);
    for r in 0..h {
        for c in 0..w {
            let i = r * w + c;
            let mut v = d[i];
            if c > 0 {
                v = v.min(d[i - 1] + a);
            }
            if r > 0 {
                v = v.min(d[i - w] + a);
                if c > 0 {
                    v = v.min(d[i - w - 1] + b);
                }
                if c + 1 < w {
                    v = v.min(d[i - w + 1] + b);
                }
            }
            d[i] = v;
        }
    }
    for r in (0..h).rev() {
        for c in (0..w).rev() {
            let i = r * w + c;
            let mut v = d[i];
            if c + 1 < w {
                v = v.min(d[i + 1] + a);
            }
            if r + 1 < h {
                v = v.min(d[i + w] + a);
                if c + 1 < w {
                    v = v.min(d[i + w + 1] + b);
                }
                if c > 0 {
                    v = v.min(d[i + w - 1] + b);
                }
            }
            d[i] = v;
        }
    }
    d
}

/// Compute all raster features. `dem` and `filled` are in metres on the same grid.
pub fn compute(dem: &Raster<f32>, filled: &Raster<f32>) -> FeatureStack {
    let (w, h) = (dem.width, dem.height);
    let cell = dem.cell_size_m() as f32;
    let cells = |m: f32| ((m / cell).round() as usize).max(1);
    let z = &dem.data;
    let sub = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| x - y).collect::<Vec<f32>>();

    let slope = slope_degrees(dem).data;
    let tpi = |m: f32| sub(z, &box_mean(z, w, h, cells(m)));
    let (tpi_5, tpi_15, tpi_40) = (tpi(5.0), tpi(15.0), tpi(40.0));
    let ext = |m: f32, max: bool| box_extreme(z, w, h, cells(m), max);
    let below_max = |m: f32| sub(&ext(m, true), z);
    let above_min = |m: f32| sub(z, &ext(m, false));
    let [neg10, pos10, svf10] = openness(z, w, h, cells(10.0), cell);
    let [neg30, pos30, _] = openness(z, w, h, cells(30.0), cell);

    let k = cells(3.0);
    let mut curv = vec![f32::NAN; w * h];
    curv.par_chunks_mut(w).enumerate().for_each(|(r, line)| {
        if r < k || r + k >= h {
            return;
        }
        for (c, o) in line.iter_mut().enumerate().take(w - k).skip(k) {
            let i = r * w + c;
            let m = (z[i - k] + z[i + k] + z[i - k * w] + z[i + k * w]) / 4.0;
            *o = (m - z[i]) / (k as f32 * cell).powi(2);
        }
    });

    let fill_depth = sub(&filled.data, z);
    let acc = flow_accumulation(z, w, h);
    let log_acc: Vec<f32> = acc.iter().map(|a| (a * cell * cell).ln()).collect();
    let max_log_acc = box_extreme(&log_acc, w, h, cells(10.0), true);
    let steep: Vec<f32> = slope
        .iter()
        .map(|s| if *s > 40.0 { 1.0 } else { 0.0 })
        .collect();
    let steep_frac = box_mean(&steep, w, h, cells(15.0));
    let cliff: Vec<bool> = slope.iter().map(|s| *s > 55.0).collect();
    let dist_cliff: Vec<f32> = distance_to(&cliff, w, h)
        .into_iter()
        .map(|d| (d * cell).min(500.0))
        .collect();
    let slope_max_5 = box_extreme(&slope, w, h, cells(5.0), true);
    let steep_frac_5 = box_mean(&steep, w, h, cells(5.0));
    let steep_frac_40 = box_mean(&steep, w, h, cells(40.0));
    let min_pos_open_5 = box_extreme(&pos10, w, h, cells(5.0), false);
    let max_fill_depth_10 = box_extreme(&fill_depth, w, h, cells(10.0), true);
    let mean_slope_15 = box_mean(&slope, w, h, cells(15.0));

    let layers = vec![
        slope,
        tpi_5,
        tpi_15,
        tpi_40,
        below_max(5.0),
        above_min(5.0),
        below_max(15.0),
        above_min(15.0),
        above_min(100.0),
        below_max(100.0),
        neg10,
        pos10,
        neg30,
        pos30,
        svf10,
        curv,
        fill_depth,
        log_acc,
        max_log_acc,
        steep_frac,
        dist_cliff,
        slope_max_5,
        steep_frac_5,
        steep_frac_40,
        min_pos_open_5,
        max_fill_depth_10,
        mean_slope_15,
    ];
    debug_assert_eq!(layers.len(), RASTER_FEATURES.len());
    FeatureStack {
        width: w,
        height: h,
        layers,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_filters() {
        let z: Vec<f32> = (0..25).map(|i| i as f32).collect();
        let m = box_mean(&z, 5, 5, 1);
        assert!((m[12] - 12.0).abs() < 1e-5);
        let mx = box_extreme(&z, 5, 5, 1, true);
        assert_eq!(mx[12], 18.0);
        let mn = box_extreme(&z, 5, 5, 1, false);
        assert_eq!(mn[12], 6.0);
    }

    #[test]
    fn pit_has_low_negative_openness_and_collects_flow() {
        // A cone-shaped pit: openness at the bottom is far below 90 degrees.
        let (w, h) = (21, 21);
        let z: Vec<f32> = (0..w * h)
            .map(|i| {
                let (c, r) = ((i % w) as f32 - 10.0, (i / w) as f32 - 10.0);
                (c * c + r * r).sqrt()
            })
            .collect();
        let [neg, pos, svf] = openness(&z, w, h, 8, 1.0);
        let centre = 10 * w + 10;
        assert!(pos[centre] < 50.0, "{}", pos[centre]);
        assert!(svf[centre] < 0.9);
        assert!(neg[centre] > 90.0);
        let acc = flow_accumulation(&z, w, h);
        assert_eq!(acc[centre], (w * h) as f32);
    }

    #[test]
    fn chamfer_distance() {
        let mut m = vec![false; 25];
        m[0] = true;
        let d = distance_to(&m, 5, 5);
        assert!((d[4] - 4.0).abs() < 1e-5);
        assert!((d[24] - 4.0 * std::f32::consts::SQRT_2).abs() < 1e-4);
    }
}
