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

fn to_web_mercator(lon: f64, lat: f64) -> (f64, f64) {
    let r = 6_378_137.0;
    (
        lon.to_radians() * r,
        ((90.0 + lat).to_radians() / 2.0).tan().ln() * r,
    )
}

/// Envelope (minx, maxx, miny, maxy) from a GeoPackage geometry blob header.
fn gpkg_envelope(blob: &[u8]) -> Option<[f64; 4]> {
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
