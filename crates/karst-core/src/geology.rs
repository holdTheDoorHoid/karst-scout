//! Bedrock geology as cave-entrance context.
//!
//! Caves form in carbonate rock, and many Kentucky entrances open at the
//! contact where limestone passes under an insoluble cap (the sandstone
//! caprock of the Mammoth Cave plateau, or shale over limestone along valley
//! walls): water sinks at the contact and the cap holds the roof up. So the
//! useful features are whether a cell is on carbonate, how much carbonate is
//! around it, and its signed distance to the carbonate/non-carbonate contact.
//!
//! Polygons come from a lithology map (in Kentucky, the KGS 1:24,000 dominant
//! lithology layer); each is rasterised onto the DEM grid with a scanline
//! even-odd fill.

use rayon::prelude::*;

use crate::entrance::box_mean;
use crate::raster::Raster;

/// Geology features, in the order `features` returns them.
pub const GEO_FEATURES: [&str; 3] = [
    "geo_carbonate",
    "geo_carbonate_frac_100",
    "geo_signed_dist_contact",
];

/// Carbonate weight of a lithology description: 1 for limestone or dolomite,
/// 0.5 for mixed units with carbonate, 0 otherwise (clastics, surficial cover).
pub fn carbonate_weight(lithology: &str) -> f32 {
    let l = lithology.to_ascii_lowercase();
    if l.starts_with("limestone") || l.starts_with("dolomite") {
        1.0
    } else if l.contains("limestone") || l.contains("dolomite") || l.contains("carbonate") {
        0.5
    } else {
        0.0
    }
}

/// A polygon as rings of (x, y) in the raster's map units, with a value.
pub struct ValuedPolygon {
    pub rings: Vec<Vec<(f64, f64)>>,
    pub value: f32,
}

/// Rasterise polygons (later ones win) onto `grid`; cells outside all polygons are NaN.
pub fn rasterise(polys: &[ValuedPolygon], grid: &Raster<f32>) -> Vec<f32> {
    let (w, h) = (grid.width, grid.height);
    let gt = grid.gt;
    let mut out = vec![f32::NAN; w * h];
    for p in polys {
        let (mut ymin, mut ymax) = (f64::INFINITY, f64::NEG_INFINITY);
        for (_, y) in p.rings.iter().flatten() {
            ymin = ymin.min(*y);
            ymax = ymax.max(*y);
        }
        if !ymin.is_finite() {
            continue;
        }
        let r0 = (((gt.origin_y - ymax) / gt.cell_y).floor().max(0.0)) as usize;
        let r1 = (((gt.origin_y - ymin) / gt.cell_y).ceil().max(0.0) as usize).min(h);
        let mut xs = Vec::new();
        for row in r0..r1 {
            let yc = gt.origin_y - (row as f64 + 0.5) * gt.cell_y;
            xs.clear();
            for ring in &p.rings {
                for k in 0..ring.len() {
                    let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
                    if (a.1 > yc) != (b.1 > yc) {
                        xs.push(a.0 + (yc - a.1) / (b.1 - a.1) * (b.0 - a.0));
                    }
                }
            }
            xs.sort_by(f64::total_cmp);
            for pair in xs.chunks(2) {
                if pair.len() < 2 {
                    continue;
                }
                let c0 = ((pair[0] - gt.origin_x) / gt.cell_x - 0.5).ceil().max(0.0) as usize;
                let c1 =
                    (((pair[1] - gt.origin_x) / gt.cell_x - 0.5).floor() + 1.0).max(0.0) as usize;
                for v in &mut out[row * w + c0.min(w)..row * w + c1.min(w)] {
                    *v = p.value;
                }
            }
        }
    }
    out
}

/// Features from a rasterised carbonate weight (NaN where unmapped).
pub fn features(carbonate: &[f32], grid: &Raster<f32>) -> Vec<Vec<f32>> {
    let (w, h) = (grid.width, grid.height);
    let cell = grid.cell_size_m() as f32;
    let frac = box_mean(carbonate, w, h, ((100.0 / cell).round() as usize).max(1));
    // Contact: a cell on carbonate (>= 0.5) next to one that is not.
    let is_carb: Vec<bool> = carbonate.iter().map(|v| *v >= 0.5).collect();
    let mut contact = vec![false; w * h];
    contact.par_chunks_mut(w).enumerate().for_each(|(r, line)| {
        for (c, o) in line.iter_mut().enumerate() {
            let i = r * w + c;
            if carbonate[i].is_nan() {
                continue;
            }
            let mut diff = false;
            for (dc, dr) in [(1isize, 0isize), (0, 1), (-1, 0), (0, -1)] {
                let (cc, rr) = (c as isize + dc, r as isize + dr);
                if cc < 0 || rr < 0 || cc >= w as isize || rr >= h as isize {
                    continue;
                }
                let j = rr as usize * w + cc as usize;
                if !carbonate[j].is_nan() && is_carb[j] != is_carb[i] {
                    diff = true;
                }
            }
            *o = diff;
        }
    });
    let dist = crate::entrance::distance_to(&contact, w, h);
    let signed: Vec<f32> = dist
        .iter()
        .zip(carbonate)
        .zip(&is_carb)
        .map(|((d, v), carb)| {
            if v.is_nan() {
                f32::NAN
            } else {
                let m = (d * cell).min(1000.0);
                if *carb { -m } else { m }
            }
        })
        .collect();
    vec![carbonate.to_vec(), frac, signed]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::{GeoRef, GeoTransform};

    #[test]
    fn square_is_filled_and_contact_signed() {
        let grid = Raster {
            width: 10,
            height: 10,
            data: vec![0f32; 100],
            gt: GeoTransform {
                origin_x: 0.0,
                origin_y: 10.0,
                cell_x: 1.0,
                cell_y: 1.0,
            },
            georef: GeoRef {
                xy_unit_m: 1.0,
                ..Default::default()
            },
            nodata: None,
        };
        let whole = ValuedPolygon {
            rings: vec![vec![(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]],
            value: 0.0,
        };
        let left = ValuedPolygon {
            rings: vec![vec![(0.0, 0.0), (5.0, 0.0), (5.0, 10.0), (0.0, 10.0)]],
            value: 1.0,
        };
        let r = rasterise(&[whole, left], &grid);
        assert_eq!(r[0], 1.0);
        assert_eq!(r[4], 1.0);
        assert_eq!(r[5], 0.0);
        assert_eq!(r[99], 0.0);
        let f = features(&r, &grid);
        assert!(f[2][0] < 0.0, "carbonate side is negative");
        assert!(f[2][9] > 0.0, "cap side is positive");
    }

    #[test]
    fn carbonate_weights() {
        assert_eq!(carbonate_weight("limestone, fine-grained"), 1.0);
        assert_eq!(carbonate_weight("shale and limestone"), 0.5);
        assert_eq!(carbonate_weight("quartzose sandstone"), 0.0);
    }
}
