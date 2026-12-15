# Ohio cave-finder run (private: candidate cave locations)

Run finished in the cloud on 2026-12-15 at 05:48 UTC: all 372 jobs are in `oh_out/`,
and `ohio-cave-map.html` is the private map (open it in a browser).

## What was run

* Data: USGS 3DEP 1 m DEM, every 10 km tile (OH_Statewide Phases 1-3 and
  county projects) touching a hand-drawn carbonate karst mask
  (`oh_karst_mask.geojson`, no public Ohio karst map was reachable) plus 1 km:
  Bellevue-Castalia / Sandusky Bay / Lake Erie islands / Seneca-Wyandot,
  the west-central Silurian dolomite belt (Greene to Logan counties),
  Columbus Limestone (Delaware/Franklin) and Adams/Highland counties.
  372 jobs (`oh_jobs.tsv`), nearest known cave areas first (Seneca Caverns,
  Perry's Cave, Castalia, Ohio Caverns, Olentangy, Serpent Mound, Clifton Gorge).
* Model: Kentucky terrain-only entrance model `ky_terrain.json`, `--factor 1`.
* Known caves: 46 OpenStreetMap cave entrances via Overture Maps
  (`oh_caves.geojson`, box -85.0,38.3,-80.4,42.0).

## Resume on your own computer

```sh
git clone https://github.com/holdTheDoorHoid/karst-scout && cd karst-scout
git checkout claude/project-thread-eojxh2
cargo build --release
mkdir -p run
tar -xzf ~/Downloads/karst-run-inputs.tar.gz -C run ky_terrain.json   # project files build/handover/
cp results/ohio/{oh_jobs.tsv,oh_caves.geojson,oh_karst_mask.geojson} run/
cp -r results/ohio/oh_out run/                     # finished tiles are skipped
RUN_DIR=$PWD/run WORKERS=6 scripts/run_region.sh oh
RUN_DIR=$PWD/run scripts/run_region.sh map         # adds Ohio to run/cave-map.html
```

About 2.5 GB memory per worker, ~6-7 CPU-minutes and a ~400 MB download per
tile; the whole mask is roughly 40 CPU-hours. Keep the map private.

Gap fill (2026-12-15): partial-coverage tiles were rerun from a second 3DEP project as `<job>_fill` (Ohio 33, California 41) and the map was rebuilt with them.
