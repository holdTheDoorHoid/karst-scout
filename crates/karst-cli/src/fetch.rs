//! Download KyFromAbove DEM tiles (Kentucky, 2 ft, public S3 bucket) for a bounding box.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use rusqlite::Connection;
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig};

const BUCKET: &str = "https://kyfromabove.s3.us-west-2.amazonaws.com";

pub fn agent() -> Agent {
    Agent::config_builder()
        .tls_config(
            TlsConfig::builder()
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into()
}

/// Download one URL to a file (atomically, via a .part file).
/// Retries network errors up to three times with backoff.
pub fn download_url(url: &str, dest: &Path) -> Result<()> {
    let agent = agent();
    let mut last = None;
    for attempt in 0..4 {
        match download(&agent, url, dest) {
            Ok(()) => return Ok(()),
            Err(e) => {
                if e.to_string().contains("404") || format!("{e:#}").contains("status: 404") {
                    return Err(e);
                }
                last = Some(e);
                std::thread::sleep(std::time::Duration::from_secs(2 << attempt));
            }
        }
    }
    Err(last.unwrap_or_else(|| anyhow::anyhow!("download failed")))
}

fn download(agent: &Agent, url: &str, dest: &Path) -> Result<()> {
    let tmp = dest.with_extension("part");
    let mut resp = agent
        .get(url)
        .call()
        .with_context(|| format!("GET {url}"))?;
    let mut reader = resp.body_mut().with_config().limit(2_000_000_000).reader();
    let mut w = BufWriter::new(File::create(&tmp)?);
    std::io::copy(&mut reader, &mut w)?;
    w.flush()?;
    drop(w);
    std::fs::rename(&tmp, dest)?;
    Ok(())
}

pub fn to_web_mercator(lon: f64, lat: f64) -> (f64, f64) {
    let r = 6_378_137.0;
    (
        lon.to_radians() * r,
        ((90.0 + lat).to_radians() / 2.0).tan().ln() * r,
    )
}

/// Envelope (minx, maxx, miny, maxy) from a GeoPackage geometry blob header.
pub fn gpkg_envelope(blob: &[u8]) -> Option<[f64; 4]> {
    if blob.len() < 40 || &blob[0..2] != b"GP" {
        return None;
    }
    let flags = blob[3];
    let little = flags & 1 == 1;
    if (flags >> 1) & 7 == 0 {
        return None;
    }
    let mut env = [0.0; 4];
    for (k, e) in env.iter_mut().enumerate() {
        let b: [u8; 8] = blob[8 + k * 8..16 + k * 8].try_into().ok()?;
        *e = if little {
            f64::from_le_bytes(b)
        } else {
            f64::from_be_bytes(b)
        };
    }
    Some(env)
}

/// Tiles from the phase's tile index that intersect the lon/lat box.
pub fn tiles_for_bbox(index: &Path, bbox: [f64; 4]) -> Result<Vec<(String, String)>> {
    let (x0, y0) = to_web_mercator(bbox[0], bbox[1]);
    let (x1, y1) = to_web_mercator(bbox[2], bbox[3]);
    let conn = Connection::open(index)?;
    let table: String =
        conn.query_row("select table_name from gpkg_contents limit 1", [], |r| {
            r.get(0)
        })?;
    let mut stmt = conn.prepare(&format!("select tilename, aws_url, geom from \"{table}\""))?;
    let mut out = Vec::new();
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, Vec<u8>>(2)?,
        ))
    })?;
    for row in rows {
        let (name, url, geom) = row?;
        if let Some([minx, maxx, miny, maxy]) = gpkg_envelope(&geom)
            && maxx >= x0
            && minx <= x1
            && maxy >= y0
            && miny <= y1
        {
            out.push((name, url));
        }
    }
    out.sort();
    Ok(out)
}

pub fn fetch_ky(bbox: [f64; 4], phase: u8, out: &Path, max_tiles: usize) -> Result<Vec<PathBuf>> {
    if !(1..=3).contains(&phase) {
        bail!("phase must be 1, 2 or 3");
    }
    std::fs::create_dir_all(out)?;
    let agent = agent();
    let index_name = match phase {
        1 => "kyfromabove_phase1_dem_5k_grid.gpkg",
        2 => "kyfromabove_phase2_5k_dem_grid.gpkg",
        _ => "kyfromabove_phase3_dem_5k_grid.gpkg",
    };
    let index = out.join(index_name);
    if !index.exists() {
        eprintln!("downloading tile index {index_name}");
        download(
            &agent,
            &format!("{BUCKET}/elevation/DEM/TileGrids/{index_name}"),
            &index,
        )?;
    }
    let tiles = tiles_for_bbox(&index, bbox)?;
    if tiles.is_empty() {
        bail!("no phase {phase} tiles intersect the box");
    }
    if tiles.len() > max_tiles {
        bail!(
            "{} tiles intersect the box, more than --max-tiles {max_tiles}",
            tiles.len()
        );
    }
    let mut paths = Vec::new();
    for (name, url) in tiles {
        let file = url.rsplit('/').next().unwrap_or(&name).to_string();
        let dest = out.join(&file);
        if !dest.exists() {
            eprintln!("downloading {file}");
            download(&agent, &url, &dest)?;
        }
        paths.push(dest);
    }
    Ok(paths)
}

const KGS: &str = "https://kgs.uky.edu/arcgis/rest/services/KYWater";

