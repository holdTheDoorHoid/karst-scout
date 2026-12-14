//! Point-cloud evidence for cave openings, binned onto a DEM grid.
//!
//! Bare-earth DEMs interpolate across what the laser could not reach, so a
//! cave mouth, shaft or overhang often looks like ordinary slope. The point
//! cloud keeps the evidence:
//!
//! * no ground returns in a patch (a dark or deep hole, an overhang),
//! * returns below the interpolated ground (from inside an opening),
//! * low-noise returns (ASPRS class 7), which classification routines assign
//!   to points far below their neighbours; Herley et al. found clusters of
//!   noise-classified points a reliable cue for open mine shafts,
//! * intensity relative to the surroundings (`v / local mean - 1`; dark, wet or
//!   shadowed rock is negative).
//!
//! Reads LAS/LAZ/COPC with the `las` crate (MIT) and `laz` (Apache-2.0).

use std::path::Path;

use anyhow::{Context, Result};
use las::Reader;

use crate::raster::Raster;

/// Per-cell point-cloud features, in the order `features` returns them.
pub const PC_FEATURES: [&str; 6] = [
    "pc_ground_density",
    "pc_ground_frac",
    "pc_void_frac_5",
    "pc_below_5",
    "pc_lownoise_10",
    "pc_intensity_rel_15",
];

/// Counts gathered per cell from one file.
struct Counts {
    all: Vec<u32>,
    ground: Vec<u32>,
    below: Vec<u32>,
    lownoise: Vec<u32>,
    int_sum: Vec<f64>,
}

/// Bin a point cloud onto the grid of `dem` (elevations in metres; point x/y
/// in the DEM's CRS and units) and compute the features. `z_to_m` converts
/// point z to metres; returns more than `below_m` under the DEM count as
/// below-ground.
pub fn features(
    path: &Path,
    dem: &Raster<f32>,
    z_to_m: f64,
    below_m: f32,
) -> Result<Vec<Vec<f32>>> {
    let mut reader =
        Reader::from_path(path).with_context(|| format!("opening {}", path.display()))?;
    let pts = reader
        .read_all()
        .with_context(|| format!("reading {}", path.display()))?;
    let (w, h) = (dem.width, dem.height);
    let mut c = Counts {
        all: vec![0; w * h],
        ground: vec![0; w * h],
        below: vec![0; w * h],
        lownoise: vec![0; w * h],
        int_sum: vec![0.0; w * h],
    };
    for p in pts.points() {
        let p = p?;
        let (col, row) = dem.gt.to_cell(p.x, p.y);
        if col < 0.0 || row < 0.0 || col >= w as f64 || row >= h as f64 {
            continue;
        }
        let i = row as usize * w + col as usize;
        let class = u8::from(p.classification);
        let z = (p.z * z_to_m) as f32;
        if class == 7 {
            c.lownoise[i] += 1;
        }
        if class == 7 || class == 18 {
            if class == 7 && z < dem.data[i] - below_m {
                c.below[i] += 1;
            }
            continue;
        }
        c.all[i] += 1;
        c.int_sum[i] += p.intensity as f64;
        if class == 2 {
            c.ground[i] += 1;
        }
        if z < dem.data[i] - below_m {
            c.below[i] += 1;
        }
    }
    let cell_m = dem.cell_size_m() as f32;
    let cells = |m: f32| ((m / cell_m).round() as usize).max(1);
    let area = cell_m * cell_m;
    let valid: Vec<bool> = dem.data.iter().map(|v| !v.is_nan()).collect();
    let nan_unless = |v: Vec<f32>| -> Vec<f32> {
        v.into_iter()
            .zip(&valid)
            .map(|(x, ok)| if *ok { x } else { f32::NAN })
            .collect()
    };
    let ground_density: Vec<f32> = c.ground.iter().map(|g| *g as f32 / area).collect();
    let ground_frac: Vec<f32> = c
        .ground
        .iter()
        .zip(&c.all)
        .map(|(g, a)| if *a == 0 { 0.0 } else { *g as f32 / *a as f32 })
        .collect();
    let void: Vec<f32> = c
        .ground
        .iter()
        .map(|g| if *g == 0 { 1.0 } else { 0.0 })
        .collect();
    let below: Vec<f32> = c.below.iter().map(|b| *b as f32).collect();
    let lownoise: Vec<f32> = c.lownoise.iter().map(|b| *b as f32).collect();
    let intensity: Vec<f32> = c
        .int_sum
        .iter()
        .zip(&c.all)
        .map(|(s, a)| {
            if *a == 0 {
                f32::NAN
            } else {
                (*s / *a as f64) as f32
            }
        })
        .collect();
    let int_local = crate::entrance::box_mean(&intensity, w, h, cells(15.0));
    let int_rel: Vec<f32> = intensity
        .iter()
        .zip(&int_local)
        .map(|(v, m)| {
            if v.is_nan() || m.is_nan() || *m <= 0.0 {
                0.0
            } else {
                v / m - 1.0
            }
        })
        .collect();
    let per_m2 = |v: Vec<f32>| v.into_iter().map(|x| x / area).collect::<Vec<f32>>();
    Ok(vec![
        nan_unless(ground_density),
        nan_unless(ground_frac),
        nan_unless(crate::entrance::box_mean(&void, w, h, cells(5.0))),
        nan_unless(per_m2(crate::entrance::box_mean(&below, w, h, cells(5.0)))),
        nan_unless(per_m2(crate::entrance::box_mean(
            &lownoise,
            w,
            h,
            cells(10.0),
        ))),
        nan_unless(int_rel),
    ])
}
