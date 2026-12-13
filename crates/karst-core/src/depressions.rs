//! Closed-depression extraction and morphometrics.
//!
//! Depressions come from the depression hierarchy (see `hierarchy`): each is the
//! smallest nested depression that is deep and large enough on its own, so the
//! members of a compound sinkhole are reported separately. Each region gets a set of shape, depth and
//! slope attributes in metres. These are the features the scoring stage uses.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::fill::NEIGHBOURS;
use crate::hierarchy;
use crate::raster::Raster;

#[derive(Debug, Clone)]
pub struct DepressionParams {
    /// Fill depth (m) below which a cell is not part of a depression.
    pub depth_eps: f32,
    /// Discard depressions shallower than this (m).
    pub min_depth: f32,
    /// Discard depressions smaller than this (m²).
    pub min_area: f64,
    /// Discard depressions larger than this (m²). Large fills are usually
    /// road embankments, reservoirs or valley-scale artefacts.
    pub max_area: f64,
    /// Slope (degrees) above which a cell counts as a steep wall.
    pub steep_deg: f32,
    /// Radius (m) used to measure how sharply the deepest point drops.
    pub throat_radius_m: f64,
    /// Split a compound depression only when both members are this deep (m)...
    pub split_depth: f32,
    /// ...and at least this share of the compound depression's depth.
    pub split_frac: f32,
}

impl Default for DepressionParams {
    fn default() -> Self {
        Self {
            depth_eps: 0.02,
            min_depth: 0.3,
            min_area: 15.0,
            max_area: 200_000.0,
            steep_deg: 30.0,
            throat_radius_m: 3.0,
            split_depth: 0.5,
            split_frac: 0.25,
        }
    }
}

/// One closed depression and its attributes. Lengths in m, areas in m², volumes in m³.
#[derive(Debug, Clone, Serialize)]
pub struct Depression {
    pub id: u32,
    pub n_cells: usize,
    pub area_m2: f64,
    pub perimeter_m: f64,
    /// 1 for a disc, lower for irregular outlines (corrected for raster staircase).
    pub circularity: f64,
    /// Ratio of long to short axis from second moments (1 = round).
    pub elongation: f64,
    /// Long-axis azimuth, degrees clockwise from grid north, 0 to 180.
    pub orientation_deg: f64,
    pub eq_diameter_m: f64,
    pub max_depth_m: f64,
    pub mean_depth_m: f64,
    pub volume_m3: f64,
    pub depth_diameter_ratio: f64,
    /// Elevation of the spill point (m, in the DEM's vertical datum).
    pub spill_z_m: f64,
    pub pit_z_m: f64,
    /// Depth at the pit of the largest enclosing depression (fill depth). Larger than
    /// `max_depth_m` when this sinkhole sits inside a bigger compound depression.
    pub outer_depth_m: f64,
    pub mean_slope_deg: f64,
    pub p90_slope_deg: f64,
    /// Share of cells steeper than `steep_deg`.
    pub steep_frac: f64,
    /// Share of cells within 1 cm of the lowest elevation: high for ponds
    /// (hydro-flattened water) and flat-floored artificial basins.
    pub flat_floor_frac: f64,
    /// Mean slope of the ring of cells just outside the depression.
    pub rim_slope_deg: f64,
    /// Depth at the deepest cell minus mean depth `throat_radius_m` away:
    /// a sharp, narrow drop is what an open throat or shaft looks like.
    pub throat_drop_m: f64,
    /// True when the depression touches the raster edge or nodata, so it may be cut off.
    pub truncated: bool,
    pub pit_x: f64,
    pub pit_y: f64,
    pub centroid_x: f64,
    pub centroid_y: f64,
    #[serde(skip)]
    pub cells: Vec<usize>,
}

pub struct DepressionResult {
    pub depressions: Vec<Depression>,
    /// Depression id per cell, 0 outside kept depressions.
    pub labels: Raster<u32>,
    /// Fill depth in metres (NaN for nodata).
    pub depth: Raster<f32>,
}

fn percentile(v: &mut [f32], p: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    let k = ((v.len() - 1) as f64 * p).round() as usize;
    v[k] as f64
}

