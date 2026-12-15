//! USGS 3DEP 1 m DEM tiles from the public `prd-tnm` bucket.
//!
//! Tiles live at `StagedProducts/Elevation/1m/Projects/<project>/TIFF/
//! USGS_1M_<zone>_x<X>y<Y>_<project>.tif` (older ones `USGS_one_meter_...`):
//! 10 km squares in NAD83 UTM, named by the west edge (X, in 10 km) and the
//! north edge (Y) of the square, with a 6 m overlap. An index of tile keys is
//! built by listing project folders once and cached as CSV.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use karst_core::crs::Converter;
use karst_core::geotiff::{read_geotiff, write_f32};

use crate::fetch::{agent, download_url};

const BUCKET: &str = "https://prd-tnm.s3.amazonaws.com";
const ROOT: &str = "StagedProducts/Elevation/1m/Projects/";

#[derive(Clone, Debug)]
pub struct TileKey {
    pub project: String,
    pub x: u32,
    pub y: u32,
    pub key: String,
    pub size: u64,
}

fn tag<'a>(xml: &'a str, name: &str) -> Vec<&'a str> {
    let (open, close) = (format!("<{name}>"), format!("</{name}>"));
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(i) = rest.find(&open) {
        let after = &rest[i + open.len()..];
        let Some(j) = after.find(&close) else { break };
        out.push(&after[..j]);
        rest = &after[j + close.len()..];
    }
    out
}

/// Keys with sizes, and common prefixes, from an S3 listing.
type Listing = (Vec<(String, u64)>, Vec<String>);

/// All S3 list pages for a prefix.
fn list(prefix: &str, delimiter: bool) -> Result<Listing> {
    let agent = agent();
    let (mut keys, mut prefixes) = (Vec::new(), Vec::new());
    let mut token: Option<String> = None;
    loop {
        let mut req = agent
            .get(BUCKET)
            .query("list-type", "2")
            .query("prefix", prefix);
        if delimiter {
            req = req.query("delimiter", "/");
        }
        if let Some(t) = &token {
            req = req.query("continuation-token", t);
        }
        let xml = req
            .call()
            .with_context(|| format!("listing {prefix}"))?
            .body_mut()
            .read_to_string()?;
        for c in tag(&xml, "Contents") {
            let k = tag(c, "Key")
                .first()
                .map(|s| s.to_string())
                .unwrap_or_default();
            let sz = tag(c, "Size")
                .first()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            keys.push((k, sz));
        }
        for c in tag(&xml, "CommonPrefixes") {
            prefixes.extend(tag(c, "Prefix").iter().map(|s| s.to_string()));
        }
        if tag(&xml, "IsTruncated").first() == Some(&"true") {
            token = tag(&xml, "NextContinuationToken")
                .first()
                .map(|s| s.replace("&amp;", "&"));
            if token.is_none() {
                break;
            }
        } else {
            break;
        }
    }
    Ok((keys, prefixes))
}

fn parse_xy(name: &str) -> Option<(u32, u32)> {
    let i = name.find("_x")? + 2;
    let rest = &name[i..];
    let j = rest.find('y')?;
    let x = rest[..j].parse().ok()?;
    let digits: String = rest[j + 1..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    Some((x, digits.parse().ok()?))
}

/// Build (or load) the tile index for projects whose names start with any of `prefixes`.
pub fn index(prefixes: &[String], cache: &Path) -> Result<Vec<TileKey>> {
    if !cache.exists() {
        let (_, projects) = list(ROOT, true)?;
        let mut f = std::io::BufWriter::new(std::fs::File::create(cache)?);
        writeln!(f, "project,x,y,size,key")?;
        for p in projects {
            let name = p.trim_start_matches(ROOT).trim_end_matches('/').to_string();
            if !prefixes.is_empty() && !prefixes.iter().any(|q| name.starts_with(q.as_str())) {
                continue;
            }
            let (keys, _) = list(&format!("{p}TIFF/"), false)?;
            for (k, sz) in keys {
                if !k.ends_with(".tif") {
                    continue;
                }
                if let Some((x, y)) = parse_xy(k.rsplit('/').next().unwrap_or(&k)) {
                    writeln!(f, "{name},{x},{y},{sz},{k}")?;
                }
            }
            eprintln!("indexed {name}");
        }
        f.flush()?;
    }
    let text = std::fs::read_to_string(cache)?;
    Ok(text
        .lines()
        .skip(1)
        .filter_map(|l| {
            let v: Vec<&str> = l.splitn(5, ',').collect();
            Some(TileKey {
                project: v.first()?.to_string(),
                x: v.get(1)?.parse().ok()?,
                y: v.get(2)?.parse().ok()?,
                size: v.get(3)?.parse().ok()?,
                key: v.get(4)?.to_string(),
            })
        })
        .collect())
}

/// NAD83 UTM EPSG code and (x, y) tile numbers for a lon/lat point.
pub fn tile_for(lon: f64, lat: f64) -> Result<(u32, u32, u32)> {
    let zone = (((lon + 180.0) / 6.0).floor() as u32) + 1;
    let epsg = 26900 + zone;
    let conv = Converter::from_epsg(epsg)?;
    let (e, n) = conv.from_lonlat(lon, lat)?;
    Ok((
        epsg,
        (e / 10_000.0).floor() as u32,
        (n / 10_000.0).ceil() as u32,
    ))
}

fn year(project: &str) -> u32 {
    project
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|s| {
            if s.len() == 4 {
                s.parse::<u32>().ok().filter(|y| (1990..2100).contains(y))
            } else {
                None
            }
        })
        .max()
        .unwrap_or(0)
}

