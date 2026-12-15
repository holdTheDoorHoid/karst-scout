//! Pure-Rust GeoTIFF reading and writing on top of the `tiff` crate.
//!
//! Handles the subset of GeoTIFF that elevation products use: a single band,
//! north-up georeferencing (ModelPixelScale + ModelTiepoint), a GeoKeyDirectory
//! and the GDAL nodata tag. Tiled, deflate-compressed COGs with the floating
//! point predictor (KyFromAbove, USGS 3DEP) read fine.

use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use tiff::decoder::{Decoder, DecodingResult, Limits};
use tiff::encoder::{Compression, DeflateLevel, TiffEncoder, colortype};
use tiff::tags::Tag;

use crate::raster::{GeoRef, GeoTransform, Raster};

const GEO_DOUBLE_PARAMS: u16 = 34736;
const GEO_ASCII_PARAMS: u16 = 34737;
const GDAL_METADATA: u16 = 42112;

/// Metres per US survey foot.
pub const US_FOOT_M: f64 = 1200.0 / 3937.0;
/// Metres per international foot.
pub const FOOT_M: f64 = 0.3048;

/// A single-band raster read from a GeoTIFF, plus the vertical unit if the file says so.
pub struct ReadResult {
    pub raster: Raster<f32>,
    /// Metres per elevation unit, from GDAL metadata `UNITTYPE`, when present.
    pub z_unit_m: Option<f64>,
}

fn unit_code_to_m(code: u16) -> Option<f64> {
    match code {
        9001 => Some(1.0),
        9002 => Some(FOOT_M),
        9003 => Some(US_FOOT_M),
        _ => None,
    }
}

/// Parse a GeoKeyDirectory into (key, value) pairs that hold short values inline.
fn geokey_shorts(keys: &[u16]) -> Vec<(u16, u16)> {
    let mut out = Vec::new();
    if keys.len() < 4 {
        return out;
    }
    let n = keys[3] as usize;
    for i in 0..n {
        let base = 4 + i * 4;
        if base + 3 >= keys.len() {
            break;
        }
        let (key, loc, _count, val) = (keys[base], keys[base + 1], keys[base + 2], keys[base + 3]);
        if loc == 0 {
            out.push((key, val));
        }
    }
    out
}

/// Metres per map unit for a CRS, read from its PROJ definition.
pub fn epsg_unit_m(epsg: u32) -> Option<f64> {
    let def = crs_definitions::from_code(epsg as u16)?;
    let p = def.proj4;
    if p.contains("+proj=longlat") {
        return None;
    }
    if p.contains("+units=us-ft") {
        Some(US_FOOT_M)
    } else if p.contains("+units=ft") {
        Some(FOOT_M)
    } else {
        Some(1.0)
    }
}

