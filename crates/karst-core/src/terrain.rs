//! Terrain derivatives.

use rayon::prelude::*;

use crate::raster::Raster;

/// Slope in degrees (Horn 1981). `dem` must be in metres vertically;
/// horizontal spacing comes from the raster's cell size and unit.
/// Edge and nodata-adjacent cells use the centre value in place of missing neighbours.
pub fn slope_degrees(dem: &Raster<f32>) -> Raster<f32> {
    let (w, h) = (dem.width, dem.height);
    let dx = dem.cell_size_m() as f32;
    let dy = (dem.gt.cell_y * dem.georef.xy_unit_m) as f32;
    let mut out = vec![f32::NAN; w * h];
    out.par_chunks_mut(w).enumerate().for_each(|(row, line)| {
        for (col, o) in line.iter_mut().enumerate() {
            let zc = dem.data[row * w + col];
            if zc.is_nan() {
                continue;
            }
            let z = |c: isize, r: isize| -> f32 {
                let (c2, r2) = (col as isize + c, row as isize + r);
                if c2 < 0 || r2 < 0 || c2 >= w as isize || r2 >= h as isize {
                    return zc;
                }
                let v = dem.data[r2 as usize * w + c2 as usize];
                if v.is_nan() { zc } else { v }
            };
            let dzdx = ((z(1, -1) + 2.0 * z(1, 0) + z(1, 1))
                - (z(-1, -1) + 2.0 * z(-1, 0) + z(-1, 1)))
                / (8.0 * dx);
            let dzdy = ((z(-1, 1) + 2.0 * z(0, 1) + z(1, 1))
                - (z(-1, -1) + 2.0 * z(0, -1) + z(1, -1)))
                / (8.0 * dy);
            *o = (dzdx * dzdx + dzdy * dzdy).sqrt().atan().to_degrees();
        }
    });
    Raster {
        data: out,
        nodata: Some(f64::NAN),
        ..dem.clone_header()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::{GeoRef, GeoTransform};

    #[test]
    fn plane_slope() {
        // z rises 1 m per 1 m cell eastwards: 45 degrees.
        let w = 5;
        let data: Vec<f32> = (0..25).map(|i| (i % w) as f32).collect();
        let r = Raster {
            width: 5,
            height: 5,
            data,
            gt: GeoTransform {
                origin_x: 0.0,
                origin_y: 0.0,
                cell_x: 1.0,
                cell_y: 1.0,
            },
            georef: GeoRef {
                xy_unit_m: 1.0,
                ..Default::default()
            },
            nodata: None,
        };
        let s = slope_degrees(&r);
        assert!((s.get(2, 2) - 45.0).abs() < 1e-4);
    }
}
