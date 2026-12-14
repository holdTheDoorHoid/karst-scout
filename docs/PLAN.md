# Build plan

Status as of 2026-12-13. Decisions so far: Kentucky and Tennessee first;
permissive licence (MIT or Apache-2.0, so no GPL crates); pure Rust, no GDAL;
sinkholes first, then cave entrances; public data only (no cave survey access),
so the cave score is a ranking validated against public records.

## Stage 1: sinkholes (in progress)

| Step | State |
|---|---|
| GeoTIFF/COG reader and writer, CRS via EPSG + proj4rs | Done |
| KyFromAbove tile downloader (`fetch-ky`) | Done |
| Priority-Flood fill, slope | Done |
| Depression hierarchy with compound-sinkhole splitting | Done, split rule needs tuning against labels |
| Morphometrics (about 20 attributes) | Done |
| Rule-based `sinkhole_score` and `cave_score` | Done (v0 baseline) |
| Validation: precision, recall, F1/F2, ROC AUC, AP | Done, needs reference data |
| Random forest with spatial-block CV | Done, needs labels |
| Validate on KGS LiDAR sinkholes in 3-5 KY counties | Blocked: `kgs.uky.edu` not reachable from the build environment |
| Benchmark against Zhu et al. 2020 (AUC 0.95, F1 0.78) | Classifier done on the paper's own attribute table: AUC 0.94, F1 0.77 (see VALIDATION.md). Full pipeline benchmark waits on KGS labels |
| County hold-out test, then a second region (TN, 3DEP 1 m) | Next |

## Stage 2: cave entrance likelihood

First version done 2026-12-14: per-cell model in `docs/ENTRANCES.md`
(openness, local relief, hydrology, bluff and context features; spatial CV on
1,372 public openings). The list below is the remaining roadmap.

Features beyond the sinkhole stage:

* Throat geometry: sharp drop at the pit, steep inner walls, depth/diameter.
* Sky-view factor and local relief model around the pit (port from RVT_py, Apache-2.0).
* Hydrology: sinking streams (a channel that ends in the depression), springs downslope.
* Geology: carbonate bedrock (USGS karst map), distance to mapped faults, bluff lines.
* Point-cloud evidence: missing ground returns or very low point density at the pit
  (open shafts often show as voids), from 3DEP COPC/EPT.

Validation with public data only: OpenStreetMap `natural=cave_entrance`
points (ODbL) and published, already-public caves (show caves, park caves).
Report hit rate in the top-k ranked candidates per area rather than a
probability, since entrances are rare and under-mapped.

## Data

| Source | Use | Access |
|---|---|---|
| KyFromAbove DEM (2 ft, phases 1-3) | Kentucky elevation | `s3://kyfromabove/elevation/DEM/` anonymous; tile index GeoPackages in `TileGrids/` |
| USGS 3DEP 1 m DEM and COPC/EPT | Tennessee and elsewhere | TNM Access API, `usgs-lidar-public` |
| KGS LiDAR Sinkholes (ArcGIS REST) | Sinkhole labels, Kentucky | `kgs.uky.edu` |
| sink-seg dataset (CC-BY-4.0, Zenodo 5789436) | Labelled Kentucky sinkholes | `zenodo.org` |
| OpenStreetMap cave entrances | Public cave validation | Overpass API |
| USGS GNIS | Checked: no longer carries a Cave feature class | n/a |

## Engineering notes

* Hierarchy runs at ~1.2 M cells/s on one core. Kentucky at 2 ft is ~17,000
  tiles, roughly a day single-threaded; process tiles in parallel with a
  one-tile buffer and keep candidates whose pit is in the core tile.
* Candidate outputs, reference data and models stay out of git.
