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