/// Find and measure depressions. `dem` and `filled` must be in metres vertically.
pub fn extract(
    dem: &Raster<f32>,
    filled: &Raster<f32>,
    slope: &Raster<f32>,
    p: &DepressionParams,
) -> DepressionResult {
    let (w, h) = (dem.width, dem.height);
    let cell_m = dem.cell_size_m();
    let cell_area = dem.cell_area_m2();
    let throat_k = (p.throat_radius_m / cell_m).round().max(1.0) as isize;

    // Nested depressions: pick the smallest that are deep and large enough on their own.
    let hy = hierarchy::build(dem);
    let sel = hy.select(&hierarchy::SelectParams {
        min_depth: p.min_depth,
        min_cells: (p.min_area / cell_area).ceil().max(1.0) as u64,
        max_cells: (p.max_area / cell_area).floor() as u64,
        split_depth: p.split_depth,
        split_frac: p.split_frac,
    });
    let mut groups: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    let mut depth: Vec<f32> = dem
        .data
        .iter()
        .map(|z| if z.is_nan() { f32::NAN } else { 0.0 })
        .collect();
    for (i, &l) in hy.leaf.iter().enumerate() {
        if l == u32::MAX || l == hierarchy::OCEAN {
            continue;
        }
        if let Some(n) = hierarchy::lowest_submerging(&hy.nodes, l, dem.data[i]) {
            let s = sel[n as usize];
            if s != u32::MAX {
                let d = hy.nodes[s as usize].spill - dem.data[i];
                if d > p.depth_eps {
                    depth[i] = d;
                    groups.entry(s).or_default().push(i);
                }
            }
        }
    }

    let mut labels = vec![0u32; w * h];
    let mut out = Vec::new();
    for (node, cells) in groups {
        let area = cells.len() as f64 * cell_area;
        if area < p.min_area || area > p.max_area {
            continue;
        }
        let (mut maxd, mut sumd, mut pit) = (0.0f32, 0.0f64, cells[0]);
        for &i in &cells {
            let d = depth[i];
            sumd += d as f64;
            if d > maxd {
                maxd = d;
                pit = i;
            }
        }
        if maxd < p.min_depth {
            continue;
        }
        let truncated = cells.iter().any(|&i| {
            let (c, r) = (i % w, i / w);
            c == 0
                || r == 0
                || c == w - 1
                || r == h - 1
                || NEIGHBOURS.iter().any(|(dx, dy)| {
                    let j = (r as isize + dy) as usize * w + (c as isize + dx) as usize;
                    dem.data[j].is_nan()
                })
        });
        let id = out.len() as u32 + 1;
        for &i in &cells {
            labels[i] = id;
        }
        let spill = hy.nodes[node as usize].spill;
        out.push(measure(
            id, cells, truncated, pit, maxd, sumd, spill, dem, filled, slope, &depth, &labels, p,
            throat_k,
        ));
    }

    DepressionResult {
        depressions: out,
        labels: Raster {
            data: labels,
            ..Raster::new_like(dem, 0u32)
        },
        depth: Raster {
            data: depth,
            nodata: Some(f64::NAN),
            ..dem.clone_header()
        },
    }
}