/// For each point, download the newest 1 m tile covering it and cut a
/// `window_m` square window around it, aligned to a `window_m` grid in UTM.
/// Windows are written to `out` as GeoTIFFs; raw tiles are deleted after use.
/// Returns the window paths.
pub fn fetch_windows(
    points: &[(f64, f64)],
    idx: &[TileKey],
    out: &Path,
    window_m: f64,
) -> Result<Vec<PathBuf>> {
    std::fs::create_dir_all(out)?;
    // Group points by candidate tile.
    let mut by_tile: BTreeMap<(u32, u32), Vec<(f64, f64)>> = BTreeMap::new();
    for &(lon, lat) in points {
        let (_, x, y) = tile_for(lon, lat)?;
        by_tile.entry((x, y)).or_default().push((lon, lat));
    }
    let mut written = Vec::new();
    for ((x, y), pts) in by_tile {
        let mut cands: Vec<&TileKey> = idx.iter().filter(|t| t.x == x && t.y == y).collect();
        cands.sort_by_key(|t| std::cmp::Reverse(year(&t.project)));
        let mut done = false;
        for t in cands {
            let raw = out.join("raw.tif");
            if let Err(e) = download_url(&format!("{BUCKET}/{}", t.key), &raw) {
                eprintln!("{}: {e:#}", t.key);
                continue;
            }
            let r = read_geotiff(&raw);
            let _ = std::fs::remove_file(&raw);
            let dem = r?.raster;
            let epsg = dem.georef.epsg.context("3DEP tile has no EPSG")?;
            let conv = Converter::from_epsg(epsg)?;
            let mut any = false;
            for &(lon, lat) in &pts {
                let (e, n) = conv.from_lonlat(lon, lat)?;
                let (wx, wy) = (
                    (e / window_m).floor() * window_m,
                    (n / window_m).floor() * window_m + window_m,
                );
                let (c0, r0) = dem.gt.to_cell(wx, wy);
                if c0 + window_m / dem.gt.cell_x < 0.0
                    || r0 + window_m / dem.gt.cell_y < 0.0
                    || c0 >= dem.width as f64
                    || r0 >= dem.height as f64
                {
                    continue;
                }
                any = true;
                let name = format!(
                    "3DEP1m_{}_{}_{}_{}.tif",
                    t.project, epsg, wx as i64, wy as i64
                );
                let path = out.join(&name);
                if !path.exists() {
                    let w = (window_m / dem.gt.cell_x).round() as usize;
                    let win = dem.crop(c0.max(0.0) as usize, r0.max(0.0) as usize, w, w);
                    if win.data.iter().all(|v| v.is_nan()) {
                        continue;
                    }
                    write_f32(&path, &win)?;
                }
                if !written.contains(&path) {
                    written.push(path);
                }
            }
            if any {
                done = true;
                eprintln!(
                    "{} ({} MB): {} windows so far",
                    t.key,
                    t.size / 1_000_000,
                    written.len()
                );
                break;
            }
        }
        if !done {
            eprintln!("no 1 m tile found for x{x}y{y}");
        }
    }
    if written.is_empty() {
        bail!("no windows written");
    }
    Ok(written)
}

