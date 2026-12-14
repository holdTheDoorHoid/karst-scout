//! Random forest sinkhole classifier with spatial block cross-validation.
//!
//! Training rows come from `validate`: each candidate's feature vector and
//! whether it matched a reference sinkhole. Folds are spatial blocks (default
//! 2 km squares) so nearby, correlated depressions never sit on both sides of
//! a split; this is the honest test of how the model does in new terrain.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use smartcore::ensemble::random_forest_classifier::{
    RandomForestClassifier, RandomForestClassifierParameters,
};
use smartcore::linalg::basic::matrix::DenseMatrix;

use crate::output::Candidate;
use crate::score::{FEATURE_NAMES, features};

type Rf = RandomForestClassifier<f64, u32, DenseMatrix<f64>, Vec<u32>>;

#[derive(Serialize, Deserialize)]
pub struct Model {
    pub feature_names: Vec<String>,
    rf: Rf,
}

/// One training example.
#[derive(Debug, Clone)]
pub struct Example {
    pub x: Vec<f64>,
    pub y: u32,
    /// Easting and northing in metres, for spatial blocking.
    pub e_m: f64,
    pub n_m: f64,
}

#[derive(Debug, Serialize)]
pub struct CvReport {
    pub n_examples: usize,
    pub n_positive: usize,
    pub folds: usize,
    pub block_m: f64,
    /// Out-of-fold ROC AUC over all examples.
    pub roc_auc: f64,
    pub average_precision: f64,
    /// Best F1 over thresholds on the out-of-fold probabilities.
    pub best_f1: crate::validate::F1Point,
    pub per_fold_auc: Vec<f64>,
}

fn params(seed: u64) -> RandomForestClassifierParameters {
    RandomForestClassifierParameters::default()
        .with_n_trees(200)
        .with_min_samples_leaf(2)
        .with_max_depth(16)
        .with_seed(seed)
}

impl Model {
    /// Fit on the standard candidate features (`score::FEATURE_NAMES`).
    pub fn fit(ex: &[Example]) -> Result<Model> {
        Self::fit_named(ex, FEATURE_NAMES.iter().map(|s| s.to_string()).collect())
    }

    /// Fit on examples whose columns are `feature_names`, e.g. an external
    /// attribute table used for benchmarking.
    pub fn fit_named(ex: &[Example], feature_names: Vec<String>) -> Result<Model> {
        Self::fit_with(ex, feature_names, 200, 42)
    }

    /// Fit with a chosen number of trees and seed (smaller forests for large
    /// per-cell training sets).
    pub fn fit_with(
        ex: &[Example],
        feature_names: Vec<String>,
        n_trees: u16,
        seed: u64,
    ) -> Result<Model> {
        if ex.is_empty() || ex.iter().all(|e| e.y == ex[0].y) {
            bail!("training data has only one class");
        }
        let x = DenseMatrix::from_2d_vec(&ex.iter().map(|e| e.x.clone()).collect())
            .map_err(|e| anyhow!("{e}"))?;
        let y: Vec<u32> = ex.iter().map(|e| e.y).collect();
        let rf = RandomForestClassifier::fit(&x, &y, params(seed).with_n_trees(n_trees))
            .map_err(|e| anyhow!("{e}"))?;
        Ok(Model { feature_names, rf })
    }

    /// Probability of the positive class for each row.
    pub fn predict(&self, rows: &[Vec<f64>]) -> Result<Vec<f64>> {
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let x = DenseMatrix::from_2d_vec(&rows.to_vec()).map_err(|e| anyhow!("{e}"))?;
        let p = self.rf.predict_proba(&x).map_err(|e| anyhow!("{e}"))?;
        use smartcore::linalg::basic::arrays::Array;
        let (_, ncols) = p.shape();
        Ok((0..rows.len())
            .map(|i| if ncols > 1 { *p.get((i, 1)) } else { 0.0 })
            .collect())
    }

    /// `predict` over row chunks in parallel, for scoring whole rasters.
    pub fn predict_par(&self, rows: &[Vec<f64>]) -> Result<Vec<f64>> {
        use rayon::prelude::*;
        let parts: Vec<Vec<f64>> = rows
            .par_chunks(4096)
            .map(|c| self.predict(c))
            .collect::<Result<_>>()?;
        Ok(parts.concat())
    }

    pub fn score_candidates(&self, cands: &[Candidate]) -> Result<Vec<f64>> {
        if self.feature_names != FEATURE_NAMES {
            bail!("model was trained on a different feature set");
        }
        self.predict(
            &cands
                .iter()
                .map(|c| features(&c.depression))
                .collect::<Vec<_>>(),
        )
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let w = BufWriter::new(File::create(path)?);
        serde_json::to_writer(w, self)?;
        Ok(())
    }

