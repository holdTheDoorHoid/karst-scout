# karst-scout

Find karst sinkholes and rank possible cave entrances in free aerial LiDAR
elevation models, in Rust.

The first region is Kentucky and Tennessee, using the KyFromAbove 2 ft DEMs
and USGS 3DEP. The pipeline is pure Rust (no GDAL) and permissively licensed.

> **Location data is sensitive.** Cave locations are protected (Federal Cave
> Resources Protection Act, 16 USC 4304) and caving groups keep them private.
> Never commit DEM tiles, reference layers or candidate outputs. The
> `.gitignore` blocks the usual formats; keep data under `data/` and results
> under `out/` (both ignored) or outside the repository.

## What it does

1. **Reads DEMs**: GeoTIFF / Cloud-Optimized GeoTIFF, any float or integer
   type, deflate and the floating-point predictor, with CRS from the GeoKeys.
   Several tiles on one grid are mosaicked. Elevations are converted to metres.
2. **Finds closed depressions** with a depression hierarchy (merge tree after
   Barnes et al. 2020): every pit is a leaf and depressions merge at saddles.
   Compound sinkholes are split into members when both are substantial, while
   small pits on a sinkhole floor stay part of the sinkhole. Priority-Flood
   (Barnes et al. 2014) gives the outer fill depth.
3. **Measures each depression**: area, perimeter, circularity, elongation,
   orientation, depth, volume, depth/diameter, inner and rim slope, steep-wall
   share, flat-floor share (ponds), throat drop (how sharply the deepest point
   falls away), and whether it is nested in a bigger depression.
4. **Scores** each one:
   * `sinkhole_score`: rule-based likelihood of a natural sinkhole rather than a
     pond, road-fill artefact or noise.
   * `cave_score`: rule-based ranking of how much it looks like an open throat or
     shaft. Not a calibrated probability.
   * `model_score`: random forest trained on validated examples (optional).
5. **Validates** against reference sinkholes or caves (GeoJSON): precision,
   recall, F1 and F2 over score thresholds, ROC AUC and average precision.
6. **Trains** a random forest with spatial-block cross-validation, so test
   areas are never next to training areas.

## Quick start

```sh
cargo build --release

# Kentucky 2 ft DEM tiles for a lon/lat box (public S3 bucket, no account)
./target/release/karst fetch-ky --bbox=-85.99,37.08,-85.96,37.10 -o data/ky

# Find and score depressions; --rasters also writes depth, label and DEM GeoTIFFs
./target/release/karst detect data/ky/*.tif -o out/plain --rasters

# KGS LiDAR-mapped sinkholes for the same area (widen the box to cover whole tiles)
./target/release/karst fetch-kgs --bbox=-86.02,37.05,-85.93,37.13 -o data/kgs_sinkholes.geojson

# Compare with known sinkholes (WGS84 GeoJSON points or polygons)
./target/release/karst validate data/ky/*.tif --reference data/kgs_sinkholes.geojson -o out/val

# Train on labelled examples from one or more validation runs, then use the model
# (--by-file holds out one examples file, i.e. one area, at a time)
./target/release/karst train out/val/examples.csv -o out/sinkhole.model.json
./target/release/karst detect data/ky/*.tif --model out/sinkhole.model.json -o out/scored

# Cross-validate the classifier on any labelled attribute table (see docs/VALIDATION.md)
./target/release/karst benchmark table.csv --label IsSinkhole --drop ID
```

Outputs: `candidates.geojson` (points at each depression's deepest cell, all
attributes as properties), `candidates.csv`, and with `--rasters`
`depth_m.tif`, `labels.tif` (depression id per cell) and `dem_m.tif`, which
open directly in QGIS.

Speed: about 3 s per 2,500 x 2,500 tile and 45 s for a 7,500 x 7,500 mosaic on
one core of a small cloud machine.

## Layout

| Path | What |
|---|---|
| `crates/karst-core` | Library: GeoTIFF I/O, CRS, Priority-Flood, depression hierarchy, morphometrics, scoring, validation, random forest |
| `crates/karst-cli` | The `karst` command and the KyFromAbove downloader |
| `docs/PLAN.md` | Build plan, data sources and roadmap |

## Licence

Dual-licensed under MIT or Apache-2.0, at your option. Dependencies are
permissive; GPL crates (`richdem`, `lidar`) are deliberately not used.

## References

* Barnes, Lehman, Mulla (2014). Priority-Flood: An optimal depression-filling and watershed-labeling algorithm for digital elevation models. *Computers & Geosciences* 62.
* Barnes, Callaghan, Wickert (2020). Computing water flow through complex landscapes, Part 2: Finding hierarchies in depressions and morphological segmentations. *Earth Surface Dynamics* 8.
* Zhu et al. (2020), random forest and neural network sinkhole classification in Kentucky, *Journal of Hydrology* 588 (the benchmark to beat: AUC 0.95, F1 0.78).
* Wu et al. (2019). Efficient delineation of nested depression hierarchy in digital elevation models for hydrological analysis using level-set method. *JAWRA* 55(2).
* Prior open work this design borrows from: Sink_Scout (CC0), swiss-territorial-data-lab/proj-dolines (MIT), DEADKAT (ideas only, GPL), mvrl/sink-seg (paper and CC-BY dataset).
