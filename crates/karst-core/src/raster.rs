//! In-memory raster grid with a north-up affine geotransform.

use anyhow::{Result, bail};

/// North-up geotransform: `x = origin_x + col * cell_x`, `y = origin_y - row * cell_y`.
/// Coordinates refer to the outer corner of the top-left cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GeoTransform {
    pub origin_x: f64,
    pub origin_y: f64,
    pub cell_x: f64,
    pub cell_y: f64,
}

impl GeoTransform {
    /// Centre of cell (col, row) in map units.
    pub fn cell_center(&self, col: f64, row: f64) -> (f64, f64) {
        (
            self.origin_x + (col + 0.5) * self.cell_x,
            self.origin_y - (row + 0.5) * self.cell_y,
        )
    }

    /// Fractional (col, row) of a map coordinate.
    pub fn to_cell(&self, x: f64, y: f64) -> (f64, f64) {
        (
            (x - self.origin_x) / self.cell_x,
            (self.origin_y - y) / self.cell_y,
        )
    }
}

/// Georeferencing carried with a raster so outputs can be written in the same CRS.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GeoRef {
    /// EPSG code of the projected (or geographic) CRS, when known.
    pub epsg: Option<u32>,
    /// Raw GeoKeyDirectory, written back unchanged into output GeoTIFFs.
    pub geokeys: Option<Vec<u16>>,
    pub geo_ascii: Option<String>,
    pub geo_double: Option<Vec<f64>>,
    /// Metres per horizontal map unit (0.3048006096 for US survey feet).
    pub xy_unit_m: f64,
}

#[derive(Debug, Clone)]
pub struct Raster<T> {
    pub width: usize,
    pub height: usize,
    pub data: Vec<T>,
    pub gt: GeoTransform,
    pub georef: GeoRef,
    pub nodata: Option<f64>,
}

impl<T: Copy> Raster<T> {
    pub fn new_like<U>(other: &Raster<U>, fill: T) -> Raster<T> {
        Raster {
            width: other.width,
            height: other.height,
            data: vec![fill; other.width * other.height],
            gt: other.gt,
            georef: other.georef.clone(),
            nodata: None,
        }
    }

    #[inline]
    pub fn idx(&self, col: usize, row: usize) -> usize {
        row * self.width + col
    }

    #[inline]
    pub fn get(&self, col: usize, row: usize) -> T {
        self.data[row * self.width + col]
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// Cell area in square metres.
    pub fn cell_area_m2(&self) -> f64 {
        self.gt.cell_x * self.gt.cell_y * self.georef.xy_unit_m * self.georef.xy_unit_m
    }

    /// Cell width in metres.
    pub fn cell_size_m(&self) -> f64 {
        self.gt.cell_x * self.georef.xy_unit_m
    }
}

impl Raster<f32> {
    /// Replace the nodata value with NaN so later steps only test `is_nan`.
    /// Copy of the window starting at (`col0`, `row0`), clipped to the raster.
    pub fn crop(&self, col0: usize, row0: usize, w: usize, h: usize) -> Raster<f32> {
        let c1 = (col0 + w).min(self.width);
        let r1 = (row0 + h).min(self.height);
        let (c0, r0) = (col0.min(c1), row0.min(r1));
        let mut data = Vec::with_capacity((c1 - c0) * (r1 - r0));
        for r in r0..r1 {
            data.extend_from_slice(&self.data[r * self.width + c0..r * self.width + c1]);
        }
        let mut gt = self.gt;
        gt.origin_x += c0 as f64 * gt.cell_x;
        gt.origin_y -= r0 as f64 * gt.cell_y;
        Raster {
            width: c1 - c0,
            height: r1 - r0,
            data,
            gt,
            georef: self.georef.clone(),
            nodata: self.nodata,
        }
    }

