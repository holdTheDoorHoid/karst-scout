# Running the Kentucky and Tennessee cave map on your own computer

This picks up the state-wide run started in the cloud on 2026-12-14. Kentucky
was about 57% done (1,069 of 1,867 jobs) when it was handed over. The finished
jobs come with the run inputs, so your computer only does the rest.

## What you need

* **macOS or Linux.** On Windows, use WSL 2 (Ubuntu) and follow the Linux
  steps inside it.
* **Rust** from <https://rustup.rs> (`curl https://sh.rustup.rs -sSf | sh`),
  plus `git` and a C compiler (macOS: `xcode-select --install`; Ubuntu:
  `sudo apt install build-essential git`).
* **Memory:** about 1.5 GB per Kentucky worker and 2.5 GB per Tennessee worker.
  With 16 GB, use 6 workers for Tennessee (`WORKERS=6`).
* **Disk:** under 5 GB at any time. Tiles are downloaded, scored and deleted.
  Results take about 1.2 GB for Kentucky and about 2 GB for Tennessee.
* **Internet:** about 270 GB to download for the rest of Kentucky and about
  240 GB for Tennessee. It all comes from public AWS buckets, with no account.
* **Time:** about 2.3 CPU-seconds per km² for Kentucky and 3.5 for Tennessee.
  The rest of Kentucky is about 20 CPU-hours and Tennessee about 95, so on an
  8-core machine that is roughly 3 hours and 12 hours.

## 1. Get the code

```sh
git clone https://github.com/holdTheDoorHoid/karst-scout.git
cd karst-scout
cargo build --release
```

## 2. Get the run inputs and finished results

Download these files from the project's files (Library) under
`build/handover/`:

* `karst-run-inputs.tar.gz`: models, job lists, the public label layers, the
  Kentucky tile grid and karst mask, and the Tennessee tile index.
* `ky-results-partial.tar.gz.part00` to `part03`: the Kentucky jobs that are
  already done (split into four parts because of a file size limit).

Unpack them into a folder called `run` inside the repository.

```sh
mkdir run
tar -xzf ~/Downloads/karst-run-inputs.tar.gz -C run
cat ~/Downloads/ky-results-partial.tar.gz.part0* | tar -xzf - -C run
ls run   # ky_jobs.tsv tn_jobs.tsv ky_model.json ky_terrain.json openings.geojson ... ky_out/
```

`run` should be inside the repository (or anywhere outside a public folder).
**Never commit or share** `ky_out`, `tn_out` or the map, because they contain
candidate cave locations.

## 3. Run

```sh
RUN_DIR=$PWD/run scripts/run_region.sh ky     # finish Kentucky
RUN_DIR=$PWD/run WORKERS=6 scripts/run_region.sh tn   # Tennessee
RUN_DIR=$PWD/run scripts/run_region.sh map    # build the map
```

`scripts/run_region.sh all` does all three in a row. Progress is printed
every minute, and each worker writes a log in `run/logs/`. You can stop at any
time with Ctrl-C and run the same command again: finished jobs are skipped.
A job that hit a network error is retried on the next run.

Keep the computer awake while it runs. On macOS, use
`caffeinate -i scripts/run_region.sh all`.

## 4. Look at the map

Open `run/cave-map.html` in a browser. The file holds all the map's data, so
nothing is uploaded. It only fetches the map library and the USGS base maps.

* **Heat (best chances):** how dense the closed depressions (sinkholes) are in
  the LiDAR itself, averaged over about 1 km and ranked within each state.
  Known openings sit at the 87th percentile of 1 km squares by this measure,
  as good as the KGS hand-mapped sinkholes (85th).
* **Red dots (suspected openings):** local maxima of the cave-entrance model,
  at least 30 m apart. The strongest 40,000 per state are shown. Zoom in to
  level 11 or closer to see them, and use the slider to raise the minimum
  score. A dot's popup gives its rank and the distance to the nearest known
  opening.
* **Blue dots:** known openings (KGS dye-trace caves, swallets and karst
  windows, and OpenStreetMap caves).

The two states use different entrance models, because Tennessee has no public
sinkhole or spring layers. Kentucky uses terrain plus distance to KGS
sinkholes and springs. Tennessee uses terrain only; the same model ranked
Tennessee's known entrances at a median 1.5% of their area. That is why
everything is ranked within each state.

## Starting from scratch (optional)

The job lists were made like this. You only need these steps for a new region
or after changing the mask.

```sh
# Kentucky: KyFromAbove Phase 2 tile grid + KGS karst potential map (1 km buffer)
#   grid:  https://kyfromabove.s3.us-west-2.amazonaws.com/elevation/DEM/TileGrids/  (Phase 2 5k DEM grid .gpkg)
#   mask:  https://kgs.uky.edu/arcgis/rest/services/GeologicMapData/KY500KKarstPotential_WGS84/MapServer/0
#          (query as GeoJSON with outSR=4326 in pages of 1000)
./target/release/karst region-plan --ky-grid kyfromabove_phase2_5k_dem_grid.gpkg \
  --mask ky_karst_potential.geojson --buffer-m 1000 -o run/ky_jobs.tsv

# Tennessee: USGS 3DEP 1 m tile index (lists the public bucket once), west of
# -88.3 left out (coastal plain, no carbonate rock at the surface)
./target/release/karst fetch-3dep --points some_tn_points.geojson --project-prefix TN_ \
  --index tn_index.csv -o /tmp/unused   # builds tn_index.csv
./target/release/karst region-plan --usgs-index tn_index.csv --west-limit-lon -88.3 -o run/tn_jobs.tsv
```

The labels come from `karst fetch-kgs` (`--layer sinkholes`, `springs`,
`dye-traces`) and `scripts/overture_cave_entrances.py` (OpenStreetMap caves).
The models come from `karst entrance-samples` and `karst entrance-train` (see
docs/ENTRANCES.md); `ky_terrain.json` was trained with `--terrain-only`.
