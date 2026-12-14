# Cave entrance model

The depression pipeline (`detect`, `validate`) only sees openings inside
closed depressions. In the OSM check (VALIDATION.md section 3), 61% of known
entrances had no closed depression within 30 m: they sit in bluffs, at cliff
bases, in ravine heads or where a stream sinks. This model scores every cell
of the terrain instead.

## Ideas borrowed, by field

| Field | Idea | Feature(s) |
|---|---|---|
| Maya archaeology (Moyes and Montgomery 2016, 2019) | Local relief model finds cave mouths under forest | `tpi_5`, `tpi_15`, `tpi_40` (DEM minus local mean) |
| Relief visualisation (Yokoyama et al. 2002; Zakšek et al. 2011) | Openness and sky-view factor show pits and overhung hollows | `pos_open_10/30`, `neg_open_10/30`, `svf_10`, `min_pos_open_5` |
| Mine-shaft and planetary pit detection (Gallwey et al. 2019, Remote Sensing 11(17) 1994; lunar and Martian skylight detectors) | Small, deep, steep-walled holes | `below_max_5/15`, `slope_max_5`, `curv_3`, `fill_depth`, `max_fill_depth_10` |
| Karst hydrology | Swallets: a stream's catchment ends in a pit | `log_acc`, `max_log_acc_10` (D8 on the unfilled DEM) |
| Geomorphology | Entrances cluster on bluffs and valley walls, near local base level | `steep_frac_5/15/40`, `mean_slope_15`, `dist_cliff`, `height_above_min_100`, `below_max_100` |
| Species distribution modelling (Blitch, Sovie and Tobin 2023 MaxEnt for Kentucky caves; Phillips et al. 2009) | Presence-background training with target-group background; distance to sinkholes and springs | `dist_sinkhole`, `sinkholes_500`, `dist_spring`; background drawn from the same tiles as the known openings |

DEM tiles are averaged 2x2 to about 1.2 m cells (close to 3DEP's 1 m, so the
model can move to other states), then all features are computed per cell.

## Labels (public only)

* KGS dye-trace sites (`karst fetch-kgs --layer dye-traces`): 141 caves,
  880 swallets, 298 karst windows. Springs from the same layer are not used
  as labels.
* OpenStreetMap `natural=cave_entrance` in Kentucky via Overture Maps (123).
* Merged within 20 m: 1,440 openings; 1,372 fall on KyFromAbove Phase 2 tiles
  (199 caves, 877 swallets, 298 karst windows), on 1,049 tiles.

Labels and downloaded data stay outside the repository.

## Sampling and validation

* Presences: 15 random cells within 8 m of each opening (label position error).
* Background: 200 random cells per tile, at least 50 m from any known opening.
* 230,279 samples (20,479 presence). Random forest, 100 trees, depth 16.
* Spatial 5-fold CV: folds are 20 km blocks, so a model never sees the
  surroundings of a tile it is tested on.
* Score: each held-out tile is scored on a 3-cell (3.7 m) grid; an opening's
  score is the best within 10 m; its rank is the share of the tile whose own
  best-within-10 m is higher (ties count half). 0 is the top of the tile.

Reproduce (`docs/VALIDATION.md` has the label fetches):

```
karst entrance-samples tiles/*.tif --openings openings.geojson --sinkholes sinkholes.geojson --springs springs.geojson -o samples.csv
karst entrance-cv tiles/*.tif <same inputs> --samples samples.csv -o cv.json
```

Runtime: about 35 minutes for each command on 4 cores, for 1,049 tiles.

## Results, 2026-12-14

Share of the tile ranked above the known opening (lower is better), and how
many openings land in the top 1%, 5% and 10% of their tile:

| Openings | Scorer | Median rank | Top 1% | Top 5% | Top 10% |
|---|---|---|---|---|---|
| All (1,374) | Model, terrain + context | **2.1%** | 40% | **64%** | **74%** |
| | Model, terrain only | 2.8% | 36% | 61% | 71% |
| | Positive openness alone | 5.3% | 27% | 49% | 60% |
| | Sky-view factor alone | 6.0% | 26% | 47% | 58% |
| | Fill depth alone | 7.3% | 23% | 44% | 56% |
| | Flow accumulation alone | 33% | 2% | 9% | 18% |
| Caves (199) | Model, terrain + context | **3.0%** | 40% | **55%** | **59%** |
| | Model, terrain only | 4.9% | 34% | 51% | 56% |
| | Positive openness alone | 3.7% | 35% | 52% | 56% |
| Swallets (877) | Model, terrain + context | 2.1% | 37% | 67% | 80% |
| Karst windows (298) | Model, terrain + context | 1.1% | 49% | 62% | 67% |

How to read it: walking a 1.5 km tile from the best-scored spot down, you
reach two thirds of known openings within the best 5% of the tile (about
11 ha of 230 ha).

What it says:

* The model beats every single feature, and the gain is largest for swallets
  and karst windows. Openness is the strongest single cue, as the
  archaeology work suggested.
