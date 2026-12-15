# Nationwide cave map site

`karst national-map` turns every `results/<state>/` folder into one static web
site: a tiled heat layer of the best chances (LiDAR sinkhole density, ranked
within each state as on the state maps), suspected openings loaded tile by
tile once you zoom in (top 50% of each state, with a "top N%" slider), up to
150 best picks per state (at least 300 m from a known cave and 3 km apart),
known cave openings, and a per-state check of how many known caves the run
found again within 50 m against the chance for a random spot.

    scripts/build_national_map.sh OUT_DIR [EXTRA_DIR]

`EXTRA_DIR` holds what is not in git (see the script header): Kentucky and
Tennessee `.cells.bin` grids from the project-file archives, the Florida and
Kansas state map HTML files (their heat images stand in for the grids that
were not kept), and extra known openings (KGS Kentucky openings, nationwide
OpenStreetMap cave entrances from `scripts/overture_cave_entrances.py
--bbox=-179.9,18.5,-66.0,49.5`). State names, types and notes are in
`site/states.json`. A full build takes about 3 minutes on 4 cores and gives
about 210 MB in ~3,500 files.

## Viewing

The site is plain files. Locally:

    cd OUT_DIR && python3 -m http.server 8000   # then open http://localhost:8000

Base maps come from USGS The National Map, MapLibre from unpkg.com.

## Privacy

The output holds candidate cave locations. Without a password anyone who can
reach the files can read them. With `KARST_MAP_PASSWORD` set, every data file
(heat tiles, candidates, known caves, state list) is encrypted with
AES-256-GCM using a key from PBKDF2-SHA256 (250,000 rounds, random salt), and
the page asks for the password and decrypts in the browser (WebCrypto, so it
needs https or localhost). File names still show which 40 km squares were
scanned, not what is in them. Use a long password: the files can be copied
and attacked offline.