/// Public Kentucky Geological Survey layers that `fetch-kgs` can download.
#[derive(Clone, Copy, Debug, clap::ValueEnum)]
pub enum KgsLayer {
    /// LiDAR-mapped sinkhole polygons.
    Sinkholes,
    /// Springs (points).
    Springs,
    /// Dye-trace sites: swallets, caves, karst windows and springs (points).
    DyeTraces,
}

impl KgsLayer {
    fn url_fields(self) -> (String, &'static str) {
        match self {
            KgsLayer::Sinkholes => (
                format!("{KGS}/LiDAR_Sinkholes/MapServer/0/query"),
                "SinkholeID,County,Area_sqft,Method,Field_Veri",
            ),
            KgsLayer::Springs => (
                format!("{KGS}/KYSprings/MapServer/1/query"),
                "AKGWA,County,SpringName,SpringType,SurfaceElevation",
            ),
            KgsLayer::DyeTraces => (
                format!("{KGS}/KYGWKarstBasins/MapServer/0/query"),
                "Site,FeatureType,SiteType,Basin_ID,GNIS_Name",
            ),
        }
    }
}

/// Download a Kentucky Geological Survey layer intersecting a lon/lat box as
/// one WGS84 GeoJSON FeatureCollection (paged, 2,000 per request).
pub fn fetch_kgs(layer: KgsLayer, bbox: [f64; 4], dest: &Path) -> Result<usize> {
    let agent = agent();
    let (url, fields) = layer.url_fields();
    let geometry = format!("{},{},{},{}", bbox[0], bbox[1], bbox[2], bbox[3]);
    let page = 2000;
    let mut features: Vec<serde_json::Value> = Vec::new();
    loop {
        let offset = features.len().to_string();
        let mut resp = agent
            .get(&url)
            .query("where", "1=1")
            .query("geometry", &geometry)
            .query("geometryType", "esriGeometryEnvelope")
            .query("inSR", "4326")
            .query("spatialRel", "esriSpatialRelIntersects")
            .query("outFields", fields)
            .query("outSR", "4326")
            .query("orderByFields", "OBJECTID")
            .query("resultOffset", &offset)
            .query("resultRecordCount", page.to_string())
            .query("f", "geojson")
            .call()
            .with_context(|| format!("querying {url}"))?;
        let v: serde_json::Value =
            serde_json::from_reader(resp.body_mut().with_config().limit(500_000_000).reader())?;
        if let Some(err) = v.get("error") {
            bail!("KGS service error: {err}");
        }
        let batch = v["features"]
            .as_array()
            .context("KGS response has no features")?
            .clone();
        let n = batch.len();
        features.extend(batch);
        let more = v["exceededTransferLimit"].as_bool().unwrap_or(false)
            || v["properties"]["exceededTransferLimit"]
                .as_bool()
                .unwrap_or(false);
        eprintln!("{} features so far", features.len());
        if n == 0 || (!more && n < page) {
            break;
        }
    }
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let n = features.len();
    let fc = serde_json::json!({ "type": "FeatureCollection", "features": features });
    std::fs::write(dest, serde_json::to_vec(&fc)?)?;
    Ok(n)
}

const KGS_LITHO: &str =
    "https://kgs.uky.edu/arcgis/rest/services/GeologicMapData/KY24KLitho_WGS84/MapServer/0/query";

/// KGS 1:24,000 dominant-lithology polygons intersecting an envelope given in
/// `epsg` coordinates, returned in that CRS as a GeoJSON FeatureCollection.
pub fn fetch_ky_lithology(env: [f64; 4], epsg: u32) -> Result<serde_json::Value> {
    let agent = agent();
    let geometry = format!("{},{},{},{}", env[0], env[1], env[2], env[3]);
    let page = 1000;
    let mut features: Vec<serde_json::Value> = Vec::new();
    loop {
        let mut last_err = None;
        let mut got = None;
        for attempt in 0..4 {
            let r = agent
                .get(KGS_LITHO)
                .query("where", "1=1")
                .query("geometry", &geometry)
                .query("geometryType", "esriGeometryEnvelope")
                .query("inSR", epsg.to_string())
                .query("outSR", epsg.to_string())
                .query("spatialRel", "esriSpatialRelIntersects")
                .query("outFields", "KLitho_txt_DOMINANT_LITHOLOGY")
                .query("orderByFields", "OBJECTID")
                .query("resultOffset", features.len().to_string())
                .query("resultRecordCount", page.to_string())
                .query("f", "geojson")
                .call();
            match r {
                Ok(mut resp) => {
                    got = Some(serde_json::from_reader::<_, serde_json::Value>(
                        resp.body_mut().with_config().limit(500_000_000).reader(),
                    )?);
                    break;
                }
                Err(e) => {
                    last_err = Some(e);
                    std::thread::sleep(std::time::Duration::from_secs(2 << attempt));
                }
            }
        }
        let v = match got {
            Some(v) => v,
            None => bail!("KGS lithology query failed: {:?}", last_err),
        };
        if let Some(err) = v.get("error") {
            bail!("KGS service error: {err}");
        }
        let batch = v["features"].as_array().cloned().unwrap_or_default();
        let n = batch.len();
        features.extend(batch);
        let more = v["exceededTransferLimit"].as_bool().unwrap_or(false)
            || v["properties"]["exceededTransferLimit"]
                .as_bool()
                .unwrap_or(false);
        if n == 0 || (!more && n < page) {
            break;
        }
    }
    Ok(serde_json::json!({ "type": "FeatureCollection", "features": features }))
}
