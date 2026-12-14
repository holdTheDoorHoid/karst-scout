# Validation log

## 1. Benchmark against Zhu et al. 2020 (attribute table), 2026-12-13

**Question:** does the Rust random forest (smartcore, 200 trees, depth 16,
min leaf 2) match the published Kentucky result when given the same inputs?

**Data:** the depression attribute table from Zhu et al. 2020, as published
for a machine-learning course exercise in
`github.com/PlaceofYichen/BPNN-Classifier` (`descriptions/pa4_train.csv`,
credited to Junfeng Zhu, Adam Nolte, Nathan Jacobs and Ming Ye). 18,304
labelled LiDAR depressions from Bourbon, Woodford and Jessamine counties
(Inner Bluegrass), 4,535 of them mapped sinkholes, with the paper's ten
attributes: perimeter, area, compactness, max/mean/std/sum of depth, mean and
std of slope in a 9 m ring, and depth index. The table has no licence and no
coordinates, so it is not copied into this repository.

**Method:**

```
karst benchmark pa4_train.csv --label IsSinkhole --drop ID --seed 1
```

Stratified random 5-fold CV, out-of-fold scores pooled. Random folds because
the table has no positions; this is the same kind of split as the paper's
80/20 hold-out, and is optimistic next to the spatial-block CV used for our
own detections.

**Result** (seeds 1-3):

| | ROC AUC | Best F1 | Precision / recall at best F1 | AP |
|---|---|---|---|---|
| Zhu et al. 2020, RF | 0.95 | 0.78 | n/a | n/a |
| karst-scout RF | 0.940-0.941 | 0.772-0.775 | 0.765 / 0.78 | 0.852-0.854 |

Depth 12-32 and minimum leaf 1-5 change AUC by at most 0.001, so the gap is
not a tuning problem. The classifier reproduces the benchmark to within about
0.01 on the same features. Runtime is about 7 s on one core.

**What this does not show:** how well our own depression extraction and
features do. That needs the KGS LiDAR Sinkholes polygons on our own
KyFromAbove detections, scored with spatial-block CV (`karst validate`, then
`karst train`). Blocked until a session runs with kgs.uky.edu, zenodo.org and
overpass-api.de allowed.

## 2. Our own extraction against the KGS LiDAR Sinkholes map, 2026-12-14

**Question:** how many mapped sinkholes does our depression extraction find,
and how well do the hand-set score and a random forest trained on our own
features separate mapped sinkholes from other depressions?

**Data:** KyFromAbove Phase 2 DEMs (2 ft) for nine areas in nine counties,
each the 4-8 tiles covering a box around one of the densest KGS mapping
cells of its county. Labels from the KGS LiDAR Sinkholes layer
(`karst fetch-kgs`), fetched for a box 0.03 degrees wider than the area so
every depression on the tiles can be labelled. A depression is positive when
its pit or centroid is inside, or within 5 m of, a KGS polygon.

| Area (county) | Box (lon/lat) |
|---|---|
| Park City (Barren/Edmonson) | -85.99,37.08,-85.96,37.10 |
| Hardin | -85.975,37.4425,-85.955,37.4575 |
| Hart | -85.885,37.4025,-85.865,37.4175 |
| Meade | -86.065,37.8825,-86.045,37.8975 |
| Logan | -86.725,36.8225,-86.705,36.8375 |
| Simpson | -86.635,36.8425,-86.615,36.8575 |
| Barren | -85.825,37.1025,-85.805,37.1175 |
| Warren | -86.215,37.0025,-86.195,37.0175 |
| Jessamine | -84.655,37.7825,-84.635,37.7975 |

```
karst fetch-kgs --bbox <area widened by 0.03> -o area/kgs.geojson
karst fetch-ky  --bbox <area> --phase 2 -o area/dem
karst validate area/dem/*.tif --reference area/kgs.geojson -o out/area
karst train out/*/examples.csv -o model.json --block-m 1000
karst train out/*/examples.csv -o model.json --by-file
```