#[allow(clippy::too_many_arguments)]
fn measure(
    id: u32,
    cells: Vec<usize>,
    truncated: bool,
    pit: usize,
    maxd: f32,
    sumd: f64,
    spill: f32,
    dem: &Raster<f32>,
    filled: &Raster<f32>,
    slope: &Raster<f32>,
    depth: &[f32],
    labels: &[u32],
    p: &DepressionParams,
    throat_k: isize,
) -> Depression {
    let (w, h) = (dem.width, dem.height);
    let cell_m = dem.cell_size_m();
    let cell_area = dem.cell_area_m2();
    let n = cells.len();
    let area = n as f64 * cell_area;

    // Centroid and second moments in cell units.
    let (mut sc, mut sr) = (0.0f64, 0.0f64);
    for &i in &cells {
        sc += (i % w) as f64;
        sr += (i / w) as f64;
    }
    let (mc, mr) = (sc / n as f64, sr / n as f64);
    let (mut cxx, mut cyy, mut cxy) = (0.0f64, 0.0f64, 0.0f64);
    for &i in &cells {
        let dx = (i % w) as f64 - mc;
        let dy = (i / w) as f64 - mr;
        cxx += dx * dx;
        cyy += dy * dy;
        cxy += dx * dy;
    }
    cxx = cxx / n as f64 + 1.0 / 12.0;
    cyy = cyy / n as f64 + 1.0 / 12.0;
    cxy /= n as f64;
    let tr = cxx + cyy;
    let det = cxx * cyy - cxy * cxy;
    let disc = (tr * tr / 4.0 - det).max(0.0).sqrt();
    let (l1, l2) = (tr / 2.0 + disc, (tr / 2.0 - disc).max(1e-9));
    let elongation = (l1 / l2).sqrt();
    // Axis angle in the image frame (rows grow southward), converted to azimuth.
    let theta = 0.5 * (2.0 * cxy).atan2(cxx - cyy); // from +col (east) toward +row (south)
    let mut orientation = 90.0 + theta.to_degrees();
    orientation = orientation.rem_euclid(180.0);

    // Perimeter (4-neighbour faces), slopes, flat floor, rim ring.
    let mut faces = 0usize;
    let mut slopes = Vec::with_capacity(n);
    let pit_z = dem.data[pit];
    let mut flat = 0usize;
    let mut rim_sum = 0.0f64;
    let mut rim_n = 0usize;
    let mut rim_seen = std::collections::HashSet::new();
    for &i in &cells {
        let (c, r) = ((i % w) as isize, (i / w) as isize);
        for (dx, dy) in [(1isize, 0isize), (-1, 0), (0, 1), (0, -1)] {
            let (nc, nr) = (c + dx, r + dy);
            let outside = nc < 0
                || nr < 0
                || nc >= w as isize
                || nr >= h as isize
                || labels[nr as usize * w + nc as usize] != id;
            if outside {
                faces += 1;
                if nc >= 0 && nr >= 0 && nc < w as isize && nr < h as isize {
                    let j = nr as usize * w + nc as usize;
                    let s = slope.data[j];
                    if !s.is_nan() && rim_seen.insert(j) {
                        rim_sum += s as f64;
                        rim_n += 1;
                    }
                }
            }
        }
        let s = slope.data[i];
        if !s.is_nan() {
            slopes.push(s);
        }
        if (dem.data[i] - pit_z).abs() <= 0.01 {
            flat += 1;
        }
    }
    let perimeter = faces as f64 * cell_m;
    // A rasterised disc of radius r has ~8r of 4-connected edge, so 4πA/P² tends to
    // π²/16 for discs; rescale so discs score ~1.
    let circularity = ((4.0 * std::f64::consts::PI * area / (perimeter * perimeter))
        / (std::f64::consts::PI.powi(2) / 16.0))
        .min(1.0);
    let steep = slopes.iter().filter(|s| **s > p.steep_deg).count();
    let mean_slope = slopes.iter().map(|s| *s as f64).sum::<f64>() / slopes.len().max(1) as f64;
    let p90 = percentile(&mut slopes, 0.9);

    // Throat: deepest cell vs the ring at throat_k cells.
    let (pc, pr) = ((pit % w) as isize, (pit / w) as isize);
    let (mut ring_sum, mut ring_n) = (0.0f64, 0usize);
    for dy in -throat_k..=throat_k {
        for dx in -throat_k..=throat_k {
            if dx.abs().max(dy.abs()) != throat_k {
                continue;
            }
            let (nc, nr) = (pc + dx, pr + dy);
            if nc < 0 || nr < 0 || nc >= w as isize || nr >= h as isize {
                continue;
            }
            let d = depth[nr as usize * w + nc as usize];
            if !d.is_nan() {
                ring_sum += d.max(0.0) as f64;
                ring_n += 1;
            }
        }
    }
    let throat_drop = if ring_n > 0 {
        maxd as f64 - ring_sum / ring_n as f64
    } else {
        0.0
    };

    let eq_diam = 2.0 * (area / std::f64::consts::PI).sqrt();
    let (pit_x, pit_y) = dem.gt.cell_center((pit % w) as f64, (pit / w) as f64);
    let (cx, cy) = dem.gt.cell_center(mc, mr);
    Depression {
        id,
        n_cells: n,
        area_m2: area,
        perimeter_m: perimeter,
        circularity,
        elongation,
        orientation_deg: orientation,
        eq_diameter_m: eq_diam,
        max_depth_m: maxd as f64,
        mean_depth_m: sumd / n as f64,
        volume_m3: sumd * cell_area,
        depth_diameter_ratio: maxd as f64 / eq_diam,
        spill_z_m: spill as f64,
        outer_depth_m: (filled.data[pit] - pit_z) as f64,
        pit_z_m: pit_z as f64,
        mean_slope_deg: mean_slope,
        p90_slope_deg: p90,
        steep_frac: steep as f64 / n as f64,
        flat_floor_frac: flat as f64 / n as f64,
        rim_slope_deg: if rim_n > 0 {
            rim_sum / rim_n as f64
        } else {
            0.0
        },
        throat_drop_m: throat_drop,
        truncated,
        pit_x,
        pit_y,
        centroid_x: cx,
        centroid_y: cy,
        cells,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fill::priority_flood_fill;
    use crate::raster::{GeoRef, GeoTransform};
    use crate::terrain::slope_degrees;

    /// A 60x60 plane at 100 m with a conical sinkhole of radius 10 cells, 5 m deep.
    fn cone() -> Raster<f32> {
        let n = 60;
        let mut data = vec![100.0f32; n * n];
        for r in 0..n {
            for c in 0..n {
                let d = (((c as f32 - 30.0).powi(2) + (r as f32 - 30.0).powi(2)).sqrt()) / 10.0;
                if d < 1.0 {
                    data[r * n + c] = 100.0 - 5.0 * (1.0 - d);
                }
            }
        }
        Raster {
            width: n,
            height: n,
            data,
            gt: GeoTransform {
                origin_x: 0.0,
                origin_y: 60.0,
                cell_x: 1.0,
                cell_y: 1.0,
            },
            georef: GeoRef {
                xy_unit_m: 1.0,
                ..Default::default()
            },
            nodata: None,
        }
    }

    #[test]
    fn finds_cone() {
        let dem = cone();
        let filled = priority_flood_fill(&dem);
        let slope = slope_degrees(&dem);
        let res = extract(&dem, &filled, &slope, &DepressionParams::default());
        assert_eq!(res.depressions.len(), 1);
        let d = &res.depressions[0];
        assert!(
            (d.max_depth_m - 5.0).abs() < 0.01,
            "depth {}",
            d.max_depth_m
        );
        // Area close to π·10² with the 2 cm threshold trimming the rim.
        assert!(d.area_m2 > 280.0 && d.area_m2 < 320.0, "area {}", d.area_m2);
        assert!(d.circularity > 0.85, "circularity {}", d.circularity);
        assert!(d.elongation < 1.1);
        assert!(!d.truncated);
        assert!((d.pit_x - 30.5).abs() < 1e-9 && (d.pit_y - 29.5).abs() < 1e-9);
        // 0.5 m per cell slope: ~26.6 degrees.
        assert!(
            (d.mean_slope_deg - 26.6).abs() < 3.0,
            "slope {}",
            d.mean_slope_deg
        );
        assert!(d.flat_floor_frac < 0.05);
    }

    #[test]
    fn compound_sinkhole_is_split_and_floor_pits_are_not() {
        // Two 5 m cones whose rims overlap, plus a 0.4 m pit on the floor of the first.
        let n = 80;
        let mut data = vec![100.0f32; n * n];
        for r in 0..n {
            for c in 0..n {
                let mut z = 100.0f32;
                for (cx, cy) in [(30.0f32, 40.0f32), (48.0, 40.0)] {
                    let d = ((c as f32 - cx).powi(2) + (r as f32 - cy).powi(2)).sqrt() / 10.0;
                    if d < 1.0 {
                        z = z.min(100.0 - 5.0 * (1.0 - d));
                    }
                }
                data[r * n + c] = z;
            }
        }
        data[40 * n + 27] -= 0.4;
        let dem = Raster {
            width: n,
            height: n,
            data,
            gt: GeoTransform {
                origin_x: 0.0,
                origin_y: 80.0,
                cell_x: 1.0,
                cell_y: 1.0,
            },
            georef: GeoRef {
                xy_unit_m: 1.0,
                ..Default::default()
            },
            nodata: None,
        };
        let filled = priority_flood_fill(&dem);
        let slope = slope_degrees(&dem);
        let res = extract(&dem, &filled, &slope, &DepressionParams::default());
        assert_eq!(
            res.depressions.len(),
            2,
            "{:?}",
            res.depressions
                .iter()
                .map(|d| d.max_depth_m)
                .collect::<Vec<_>>()
        );
        for d in &res.depressions {
            // Each member spills at the shared saddle (~4.1 m above its floor), and
            // sits inside the deeper compound depression.
            assert!(d.max_depth_m > 3.5, "depth {}", d.max_depth_m);
            assert!(d.outer_depth_m >= d.max_depth_m);
        }
    }

    #[test]
    fn shallow_and_tiny_are_dropped() {
        let mut dem = cone();
        for v in &mut dem.data {
            *v = 100.0 - (100.0 - *v) * 0.04; // 0.2 m deep
        }
        let filled = priority_flood_fill(&dem);
        let slope = slope_degrees(&dem);
        let res = extract(&dem, &filled, &slope, &DepressionParams::default());
        assert!(res.depressions.is_empty());
    }
}