    pub fn nodata_to_nan(&mut self) {
        if let Some(nd) = self.nodata {
            let nd = nd as f32;
            for v in &mut self.data {
                if *v == nd || *v < -1.0e30 {
                    *v = f32::NAN;
                }
            }
        }
        self.nodata = Some(f64::NAN);
    }

    /// Multiply every valid value by `factor` (for example feet to metres).
    pub fn scale(&mut self, factor: f32) {
        for v in &mut self.data {
            *v *= factor;
        }
    }
}

/// Mosaic rasters that share a CRS, cell size and grid alignment into one raster.
/// Gaps are NaN. Later inputs overwrite earlier ones where they overlap.
pub fn mosaic(rasters: Vec<Raster<f32>>) -> Result<Raster<f32>> {
    let Some(first) = rasters.first() else {
        bail!("no rasters to mosaic")
    };
    if rasters.len() == 1 {
        return Ok(rasters.into_iter().next().unwrap());
    }
    let (cx, cy) = (first.gt.cell_x, first.gt.cell_y);
    let mut minx = f64::INFINITY;
    let mut maxx = f64::NEG_INFINITY;
    let mut miny = f64::INFINITY;
    let mut maxy = f64::NEG_INFINITY;
    for r in &rasters {
        // Relative tolerance: some tiles carry float noise in the pixel size
        // (2.000000068 or even 1.99979 ft against 2.0), under a cell over a tile.
        if (r.gt.cell_x - cx).abs() > 5e-4 * cx.abs() || (r.gt.cell_y - cy).abs() > 5e-4 * cy.abs()
        {
            bail!("mosaic inputs have different cell sizes");
        }
        if r.georef.epsg != first.georef.epsg {
            bail!("mosaic inputs have different CRS");
        }
        minx = minx.min(r.gt.origin_x);
        maxy = maxy.max(r.gt.origin_y);
        maxx = maxx.max(r.gt.origin_x + r.width as f64 * cx);
        miny = miny.min(r.gt.origin_y - r.height as f64 * cy);
    }
    let width = ((maxx - minx) / cx).round() as usize;
    let height = ((maxy - miny) / cy).round() as usize;
    let gt = GeoTransform {
        origin_x: minx,
        origin_y: maxy,
        cell_x: cx,
        cell_y: cy,
    };
    let mut out = Raster {
        width,
        height,
        data: vec![f32::NAN; width * height],
        gt,
        georef: first.georef.clone(),
        nodata: Some(f64::NAN),
    };
    for r in &rasters {
        let c0 = (r.gt.origin_x - minx) / cx;
        let r0 = (maxy - r.gt.origin_y) / cy;
        if (c0 - c0.round()).abs() > 0.05 || (r0 - r0.round()).abs() > 0.05 {
            bail!("mosaic inputs are not aligned to the same grid");
        }
        let (c0, r0) = (c0.round() as usize, r0.round() as usize);
        for row in 0..r.height {
            let src = &r.data[row * r.width..(row + 1) * r.width];
            let dst_start = (r0 + row) * width + c0;
            for (d, s) in out.data[dst_start..dst_start + r.width].iter_mut().zip(src) {
                if !s.is_nan() {
                    *d = *s;
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(ox: f64, oy: f64, v: f32) -> Raster<f32> {
        Raster {
            width: 2,
            height: 2,
            data: vec![v; 4],
            gt: GeoTransform {
                origin_x: ox,
                origin_y: oy,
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
    fn mosaic_places_tiles() {
        let m = mosaic(vec![
            tile(0.0, 2.0, 1.0),
            tile(2.0, 2.0, 2.0),
            tile(0.0, 0.0, 3.0),
        ])
        .unwrap();
        assert_eq!((m.width, m.height), (4, 4));
        assert_eq!(m.get(0, 0), 1.0);
        assert_eq!(m.get(3, 1), 2.0);
        assert_eq!(m.get(1, 3), 3.0);
        assert!(m.get(3, 3).is_nan());
    }
}