/// EPSG code of a 3DEP tile. Newer `USGS_1M_<zone>_` names carry the NAD83
/// UTM zone (checked against the GeoKeys of Virginia tiles, whose IFD sits at
/// the end of the file, out of reach of a head read). Older
/// `USGS_one_meter_` names are read from the GeoTIFF keys with one ranged GET
/// of the file head.
pub fn remote_epsg(key: &str) -> Result<u32> {
    if let Some(zone) = zone_from_name(key) {
        return Ok(26900 + zone);
    }
    let mut resp = agent()
        .get(format!("{BUCKET}/{key}"))
        .header("Range", "bytes=0-262143")
        .call()
        .with_context(|| format!("GET head of {key}"))?;
    let mut buf = Vec::new();
    std::io::Read::read_to_end(
        &mut resp.body_mut().with_config().limit(1 << 20).reader(),
        &mut buf,
    )?;
    epsg_from_tiff_head(&buf).with_context(|| format!("no EPSG in {key}"))
}

/// UTM zone from a `USGS_1M_<zone>_x..y.._` file name.
fn zone_from_name(key: &str) -> Option<u32> {
    let name = key.rsplit('/').next()?;
    let rest = name.strip_prefix("USGS_1M_")?;
    let zone: u32 = rest.get(..2)?.parse().ok()?;
    (rest.as_bytes().get(2) == Some(&b'_') && (1..=60).contains(&zone)).then_some(zone)
}

/// Projected CRS from the GeoKeyDirectory (or the GeoAscii citation) of a
/// classic little/big-endian TIFF whose first IFD lies in `b`.
pub fn epsg_from_tiff_head(b: &[u8]) -> Option<u32> {
    let le = match b.get(0..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let u16_at = |o: usize| -> Option<u16> {
        let s: [u8; 2] = b.get(o..o + 2)?.try_into().ok()?;
        Some(if le {
            u16::from_le_bytes(s)
        } else {
            u16::from_be_bytes(s)
        })
    };
    let u32_at = |o: usize| -> Option<u32> {
        let s: [u8; 4] = b.get(o..o + 4)?.try_into().ok()?;
        Some(if le {
            u32::from_le_bytes(s)
        } else {
            u32::from_be_bytes(s)
        })
    };
    if u16_at(2)? != 42 {
        return None;
    }
    let ifd = u32_at(4)? as usize;
    let n = u16_at(ifd)? as usize;
    let (mut keys, mut ascii) = (None, None);
    for i in 0..n {
        let e = ifd + 2 + i * 12;
        let (tag, count) = (u16_at(e)?, u32_at(e + 4)? as usize);
        let data = if count * if tag == 34737 { 1 } else { 2 } <= 4 {
            e + 8
        } else {
            u32_at(e + 8)? as usize
        };
        match tag {
            34735 => keys = Some((data, count)),
            34737 => ascii = b.get(data..data + count),
            _ => {}
        }
    }
    if let Some((off, count)) = keys {
        let n_keys = u16_at(off + 6)? as usize;
        for k in 0..n_keys.min(count / 4) {
            let o = off + 8 + k * 8;
            if u16_at(o)? == 3072 && u16_at(o + 2)? == 0 {
                let v = u16_at(o + 6)? as u32;
                if v != 32767 {
                    return Some(v);
                }
            }
        }
    }
    // Fall back to "NAD83 / UTM zone 16N" style citations.
    let text = String::from_utf8_lossy(ascii?).to_lowercase();
    let i = text.find("utm zone ")? + 9;
    let zone: u32 = text[i..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .ok()?;
    if text.contains("nad83")
        || text.contains("nad 83")
        || text.contains("north american datum 1983")
    {
        Some(26900 + zone)
    } else {
        None
    }
}

/// Year in a project name, for picking the newest survey.
pub fn project_year(project: &str) -> u32 {
    year(project)
}

#[cfg(test)]
mod zone_tests {
    #[test]
    fn zone_from_name() {
        assert_eq!(
            super::zone_from_name("P/TIFF/USGS_1M_17_x64y420_VA_West_2017_B17.tif"),
            Some(17)
        );
        assert_eq!(
            super::zone_from_name("P/TIFF/USGS_one_meter_x38y388_TN.tif"),
            None
        );
    }
}
