//! End-to-end detection: DEM tiles in, scored candidates out.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use rayon::prelude::*;

use crate::crs::Converter;
use crate::depressions::{self, DepressionParams, DepressionResult};
use crate::fill::priority_flood_fill;
use crate::geotiff::read_geotiff;
use crate::output::Candidate;
use crate::raster::{Raster, mosaic};
use crate::score;
use crate::terrain::slope_degrees;

#[derive(Default)]
pub struct DetectOptions {
    pub params: DepressionParams,
    /// Metres per elevation unit. `None` uses the file's metadata, then the horizontal unit.
    pub z_unit_m: Option<f64>,
    /// Override the CRS when the GeoTIFF has no EPSG code.
    pub epsg: Option<u32>,
}

pub struct DetectOutput {
    pub candidates: Vec<Candidate>,
    pub dem: Raster<f32>,
    pub result: DepressionResult,
}

/// Read and mosaic DEM tiles, converting elevations to metres.
pub fn load_dem(
    paths: &[PathBuf],
    z_unit_m: Option<f64>,
    epsg: Option<u32>,
) -> Result<Raster<f32>> {
    if paths.is_empty() {
        bail!("no DEM files given");
    }
    let loaded: Vec<_> = paths
        .par_iter()
        .map(|p| read_geotiff(p))
        .collect::<Result<_>>()?;
    let mut z_unit = z_unit_m;
    let mut rasters = Vec::with_capacity(loaded.len());
    for r in loaded {
        let mut raster = r.raster;
        if let Some(e) = epsg {
            raster.georef.epsg = Some(e);
            if let Some(u) = crate::geotiff::epsg_unit_m(e) {
                raster.georef.xy_unit_m = u;
            }
        }
        let zu = z_unit.or(r.z_unit_m).unwrap_or(raster.georef.xy_unit_m);
        z_unit = Some(zu);
        rasters.push(raster);
    }
    let mut dem = mosaic(rasters)?;
    let zu = z_unit.unwrap_or(1.0);
    if (zu - 1.0).abs() > 1e-12 {
        dem.scale(zu as f32);
    }
    Ok(dem)
}

pub fn detect(paths: &[PathBuf], opts: &DetectOptions) -> Result<DetectOutput> {
    let dem = load_dem(paths, opts.z_unit_m, opts.epsg)?;
    detect_dem(dem, opts)
}

pub fn detect_dem(dem: Raster<f32>, opts: &DetectOptions) -> Result<DetectOutput> {
    let (filled, slope) = rayon::join(|| priority_flood_fill(&dem), || slope_degrees(&dem));
    let result = depressions::extract(&dem, &filled, &slope, &opts.params);
    let conv = match dem.georef.epsg {
        Some(e) => Some(Converter::from_epsg(e)?),
        None => None,
    };
    let candidates = result
        .depressions
        .iter()
        .map(|d| {
            let (lon, lat) = match &conv {
                Some(c) => c.to_lonlat(d.pit_x, d.pit_y)?,
                None => (f64::NAN, f64::NAN),
            };
            Ok(Candidate {
                depression: d.clone(),
                scores: score::heuristic(d),
                lon,
                lat,
                label: -1,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(DetectOutput {
        candidates,
        dem,
        result,
    })
}

/// Convenience for tests and callers holding a single path.
pub fn detect_file(path: &Path, opts: &DetectOptions) -> Result<DetectOutput> {
    detect(&[path.to_path_buf()], opts)
}
