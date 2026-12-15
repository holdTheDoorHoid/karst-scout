# New Jersey cave-finder run (private: candidate cave locations)

Run finished in the cloud on 2026-12-15 at 13:41 UTC: all 61 jobs are in `nj_out/`,
and `new-jersey-cave-map.html` is the private map. 46,723 candidates (108 score >= 0.9); 3 of the 6 OSM caves inside coverage have a candidate within 100 m.

## What was run

* Data: USGS 3DEP 1 m DEM (NJ_ projects), every 10 km tile touching a
  hand-drawn mask (`nj_karst_mask.geojson`, no public NJ karst map reached)
  plus 1 km: the Kittatinny Valley Cambro-Ordovician carbonates (Sussex, Warren)
  and the Highlands carbonate valleys (Franklin Marble, Vernon, Musconetcong,
  Long and German valleys). 61 jobs (`nj_jobs.tsv`), Franklin/Sparta first.
* Model: Kentucky terrain-only entrance model `ky_terrain.json`, `--factor 1`.
* Known caves: 9 OpenStreetMap cave entrances via Overture Maps
  (`nj_caves.geojson`, box -75.7,40.3,-73.9,41.6).

## Resume on your own computer

```sh
git clone https://github.com/holdTheDoorHoid/karst-scout && cd karst-scout
git checkout claude/project-thread-eojxh2
cargo build --release
mkdir -p run
tar -xzf ~/Downloads/karst-run-inputs.tar.gz -C run ky_terrain.json   # project files build/handover/
cp results/new-jersey/{nj_jobs.tsv,nj_caves.geojson} run/
cp -r results/new-jersey/nj_out run/               # finished tiles are skipped
RUN_DIR=$PWD/run WORKERS=6 scripts/run_region.sh nj
RUN_DIR=$PWD/run scripts/run_region.sh map
```

About 2.5 GB memory per worker and ~6 CPU-minutes per tile (about 6 CPU-hours
in all). Keep the map private.