**Result, extraction:** 4,155 KGS sinkholes lie on the tiles; 3,718 (89%)
have one of our depressions on them (85-96% per area). 5,975 depressions
were extracted, 4,026 (67%) on a mapped sinkhole. Several depressions can
match one sinkhole (nested levels of the merge tree).

**Result, ranking** (ROC AUC, depression is on a mapped sinkhole or not):

| Score | AUC |
|---|---|
| Hand-set `sinkhole_score` (v0 rules), pooled | 0.73 (0.66-0.84 per area) |
| Single feature: log volume / log area / max depth | 0.90 / 0.87 / 0.85 |
| Random forest, spatial 5-fold CV, 1 km blocks | **0.943** (AP 0.966, best F1 0.93) |
| Random forest, leave-one-area-out (9 folds) | **0.937** (0.90-0.97 per area; AP 0.960) |

The random forest on our own extraction and our own 15 features matches the
Zhu et al. 2020 result (AUC 0.95) even when a whole county is held out. F1 is
not comparable with the paper's 0.78 because our positive share is 67%, not
25%: our minimum depth and area already remove most small non-sinkhole
depressions. The hand-set score ranks worse than depression volume alone, so
the trained model should replace it as the sinkhole score.

**Caveats:** KGS mapping is not complete, so some negatives are real but
unmapped sinkholes; all areas are on Mississippian limestone plateaus plus
one Inner Bluegrass area; Tennessee is not tested yet. Earlier runs that
fetched labels for the area box only (not the full tiles) gave AUC 0.43-0.84
because depressions on the tile margins had no labels; widen the label box.

## 3. Cave score against OpenStreetMap cave entrances, 2026-12-14

**Question:** do depressions next to known cave entrances rank high on
`cave_score`? Treated as a ranking check, not calibration.

**Data:** 193 OSM `natural=cave_entrance` points in a KY/TN box, taken from
the Overture Maps `base/land` GeoParquet on AWS
(`scripts/overture_cave_entrances.py`; overpass-api.de was unreachable),
123 of them in Kentucky. For each Kentucky entrance, the 1-4 Phase 2 tiles
around it (51 distinct tile sets). A depression "matches" an entrance within
30 m, because OSM positions are often GPS or hand-placed.

```
karst validate <tiles> --reference caves.geojson --score cave --buffer-m 30 --model model.json -o out/caves/N
```

**Result:** 57 entrances fall on downloaded LiDAR; only **22 (39%) have a
closed depression within 30 m**. The rest are presumably bluff, hillside or
ravine entrances, which a closed-depression search cannot see. For those 22,
the share of depressions on the same tiles that rank above the entrance's
best depression:

| Score | Median share ranked above | Entrances in top 5% | In top 10% |
|---|---|---|---|
| `cave_score` (v0) | 0.07 | 11 | 12 |
| `throat_drop_m` alone | 0.02 | 14 | 17 |
| `max_depth_m` alone | 0.03 | 13 | 14 |
| `p90_slope_deg` alone | 0.04 | 12 | 14 |
| `sinkhole_score` (v0) | 0.26 | 6 | 8 |
| RF sinkhole `model_score` | 0.23 | 2 | 4 |

**Reading:** where an entrance sits in a depression, the cave score ranks it
well, but its single strongest ingredient (the drop at the throat) ranks it
better alone; the sinkhole gate in `cave_score` costs ranking, and the
sinkhole model does not find caves (being sinkhole-like is not the same as
having an open throat). With 22 positives this is a direction, not a fit:
no weights were tuned on it.

**Next:** (1) a cave detector for non-depression entrances (bluff-line and
cliff-base features, openness, sky-view), since 61% of known entrances are
not in closed depressions; (2) drop or soften the sinkhole gate in
`cave_score`; (3) more labelled entrances, which needs either more OSM data
in TN (3DEP tiles) or cave survey data.

**Also fixed:** some KyFromAbove Phase 2 tiles are LZW-compressed with
chunks that lack the LZW end code; the `tiff` crate refused them ("no lzw end
code found"), and 3 of 54 tile sets failed. `geotiff::read_geotiff` now falls
back to decoding those chunks itself; the decoded tile matches GDAL-based
readers (tifffile) to 4e-5 ft.