pub fn read_geotiff(path: &Path) -> Result<ReadResult> {
    let file = File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let mut dec = Decoder::new(BufReader::new(file))?.with_limits(Limits::unlimited());
    let (w, h) = dec.dimensions()?;

    let scale = dec
        .find_tag(Tag::ModelPixelScaleTag)?
        .ok_or_else(|| anyhow!("{} has no ModelPixelScale tag", path.display()))?
        .into_f64_vec()?;
    let tie = dec
        .find_tag(Tag::ModelTiepointTag)?
        .ok_or_else(|| anyhow!("{} has no ModelTiepoint tag", path.display()))?
        .into_f64_vec()?;
    if scale.len() < 2 || tie.len() < 6 {
        bail!("{}: malformed georeferencing tags", path.display());
    }
    let mut gt = GeoTransform {
        origin_x: tie[3] - tie[0] * scale[0],
        origin_y: tie[4] + tie[1] * scale[1],
        cell_x: scale[0],
        cell_y: scale[1],
    };

    let geokeys = dec
        .find_tag(Tag::GeoKeyDirectoryTag)?
        .map(|v| v.into_u16_vec())
        .transpose()?;
    let geo_ascii = dec
        .find_tag(Tag::Unknown(GEO_ASCII_PARAMS))?
        .map(|v| v.into_string())
        .transpose()?;
    let geo_double = dec
        .find_tag(Tag::Unknown(GEO_DOUBLE_PARAMS))?
        .map(|v| v.into_f64_vec())
        .transpose()?;
    let nodata = dec
        .find_tag(Tag::GdalNodata)?
        .map(|v| v.into_string())
        .transpose()?
        .and_then(|s| s.trim_matches(char::from(0)).trim().parse::<f64>().ok());
    let gdal_meta = dec
        .find_tag(Tag::Unknown(GDAL_METADATA))?
        .map(|v| v.into_string())
        .transpose()?;

    let mut epsg = None;
    let mut unit = None;
    if let Some(k) = &geokeys {
        for (key, val) in geokey_shorts(k) {
            match key {
                3072 | 2048 if val != 32767 && epsg.is_none() => epsg = Some(val as u32),
                3076 => unit = unit_code_to_m(val),
                // RasterPixelIsPoint: the tie point is a cell centre, so the
                // outer corner lies half a cell up and to the left (as GDAL
                // reads it). Mixed tile sets need this to line up.
                1025 if val == 2 => {
                    gt.origin_x -= 0.5 * gt.cell_x;
                    gt.origin_y += 0.5 * gt.cell_y;
                }
                _ => {}
            }
        }
    }
    let xy_unit_m = unit.or_else(|| epsg.and_then(epsg_unit_m)).unwrap_or(1.0);

    let z_unit_m = gdal_meta.as_deref().and_then(|m| {
        let m = m.to_ascii_lowercase();
        if !m.contains("unittype") {
            None
        } else if m.contains("us survey foot") || m.contains("us_survey_foot") || m.contains("ftus")
        {
            Some(US_FOOT_M)
        } else if m.contains("foot") || m.contains("feet") {
            Some(FOOT_M)
        } else if m.contains("metre") || m.contains("meter") {
            Some(1.0)
        } else {
            None
        }
    });

    let image = match dec.read_image() {
        Ok(img) => img,
        // Some KyFromAbove LZW tiles end a chunk without the LZW end code. GDAL
        // accepts them; the tiff crate does not, so decode those chunks here.
        Err(e) if e.to_string().contains("lzw") => {
            DecodingResult::F32(read_tiled_lzw_f32(&mut dec, path, w, h)?)
        }
        Err(e) => return Err(e.into()),
    };
    let data: Vec<f32> = match image {
        DecodingResult::F32(v) => v,
        DecodingResult::F64(v) => v.into_iter().map(|x| x as f32).collect(),
        DecodingResult::I16(v) => v.into_iter().map(|x| x as f32).collect(),
        DecodingResult::U16(v) => v.into_iter().map(|x| x as f32).collect(),
        DecodingResult::I32(v) => v.into_iter().map(|x| x as f32).collect(),
        DecodingResult::U32(v) => v.into_iter().map(|x| x as f32).collect(),
        DecodingResult::U8(v) => v.into_iter().map(|x| x as f32).collect(),
        other => bail!(
            "{}: unsupported sample type {:?}",
            path.display(),
            std::mem::discriminant(&other)
        ),
    };
    if data.len() != (w as usize) * (h as usize) {
        bail!(
            "{}: expected one band, got {} samples for {}x{}",
            path.display(),
            data.len(),
            w,
            h
        );
    }

    let mut raster = Raster {
        width: w as usize,
        height: h as usize,
        data,
        gt,
        georef: GeoRef {
            epsg,
            geokeys,
            geo_ascii,
            geo_double,
            xy_unit_m,
        },
        nodata,
    };
    raster.nodata_to_nan();
    Ok(ReadResult { raster, z_unit_m })
}

/// Decode a tiled, LZW-compressed, single-band float32 TIFF chunk by chunk,
/// accepting chunks that stop without an end code (as libtiff does).
fn read_tiled_lzw_f32<R: std::io::Read + std::io::Seek>(
    dec: &mut Decoder<R>,
    path: &Path,
    w: u32,
    h: u32,
) -> Result<Vec<f32>> {
    use std::io::{Read, Seek, SeekFrom};
    let tag_u64 = |dec: &mut Decoder<R>, t: Tag| -> Result<Vec<u64>> {
        Ok(dec
            .find_tag(t)?
            .ok_or_else(|| anyhow!("{}: missing {t:?}", path.display()))?
            .into_u64_vec()?)
    };
    let tw = tag_u64(dec, Tag::TileWidth)?[0] as usize;
    let th = tag_u64(dec, Tag::TileLength)?[0] as usize;
    let offsets = tag_u64(dec, Tag::TileOffsets)?;
    let counts = tag_u64(dec, Tag::TileByteCounts)?;
    let predictor = dec
        .find_tag(Tag::Predictor)?
        .map(|v| v.into_u16())
        .transpose()?
        .unwrap_or(1);
    let bits = tag_u64(dec, Tag::BitsPerSample)?[0];
    if predictor != 1 || bits != 32 {
        bail!(
            "{}: LZW fallback handles float32 without predictor only (predictor {predictor}, {bits} bits)",
            path.display()
        );
    }
    let little = matches!(dec.byte_order(), tiff::tags::ByteOrder::LittleEndian);
    let (w, h) = (w as usize, h as usize);
    let across = w.div_ceil(tw);
    if offsets.len() < across * h.div_ceil(th) || counts.len() != offsets.len() {
        bail!(
            "{}: tile tables do not match the image size",
            path.display()
        );
    }
    let mut file = File::open(path)?;
    let mut out = vec![f32::NAN; w * h];
    let mut raw = Vec::new();
    let mut buf = vec![0u8; tw * th * 4];
    for (i, (&off, &n)) in offsets.iter().zip(&counts).enumerate() {
        let (tx, ty) = (i % across, i / across);
        if ty * th >= h {
            break;
        }
        raw.resize(n as usize, 0);
        file.seek(SeekFrom::Start(off))?;
        file.read_exact(&mut raw)?;
        let mut lzw =
            weezl::decode::Configuration::with_tiff_size_switch(weezl::BitOrder::Msb, 8).build();
        let (mut inp, mut filled) = (&raw[..], 0);
        while filled < buf.len() {
            let r = lzw.decode_bytes(inp, &mut buf[filled..]);
            inp = &inp[r.consumed_in..];
            filled += r.consumed_out;
            match r.status {
                Ok(weezl::LzwStatus::Ok) => {}
                Ok(_) => break,
                Err(e) => bail!("{}: LZW error in tile {i}: {e}", path.display()),
            }
        }
        buf[filled..].fill(0);
        for r in 0..th.min(h - ty * th) {
            for c in 0..tw.min(w - tx * tw) {
                let k = (r * tw + c) * 4;
                let b = [buf[k], buf[k + 1], buf[k + 2], buf[k + 3]];
                out[(ty * th + r) * w + tx * tw + c] = if little {
                    f32::from_le_bytes(b)
                } else {
                    f32::from_be_bytes(b)
                };
            }
        }
    }
    Ok(out)
}

