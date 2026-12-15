# California cave-finder run (private: candidate cave locations)

Run finished in the cloud on 2026-12-15 at 10:17 UTC: all 218 jobs are in `ca_out/`,
and `california-cave-map.html` is the private map. Lava Beds check: 52 of 66 OSM cave entrances there have a candidate within 100 m, against 15% for random points in the same tiles.

## What was run

* Data: USGS 3DEP 1 m DEM (CA_SierraNevada_B22, CA_SouthernSierra_2020_B20,
  Klamath, NoCAL wildfire and other projects), every 10 km tile touching a
  hand-drawn mask (`ca_karst_mask.geojson`) plus 1 km. 218 jobs (`ca_jobs.tsv`),
  nearest known caves first:
  * Sierra Nevada foothill marble belt, Calaveras / Tuolumne / Mariposa
    (Mercer, Moaning, California Caverns): 112 jobs
  * Sequoia / Kings Canyon marble pendants (Crystal, Boyden caves): 40 jobs
  * McCloud Limestone at Shasta Lake (Lake Shasta Caverns): 30 jobs
  * Lava Beds / Medicine Lake lava-tube country: 36 jobs
* Model: Kentucky terrain-only entrance model `ky_terrain.json`, `--factor 1`.
  It was trained on Kentucky limestone karst: scores in the Lava Beds (lava
  tubes, collapse trenches and skylights) are an untested transfer.
* Known caves: 136 OpenStreetMap cave entrances via Overture Maps
  (`ca_caves.geojson`, box -124.5,35.5,-117.5,42.1).
* `ca_index_mask.csv` is the 3DEP tile index cut to the mask area; `ca_epsg.csv`
  the tile EPSG cache.

## Resume on your own computer

```sh
git clone https://github.com/holdTheDoorHoid/karst-scout && cd karst-scout
git checkout claude/project-thread-eojxh2
cargo build --release
mkdir -p run
tar -xzf ~/Downloads/karst-run-inputs.tar.gz -C run ky_terrain.json   # project files build/handover/
cp results/california/{ca_jobs.tsv,ca_caves.geojson} run/
cp -r results/california/ca_out run/               # finished tiles are skipped
RUN_DIR=$PWD/run WORKERS=6 scripts/run_region.sh ca
RUN_DIR=$PWD/run scripts/run_region.sh map         # adds California to run/cave-map.html
```

About 2.5 GB memory per worker and ~6 CPU-minutes per tile; the whole mask is
roughly 22 CPU-hours. Keep the map private.

Gap fill (2026-12-15): partial-coverage tiles were rerun from a second 3DEP project as `<job>_fill` (Ohio 33, California 41) and the map was rebuilt with them.
