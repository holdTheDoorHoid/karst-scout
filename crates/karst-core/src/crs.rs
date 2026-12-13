//! Coordinate conversion between a raster's projected CRS and WGS84 lon/lat,
//! using pure-Rust `proj4rs` with EPSG definitions from `crs-definitions`.
//! NAD83 and WGS84 are treated as identical (about 1 m apart in CONUS), which
//! is fine for matching features tens of metres across.

use anyhow::{Context, Result, anyhow};
use proj4rs::proj::Proj;

pub struct Converter {
    src: Proj,
    wgs84: Proj,
    latlong_src: bool,
}

impl Converter {
    pub fn from_epsg(epsg: u32) -> Result<Self> {
        let def = crs_definitions::from_code(
            u16::try_from(epsg).map_err(|_| anyhow!("EPSG code {epsg} out of range"))?,
        )
        .ok_or_else(|| anyhow!("unknown EPSG code {epsg}"))?;
        let src = Proj::from_proj_string(def.proj4).with_context(|| format!("EPSG:{epsg}"))?;
        let wgs84 = Proj::from_proj_string("+proj=longlat +datum=WGS84 +no_defs")?;
        let latlong_src = src.is_latlong();
        Ok(Self {
            src,
            wgs84,
            latlong_src,
        })
    }

    /// Map coordinates to (lon, lat) in degrees.
    pub fn to_lonlat(&self, x: f64, y: f64) -> Result<(f64, f64)> {
        let mut p = if self.latlong_src {
            (x.to_radians(), y.to_radians(), 0.0)
        } else {
            (x, y, 0.0)
        };
        proj4rs::transform::transform(&self.src, &self.wgs84, &mut p)?;
        Ok((p.0.to_degrees(), p.1.to_degrees()))
    }

    /// (lon, lat) in degrees to map coordinates.
    pub fn from_lonlat(&self, lon: f64, lat: f64) -> Result<(f64, f64)> {
        let mut p = (lon.to_radians(), lat.to_radians(), 0.0);
        proj4rs::transform::transform(&self.wgs84, &self.src, &mut p)?;
        if self.latlong_src {
            Ok((p.0.to_degrees(), p.1.to_degrees()))
        } else {
            Ok((p.0, p.1))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kentucky_single_zone_roundtrip() {
        let c = Converter::from_epsg(3089).unwrap();
        // Lower-left corner of KyFromAbove tile N087E298 (from its GeoTIFF header).
        let (lon, lat) = c.to_lonlat(5265001.0, 3924999.0).unwrap();
        assert!(lon > -84.6 && lon < -84.4, "lon {lon}");
        assert!(lat > 37.9 && lat < 38.2, "lat {lat}");
        let (x, y) = c.from_lonlat(lon, lat).unwrap();
        assert!((x - 5265001.0).abs() < 0.01 && (y - 3924999.0).abs() < 0.01);
    }
}
