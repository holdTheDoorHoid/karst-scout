//! Writing candidates as GeoJSON (WGS84 points, RFC 7946) and CSV.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use anyhow::Result;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::depressions::Depression;
use crate::score::Scores;

#[derive(Debug, Clone, Serialize)]
pub struct Candidate {
    #[serde(flatten)]
    pub depression: Depression,
    #[serde(flatten)]
    pub scores: Scores,
    pub lon: f64,
    pub lat: f64,
    /// Label from validation: 1 matched a reference feature, 0 did not, -1 unknown.
    pub label: i8,
}

fn props(c: &Candidate) -> Map<String, Value> {
    match serde_json::to_value(c) {
        Ok(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

/// Write candidates as a GeoJSON FeatureCollection of points at each pit.
pub fn write_geojson(path: &Path, cands: &[Candidate]) -> Result<()> {
    let features: Vec<Value> = cands
        .iter()
        .map(|c| {
            let mut p = props(c);
            for k in ["lon", "lat"] {
                p.remove(k);
            }
            json!({
                "type": "Feature",
                "geometry": {"type": "Point", "coordinates": [round6(c.lon), round6(c.lat)]},
                "properties": p,
            })
        })
        .collect();
    let fc = json!({"type": "FeatureCollection", "features": features});
    let mut w = BufWriter::new(File::create(path)?);
    serde_json::to_writer(&mut w, &fc)?;
    w.flush()?;
    Ok(())
}

fn round6(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}

/// Write candidates as CSV, one row each, columns in struct order.
pub fn write_csv(path: &Path, cands: &[Candidate]) -> Result<()> {
    let mut w = BufWriter::new(File::create(path)?);
    let Some(first) = cands.first() else {
        writeln!(w, "id")?;
        return Ok(());
    };
    let keys: Vec<String> = props(first).keys().cloned().collect();
    writeln!(w, "{}", keys.join(","))?;
    for c in cands {
        let p = props(c);
        let row: Vec<String> = keys
            .iter()
            .map(|k| match p.get(k) {
                Some(Value::Number(n)) => n.to_string(),
                Some(Value::Bool(b)) => (*b as u8).to_string(),
                Some(Value::String(s)) => s.clone(),
                _ => String::new(),
            })
            .collect();
        writeln!(w, "{}", row.join(","))?;
    }
    w.flush()?;
    Ok(())
}
