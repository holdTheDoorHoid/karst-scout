#!/usr/bin/env python3
"""Extract OpenStreetMap cave entrances for a lon/lat box from Overture Maps.

Stopgap for when the Overpass API cannot be reached: Overture's `base/land`
theme republishes OSM `natural=cave_entrance` nodes (class `cave_entrance`)
as GeoParquet in a public S3 bucket. Writes WGS84 GeoJSON points, usable as
`karst validate --reference`. Keep the output outside the repository.

    pip install pyarrow
    python3 scripts/overture_cave_entrances.py --bbox -90.4,34.9,-81.6,39.2 -o caves.geojson

OSM data is (c) OpenStreetMap contributors, ODbL.
"""
import argparse
import json

import pyarrow.compute as pc
import pyarrow.dataset as ds
import pyarrow.fs as fs

ap = argparse.ArgumentParser()
ap.add_argument("--bbox", required=True, help="min_lon,min_lat,max_lon,max_lat")
ap.add_argument("--release", default="2026-11-18.0", help="Overture release folder")
ap.add_argument("-o", "--out", required=True)
a = ap.parse_args()
x0, y0, x1, y1 = map(float, a.bbox.split(","))

s3 = fs.S3FileSystem(anonymous=True, region="us-west-2")
d = ds.dataset(
    f"overturemaps-us-west-2/release/{a.release}/theme=base/type=land/",
    filesystem=s3,
    format="parquet",
)
f = (
    (pc.field("bbox", "xmin") > x0)
    & (pc.field("bbox", "xmax") < x1)
    & (pc.field("bbox", "ymin") > y0)
    & (pc.field("bbox", "ymax") < y1)
    & (pc.field("class") == "cave_entrance")
)
t = d.to_table(filter=f, columns=["id", "names", "bbox", "sources"])
feats = []
for r in t.to_pylist():
    b = r["bbox"]
    src = (r["sources"] or [{}])[0]
    feats.append(
        {
            "type": "Feature",
            "geometry": {
                "type": "Point",
                "coordinates": [(b["xmin"] + b["xmax"]) / 2, (b["ymin"] + b["ymax"]) / 2],
            },
            "properties": {
                "name": (r["names"] or {}).get("primary"),
                "osm": src.get("record_id"),
            },
        }
    )
with open(a.out, "w") as fh:
    json.dump({"type": "FeatureCollection", "features": feats}, fh)
print(f"{len(feats)} cave entrances -> {a.out}")