* Context (distance to sinkholes and springs) helps, as in the Kentucky
  MaxEnt study, but terrain alone does most of the work. KGS sinkhole
  mapping is not statewide, so context features partly reflect mapping
  coverage; use the terrain-only model outside mapped counties.
* For caves, about 40% of entrances are not in the top 10%. Likely reasons:
  OSM and dye-trace positions are often tens of metres off, and many
  entrances are too small or overhung for a 1.2 m bare-earth DEM to show.
* Flow accumulation is weak on its own (streams run everywhere), even though
  it is useful inside the model.

## Point cloud and geology, 2026-12-14

Two more evidence sources were added and tested with the same spatial CV
(1,366 openings that have point-cloud coverage):

* **Point cloud** (`--pc-cache`): KyFromAbove Phase 2 COPC tiles (about
  100 MB each, read with the `las`/`laz` crates), binned onto the 1.2 m grid:
  ground-return density and fraction, share of cells without ground returns
  within 5 m, returns more than 1 m below the DEM, ASPRS class 7 low-noise
  returns within 10 m (the mine-shaft cue of Herley et al.), and intensity
  relative to the surroundings.
* **Geology** (`--geo-cache`): KGS 1:24,000 dominant lithology, rasterised to
  a carbonate weight, the carbonate share within 100 m and the signed
  distance to the carbonate/non-carbonate contact.

On their own the point-cloud features do carry signal (sample-level AUC:
low-noise returns 0.66, no-ground share 0.61, ground fraction 0.35, that is
0.65 inverted), but inside the model they add nothing measurable:

| Model (all openings) | Median rank | Top 1% | Top 5% | Top 10% |
|---|---|---|---|---|
| Terrain | 2.9% | 36% | 61% | 72% |
| Terrain + point cloud | 2.9% | 36% | 60% | 72% |
| Terrain + point cloud + geology | 2.9% | 36% | 61% | 72% |
| All, with sinkhole/spring context | **2.0%** | **39%** | **65%** | **75%** |

| Caves only (192) | Median rank | Top 5% | Top 10% |
|---|---|---|---|
| Terrain | 6.2% | 48% | 54% |
| Terrain + point cloud | 6.9% | 49% | 54% |
| All, with context | **4.1%** | **53%** | **59%** |

Reading: the point-cloud cues are already captured by the 1.2 m terrain
(a cell with low-noise returns or no ground returns is almost always a
steep pit or overhang that openness and local relief already flag), and the
label positions (often 10-30 m off) are too coarse to reward metre-scale
evidence. Geology at 1:24,000 varies too little within the tiles that hold
known openings to separate them from their background; it may matter more
for the nationwide run, to rank whole regions. The context features
(distance to mapped sinkholes and springs) remain the one addition that
clearly helps. Both options stay in the code; the default nationwide model
should be terrain plus context where context exists.

## Out-of-state test: Kentucky model on Tennessee 3DEP, 2026-12-14

The terrain-only model trained on all Kentucky samples was applied without
changes to USGS 3DEP 1 m DEMs in Tennessee (`karst fetch-3dep` windows of
1,524 m around the 71 OpenStreetMap cave entrances in Tennessee; 39 entrances
fall on windows with 1 m data; features at 1 m instead of 1.2 m).

```
karst fetch-3dep --points tn_caves.geojson --project-prefix TN_ --index tn_index.csv -o windows
karst entrance-train samples.csv --terrain-only -o ky_terrain.json
karst entrance-eval windows/*.tif --openings tn_caves.geojson <context> --model ky_terrain.json --factor 1 -o tn_eval.json
```

| Scorer | Median rank | Top 1% | Top 5% | Top 10% |
|---|---|---|---|---|
| Kentucky model, terrain only | 1.5% | 46% | 62% | 82% |
| Positive openness alone | 0.4% | 59% | 69% | 69% |
| Sky-view factor alone | 0.4% | 59% | 59% | 69% |
| Fill depth alone | 4.4% | 28% | 51% | 54% |

The model carries across the state line and data source with no loss
(compare 2.8% median and 61% in the top 5% within Kentucky). On 1 m data,
openness alone puts more entrances at the very top, but the model finds
more of them within the top 10%. With 39 entrances these differences are
within noise; the lesson is that 1 m 3DEP is good enough for this method.

## Mapping new candidates

```
karst entrance-train samples.csv -o entrance.model.json
karst entrance-map new/*.tif <same inputs> --model entrance.model.json -o candidates.geojson
```

`entrance-map` keeps the best local maxima per tile, at least 30 m apart,
with the score, the rank within the tile and the distance to the nearest
known opening. Candidate locations are sensitive (caves are protected under
16 USC 4304 and by landowners): keep them private.

## Next steps

* Use the point cloud: entrances often show as gaps in ground returns or
  as returns below the interpolated surface (3DEP and KyFromAbove COPC).
* Geology: distance to the limestone/sandstone contact from KGS geologic maps,
  since many bluff entrances sit at that contact.
* Tennessee: same pipeline on 3DEP 1 m DEMs; OSM has more entrances there.
* A small CNN on openness and LRM image patches around the top candidates,
  as in the lunar and mine-shaft work, once a few hundred candidates are
  checked by eye.
