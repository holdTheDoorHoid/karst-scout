# Plan: nationwide run and a private cave map

Goal (Michael, 2026-12-14): run the detector on all public LiDAR, above all
USGS 3DEP, and show on one easily viewable map where known caves are, where
suspected caves are, and where the best chances of finding new caves are.
The map stays private: candidate cave locations are sensitive (16 USC 4304,
landowners, vandalism), so nothing with candidate locations goes into this
repository or anywhere public.

## What to run on

* **Where**: karst only. The USGS karst map of the United States (Weary and
  Doctor 2014, carbonate and evaporite karst polygons) restricts the run to
  roughly a fifth of the lower 48. Outside karst, caves are rare (lava tubes,
  talus and sea caves need other models).
* **Data**: 3DEP 1 m DEMs (`prd-tnm` bucket, `StagedProducts/Elevation/1m`,
  10 km UTM tiles, newest project per tile), indexed once with
  `karst fetch-3dep --index`. Where a state has better or newer data (for
  example KyFromAbove in Kentucky, 2 ft DEM plus point clouds), use it.
  Point-cloud features need the 3DEP point clouds (EPT/COPC in the
  `usgs-lidar-public` bucket); that comes after the DEM-only pass.
* **Model**: the terrain-only model travels everywhere. Geology features
  need a national lithology map (USGS State Geologic Map Compilation, SGMC)
  in place of the Kentucky KGS map; context features (distance to mapped
  sinkholes and springs) only exist where states publish those layers.

## Size and cost

Measured here: about 3 s of 4-core time per 2.3 km² window, including
features and scoring, so about 1.3 s per km² on 4 cores.

| | Value |
|---|---|
| Karst area, lower 48 (approx.) | 1.5-2 million km² |
| With 1 m 3DEP coverage (approx.) | most of it |
| Compute | about 2,000-3,000 core-hours |
| Data read | about 5-7 TB of 1 m DEM, free inside AWS us-west-2 |
| Output | top candidates (points) and a 30 m prospectivity grid |

That is too big for this sandbox (4 cores, 25 GB disk) but small for a
cloud batch job: for example a 64-core spot machine in AWS us-west-2 (next
to the data) for 1-2 days, roughly USD 50-150. A Kentucky-sized state takes
about 40 hours on 4 cores, so a single state can run here.

## Pipeline

1. `index`: list 3DEP 1 m tiles once (CSV), intersect with karst polygons.
2. `run-region` (to build): for each 10 km tile, cut 1.5 km windows with a
   100 m margin (so neighbourhood features are right at window edges),
   compute features, score every cell with the model, and write
   * the best local maxima per window (score, rank in window, nearest known
     opening) as FlatGeobuf, and
   * a prospectivity grid: the best score per 30 m cell, as a Cloud
     Optimised GeoTIFF.
   Each tile is independent, so the job restarts and parallelises cleanly.
3. `merge`: one candidates file and one prospectivity mosaic per state.

## The map

Three layers on a topographic or hillshade base:

* **Known caves**: public points only (OpenStreetMap entrances, KGS dye-trace
  caves, swallets and karst windows, show caves).
* **Suspected caves**: the top candidates, coloured by score and labelled
  with their rank in the area, hidden at small scales.
* **Best chances**: the prospectivity grid as a heat map.

Proposed delivery, private by design: a single `karst serve` command that
serves a static MapLibre GL page (BSD licence) and the output files from
Michael's own computer, so nothing leaves it. Alternatives, if he prefers:
a private cloud bucket with signed links, or a private artifact for a
summary map without exact candidate points.

## Open decisions for Michael

1. Where to run the nationwide job (his AWS account, another cloud, or one
   state at a time here).
2. How the map should be shared (only on his computer, or a private link).
