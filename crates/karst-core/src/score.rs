//! Candidate scoring.
//!
//! Version 0 scores are hand-set logistic rules built from the literature
//! (Zhu et al. 2020, DEADKAT, Sink_Scout). They give a usable ranking before any
//! labels exist and serve as the baseline a trained model has to beat.
//!
//! * `sinkhole_score`: how much the depression looks like a natural karst
//!   sinkhole rather than a pond, road-fill artefact or noise.
//! * `cave_score`: how much it looks like it has an open throat or shaft, the
//!   surface signature of a possible cave entrance. It is a ranking, not a
//!   calibrated probability, until validated against known entrances.

use serde::Serialize;

use crate::depressions::Depression;

fn sigmoid(x: f64) -> f64 {
    1.0 / (1.0 + (-x).exp())
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Scores {
    pub sinkhole_score: f64,
    pub cave_score: f64,
    /// Trained model probability of being a mapped sinkhole, when a model was given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_score: Option<f64>,
}

/// Feature names, in the order `features` returns them.
pub const FEATURE_NAMES: [&str; 15] = [
    "log_area",
    "circularity",
    "elongation",
    "max_depth",
    "mean_depth",
    "log_volume",
    "depth_diameter_ratio",
    "mean_slope",
    "p90_slope",
    "steep_frac",
    "flat_floor_frac",
    "rim_slope",
    "throat_drop",
    "depth_ratio",
    "truncated",
];

/// Numeric feature vector for machine-learning models.
pub fn features(d: &Depression) -> Vec<f64> {
    vec![
        d.area_m2.ln(),
        d.circularity,
        d.elongation,
        d.max_depth_m,
        d.mean_depth_m,
        d.volume_m3.max(1e-3).ln(),
        d.depth_diameter_ratio,
        d.mean_slope_deg,
        d.p90_slope_deg,
        d.steep_frac,
        d.flat_floor_frac,
        d.rim_slope_deg,
        d.throat_drop_m,
        d.max_depth_m / d.mean_depth_m.max(1e-3),
        if d.truncated { 1.0 } else { 0.0 },
    ]
}

pub fn heuristic(d: &Depression) -> Scores {
    // Natural sinkholes: at least ~0.5 m deep, roundish, not flat-floored water,
    // and between a few m² and a few hectares.
    let depth = sigmoid((d.max_depth_m - 0.6) / 0.25);
    let round = sigmoid((d.circularity - 0.45) / 0.1);
    let not_long = sigmoid((3.0 - d.elongation) / 0.5);
    let not_pond = sigmoid((0.25 - d.flat_floor_frac) / 0.07);
    let size = sigmoid((d.area_m2.ln() - 20f64.ln()) / 0.4)
        * sigmoid((50_000f64.ln() - d.area_m2.ln()) / 0.5);
    let bowl = sigmoid((d.mean_slope_deg - 4.0) / 2.0);
    let sinkhole = depth * round * not_long * not_pond * size * bowl;

    // Open throats: a sharp drop at the low point, steep inner walls, deep for their width.
    let throat = sigmoid((d.throat_drop_m - 1.0) / 0.4);
    let steep = sigmoid((d.p90_slope_deg - 40.0) / 6.0);
    let deep_narrow = sigmoid((d.depth_diameter_ratio - 0.12) / 0.04);
    let cave = sinkhole.sqrt() * (0.45 * throat + 0.3 * steep + 0.25 * deep_narrow);

    Scores {
        sinkhole_score: sinkhole,
        cave_score: cave,
        model_score: None,
    }
}