    pub fn load(path: &Path) -> Result<Model> {
        let r = BufReader::new(
            File::open(path).with_context(|| format!("opening {}", path.display()))?,
        );
        Ok(serde_json::from_reader(r)?)
    }
}

/// Spatial block cross-validation. Blocks are assigned to folds by a hash of
/// their grid index so the split is stable from run to run.
pub fn cross_validate(ex: &[Example], folds: usize, block_m: f64) -> Result<CvReport> {
    let names: Vec<String> = FEATURE_NAMES.iter().map(|s| s.to_string()).collect();
    cross_validate_named(ex, &names, folds, block_m)
}

/// Spatial block cross-validation for examples with any feature set.
pub fn cross_validate_named(
    ex: &[Example],
    names: &[String],
    folds: usize,
    block_m: f64,
) -> Result<CvReport> {
    let fold_of = |e: &Example| {
        let bx = (e.e_m / block_m).floor() as i64;
        let by = (e.n_m / block_m).floor() as i64;
        let h = (bx.wrapping_mul(73_856_093) ^ by.wrapping_mul(19_349_663)) as u64;
        (h.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 33) as usize % folds
    };
    let assign: Vec<usize> = ex.iter().map(fold_of).collect();
    cross_validate_folds(ex, names, folds, &assign, block_m)
}

/// Group cross-validation: `group[i]` is the fold of example `i` (for example
/// one fold per study area, so each area is predicted by a model that never
/// saw it). The strictest spatial test when areas are far apart.
pub fn cross_validate_groups(ex: &[Example], group: &[usize]) -> Result<CvReport> {
    if group.len() != ex.len() {
        bail!("one group per example needed");
    }
    let names: Vec<String> = FEATURE_NAMES.iter().map(|s| s.to_string()).collect();
    let folds = group.iter().max().map_or(0, |m| m + 1);
    cross_validate_folds(ex, &names, folds, group, f64::NAN)
}

/// Stratified random k-fold cross-validation, for tables without positions.
/// Optimistic next to spatial blocks, because neighbouring depressions share
/// terrain; use it only to compare with published random-split results.
pub fn cross_validate_random(
    ex: &[Example],
    names: &[String],
    folds: usize,
    seed: u64,
) -> Result<CvReport> {
    let mut assign = vec![0usize; ex.len()];
    for class in [0u32, 1] {
        let mut idx: Vec<usize> = (0..ex.len()).filter(|i| ex[*i].y == class).collect();
        // Fisher-Yates with a SplitMix64 stream: stable across platforms.
        let mut state = seed ^ (class as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut next = || {
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };
        for i in (1..idx.len()).rev() {
            let j = (next() % (i as u64 + 1)) as usize;
            idx.swap(i, j);
        }
        for (k, i) in idx.into_iter().enumerate() {
            assign[i] = k % folds;
        }
    }
    cross_validate_folds(ex, names, folds, &assign, f64::NAN)
}

fn cross_validate_folds(
    ex: &[Example],
    names: &[String],
    folds: usize,
    assign: &[usize],
    block_m: f64,
) -> Result<CvReport> {
    let mut oof = vec![f64::NAN; ex.len()];
    let mut per_fold = Vec::new();
    for k in 0..folds {
        let train: Vec<Example> = ex
            .iter()
            .zip(assign)
            .filter(|(_, f)| **f != k)
            .map(|(e, _)| e.clone())
            .collect();
        let test_idx: Vec<usize> = (0..ex.len()).filter(|i| assign[*i] == k).collect();
        if test_idx.is_empty() || train.iter().all(|e| e.y == train[0].y) {
            continue;
        }
        let m = Model::fit_named(&train, names.to_vec())?;
        let p = m.predict(
            &test_idx
                .iter()
                .map(|i| ex[*i].x.clone())
                .collect::<Vec<_>>(),
        )?;
        for (i, v) in test_idx.iter().zip(&p) {
            oof[*i] = *v;
        }
        let fold_scores: Vec<(f64, bool)> = test_idx
            .iter()
            .zip(&p)
            .map(|(i, v)| (*v, ex[*i].y == 1))
            .collect();
        per_fold.push(crate::validate::roc_auc(&fold_scores));
    }
    let scored: Vec<(f64, bool)> = oof
        .iter()
        .zip(ex)
        .filter(|(p, _)| !p.is_nan())
        .map(|(p, e)| (*p, e.y == 1))
        .collect();
    Ok(CvReport {
        n_examples: ex.len(),
        n_positive: ex.iter().filter(|e| e.y == 1).count(),
        folds,
        block_m,
        roc_auc: crate::validate::roc_auc(&scored),
        average_precision: crate::validate::average_precision(&scored),
        best_f1: crate::validate::best_f1(&scored),
        per_fold_auc: per_fold,
    })
}

/// Read a generic attribute table: one numeric column is the 0/1 label,
/// `drop` columns are ignored, and every other column is a feature. Columns
/// named `e_m` and `n_m`, when present, give positions; otherwise they are NaN.
pub fn read_table(
    path: &Path,
    label: &str,
    drop: &[String],
) -> Result<(Vec<String>, Vec<Example>)> {
    let r =
        BufReader::new(File::open(path).with_context(|| format!("opening {}", path.display()))?);
    let mut lines = r.lines();
    let header = lines.next().context("empty table")??;
    let cols: Vec<String> = header.split(',').map(|c| c.trim().to_string()).collect();
    let il = cols
        .iter()
        .position(|c| c == label)
        .ok_or_else(|| anyhow!("label column {label} missing"))?;
    let pos = |n: &str| cols.iter().position(|c| c == n);
    let (ie, in_) = (pos("e_m"), pos("n_m"));
    let fi: Vec<usize> = (0..cols.len())
        .filter(|&i| i != il && Some(i) != ie && Some(i) != in_ && !drop.contains(&cols[i]))
        .collect();
    let names = fi.iter().map(|&i| cols[i].clone()).collect();
    let mut out = Vec::new();
    for (n, line) in lines.enumerate() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let v: Vec<&str> = line.split(',').map(str::trim).collect();
        let num = |i: usize| {
            v.get(i)
                .ok_or_else(|| anyhow!("row {}: too few columns", n + 2))?
                .parse::<f64>()
                .map_err(|e| anyhow!("row {}: {e}: {}", n + 2, v[i]))
        };
        let y = num(il)?;
        if y != 0.0 && y != 1.0 {
            bail!("row {}: label must be 0 or 1, got {y}", n + 2);
        }
        out.push(Example {
            x: fi.iter().map(|&i| num(i)).collect::<Result<_>>()?,
            y: y as u32,
            e_m: ie.map(num).transpose()?.unwrap_or(f64::NAN),
            n_m: in_.map(num).transpose()?.unwrap_or(f64::NAN),
        });
    }
    Ok((names, out))
}

