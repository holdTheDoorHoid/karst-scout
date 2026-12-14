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

## Run the Kentucky and Tennessee cave map

See [docs/RUN_LOCAL.md](docs/RUN_LOCAL.md): `scripts/run_region.sh` scores
every LiDAR cell of both states (restartable) and writes a private
single-file map (`region-plan`, `region-run`, `region-map`).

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

### Cave entrances beyond sinkholes

A second, per-cell model looks for openings anywhere on the terrain: bluff
and cliff-base entrances, swallets where streams sink, shafts and karst
windows. See `docs/ENTRANCES.md` for the method and its validation.

```sh
# Public labels: KGS dye-trace sites (caves, swallets, karst windows) and springs
./target/release/karst fetch-kgs --layer dye-traces --bbox=-89.6,36.49,-81.9,39.15 -o data/dyetraces.geojson
./target/release/karst fetch-kgs --layer springs    --bbox=-89.6,36.49,-81.9,39.15 -o data/springs.geojson

# Presence-background samples from tiles holding known openings, then spatial CV
CTX="--openings data/openings.geojson --sinkholes data/sinkholes.geojson --springs data/springs.geojson"
./target/release/karst entrance-samples data/tiles/*.tif $CTX -o out/samples.csv
./target/release/karst entrance-cv data/tiles/*.tif $CTX --samples out/samples.csv -o out/cv.json

# Optional extra evidence: KyFromAbove point clouds and KGS bedrock geology
# (add the same flags to every entrance-* command)
EXTRA="--pc-cache cache/pc --geo-cache cache/geo"

# Final model, then map the best spots on new tiles (keep the output private)
./target/release/karst entrance-train out/samples.csv -o out/entrance.model.json
./target/release/karst entrance-map new/*.tif $CTX --model out/entrance.model.json -o out/entrances.geojson

# One-file HTML map: known openings, suspected openings, heat map (private)
./target/release/karst map-html --known data/openings.geojson --candidates out/entrances.geojson -o out/map.html

# Anywhere in the US: windows of USGS 3DEP 1 m DEM around points of interest
./target/release/karst fetch-3dep --points sites.geojson --project-prefix TN_ --index cache/3dep_tn.csv -o data/tn
./target/release/karst entrance-eval data/tn/*.tif $CTX --model out/entrance.model.json --factor 1 -o out/tn_eval.json
```

`docs/NATIONWIDE.md` plans the run over all US karst and the private map.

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
| `docs/VALIDATION.md` | Validation log: benchmark, KGS sinkholes, OSM cave entrances |
| `docs/ENTRANCES.md` | Cave entrance model: features, sampling and spatial validation |
| `docs/NATIONWIDE.md` | Plan for the nationwide 3DEP run and the private cave map |

## Licence

Dual-licensed under MIT or Apache-2.0, at your option. Dependencies are
permissive; GPL crates (`richdem`, `lidar`) are deliberately not used.

## References

* Barnes, Lehman, Mulla (2014). Priority-Flood: An optimal depression-filling and watershed-labeling algorithm for digital elevation models. *Computers & Geosciences* 62.
* Barnes, Callaghan, Wickert (2020). Computing water flow through complex landscapes, Part 2: Finding hierarchies in depressions and morphological segmentations. *Earth Surface Dynamics* 8.
* Zhu et al. (2020), random forest and neural network sinkhole classification in Kentucky, *Journal of Hydrology* 588 (the benchmark to beat: AUC 0.95, F1 0.78).
* Wu et al. (2019). Efficient delineation of nested depression hierarchy in digital elevation models for hydrological analysis using level-set method. *JAWRA* 55(2).
* Moyes and Montgomery (2019). Locating cave entrances using lidar-derived local relief modeling. *Geosciences* 9(2), 98.
* Yokoyama, Shirasawa, Pike (2002). Visualizing topography by openness. *Photogrammetric Engineering & Remote Sensing* 68(3).
* Zakšek, Oštir, Kokalj (2011). Sky-view factor as a relief visualization technique. *Remote Sensing* 3(2).
* Blitch, Sovie, Tobin (2023). MaxEnt model of cave entrance locations in three Kentucky regions; sinkholes and springs were the strongest predictors. *International Journal of Speleology* 52(2), 101-108.
* Phillips et al. (2009). Sample selection bias and presence-only distribution models. *Ecological Applications* 19(1).
* Prior open work this design borrows from: Sink_Scout (CC0), swiss-territorial-data-lab/proj-dolines (MIT), DEADKAT (ideas only, GPL), mvrl/sink-seg (paper and CC-BY dataset).