fn write_geo_tags<W: std::io::Write + std::io::Seek, C: colortype::ColorType>(
    img: &mut tiff::encoder::ImageEncoder<'_, W, C, tiff::encoder::TiffKindStandard>,
    gt: &GeoTransform,
    georef: &GeoRef,
    nodata: Option<&str>,
) -> Result<()> {
    let enc = img.encoder();
    enc.write_tag(Tag::ModelPixelScaleTag, &[gt.cell_x, gt.cell_y, 0.0][..])?;
    enc.write_tag(
        Tag::ModelTiepointTag,
        &[0.0, 0.0, 0.0, gt.origin_x, gt.origin_y, 0.0][..],
    )?;
    if let Some(k) = &georef.geokeys {
        enc.write_tag(Tag::GeoKeyDirectoryTag, &k[..])?;
    } else if let Some(epsg) = georef.epsg {
        // Minimal projected CRS key directory: raster is PixelIsArea, CRS by EPSG code.
        let keys: [u16; 12] = [1, 1, 0, 2, 1024, 0, 1, 1, 3072, 0, 1, epsg as u16];
        enc.write_tag(Tag::GeoKeyDirectoryTag, &keys[..])?;
    }
    if let Some(d) = &georef.geo_double {
        enc.write_tag(Tag::Unknown(GEO_DOUBLE_PARAMS), &d[..])?;
    }
    if let Some(a) = &georef.geo_ascii {
        enc.write_tag(Tag::Unknown(GEO_ASCII_PARAMS), a.as_str())?;
    }
    if let Some(nd) = nodata {
        enc.write_tag(Tag::GdalNodata, nd)?;
    }
    Ok(())
}

/// Write a float raster (NaN cells become -9999 nodata), deflate compressed.
pub fn write_f32(path: &Path, r: &Raster<f32>) -> Result<()> {
    let file =
        BufWriter::new(File::create(path).with_context(|| format!("creating {}", path.display()))?);
    let mut enc =
        TiffEncoder::new(file)?.with_compression(Compression::Deflate(DeflateLevel::Fast));
    let mut img = enc.new_image::<colortype::Gray32Float>(r.width as u32, r.height as u32)?;
    write_geo_tags(&mut img, &r.gt, &r.georef, Some("-9999"))?;
    let data: Vec<f32> = r
        .data
        .iter()
        .map(|v| if v.is_nan() { -9999.0 } else { *v })
        .collect();
    img.write_data(&data)?;
    Ok(())
}

/// Write an integer label raster (0 = background), deflate compressed.
pub fn write_u32(path: &Path, r: &Raster<u32>) -> Result<()> {
    let file =
        BufWriter::new(File::create(path).with_context(|| format!("creating {}", path.display()))?);
    let mut enc =
        TiffEncoder::new(file)?.with_compression(Compression::Deflate(DeflateLevel::Fast));
    let mut img = enc.new_image::<colortype::Gray32>(r.width as u32, r.height as u32)?;
    write_geo_tags(&mut img, &r.gt, &r.georef, Some("0"))?;
    img.write_data(&r.data)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_f32() {
        let r = Raster {
            width: 3,
            height: 2,
            data: vec![1.0, 2.0, f32::NAN, 4.0, 5.0, 6.0],
            gt: GeoTransform {
                origin_x: 1000.0,
                origin_y: 2000.0,
                cell_x: 2.0,
                cell_y: 2.0,
            },
            georef: GeoRef {
                epsg: Some(3089),
                xy_unit_m: US_FOOT_M,
                ..Default::default()
            },
            nodata: None,
        };
        let dir = std::env::temp_dir().join(format!("karst-rt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.tif");
        write_f32(&p, &r).unwrap();
        let back = read_geotiff(&p).unwrap().raster;
        assert_eq!(back.gt, r.gt);
        assert_eq!(back.georef.epsg, Some(3089));
        assert!((back.georef.xy_unit_m - US_FOOT_M).abs() < 1e-12);
        assert!(back.data[2].is_nan());
        assert_eq!(back.data[5], 6.0);
        std::fs::remove_dir_all(dir).ok();
    }
}