/// Write labelled examples (features plus label and position) as CSV.
pub fn write_examples(path: &Path, cands: &[Candidate], xy_unit_m: f64) -> Result<()> {
    let mut w = BufWriter::new(File::create(path)?);
    writeln!(w, "e_m,n_m,label,{}", FEATURE_NAMES.join(","))?;
    for c in cands.iter().filter(|c| c.label >= 0) {
        let f: Vec<String> = features(&c.depression)
            .iter()
            .map(|v| format!("{v:.6}"))
            .collect();
        writeln!(
            w,
            "{:.2},{:.2},{},{}",
            c.depression.pit_x * xy_unit_m,
            c.depression.pit_y * xy_unit_m,
            c.label,
            f.join(",")
        )?;
    }
    w.flush()?;
    Ok(())
}

/// Read examples written by `write_examples` (several files may be concatenated by the caller).
pub fn read_examples(path: &Path) -> Result<Vec<Example>> {
    let r =
        BufReader::new(File::open(path).with_context(|| format!("opening {}", path.display()))?);
    let mut lines = r.lines();
    let header = lines.next().context("empty examples file")??;
    let cols: HashMap<&str, usize> = header.split(',').enumerate().map(|(i, c)| (c, i)).collect();
    let idx = |name: &str| {
        cols.get(name)
            .copied()
            .ok_or_else(|| anyhow!("column {name} missing"))
    };
    let (ie, in_, il) = (idx("e_m")?, idx("n_m")?, idx("label")?);
    let fi: Vec<usize> = FEATURE_NAMES
        .iter()
        .map(|n| idx(n))
        .collect::<Result<_>>()?;
    let mut out = Vec::new();
    for line in lines {
        let line = line?;
        let v: Vec<&str> = line.split(',').collect();
        let num = |i: usize| v[i].parse::<f64>().map_err(|e| anyhow!("{e}: {}", v[i]));
        out.push(Example {
            x: fi.iter().map(|&i| num(i)).collect::<Result<_>>()?,
            y: num(il)? as u32,
            e_m: num(ie)?,
            n_m: num(in_)?,
        });
    }
    Ok(out)
}
