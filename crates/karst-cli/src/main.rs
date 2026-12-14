//! `karst`: find karst depressions and possible cave entrances in LiDAR DEMs.

mod fetch;

use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand, ValueEnum};
use karst_core::crs::Converter;
use karst_core::depressions::DepressionParams;
use karst_core::model::{self, Model};
use karst_core::output::Candidate;
use karst_core::pipeline::{DetectOptions, DetectOutput, detect};
use karst_core::{geotiff, output, validate};

#[derive(Parser)]
#[command(name = "karst", version, about)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Download KyFromAbove 2 ft DEM tiles (Kentucky) covering a lon/lat box.
    FetchKy(FetchArgs),
    /// Download Kentucky Geological Survey LiDAR sinkhole polygons for a lon/lat box (GeoJSON).
    FetchKgs(FetchKgsArgs),
    /// Find and score closed depressions in one or more aligned DEM GeoTIFFs.
    Detect(DetectArgs),
    /// Detect, then compare candidates with reference sinkholes or caves.
    Validate(ValidateArgs),
    /// Train a random forest on labelled examples from `validate`.
    Train(TrainArgs),
    /// Cross-validate a random forest on an external attribute table (CSV),
    /// e.g. a published sinkhole dataset, to compare with reported results.
    Benchmark(BenchmarkArgs),
}

#[derive(Args)]
struct BenchmarkArgs {
    /// CSV with a header row; all columns numeric.
    table: PathBuf,
    /// Name of the 0/1 label column.
    #[arg(long)]
    label: String,
    /// Columns to ignore (ids and the like). Repeatable.
    #[arg(long)]
    drop: Vec<String>,
    #[arg(long, default_value_t = 5)]
    folds: usize,
    /// Spatial block size in metres; used only when the table has e_m and n_m columns.
    #[arg(long, default_value_t = 2000.0)]
    block_m: f64,
    #[arg(long, default_value_t = 42)]
    seed: u64,
    /// Write the CV report here as JSON.
    #[arg(short, long)]
    out: Option<PathBuf>,
}

#[derive(Args)]
struct FetchArgs {
    /// min_lon,min_lat,max_lon,max_lat
    #[arg(
        long,
        value_delimiter = ',',
        allow_hyphen_values = true,
        required = true
    )]
    bbox: Vec<f64>,
    /// KyFromAbove acquisition phase (1: 2010-13, 2: 2019-23, 3: 2024+).
    #[arg(long, default_value_t = 2)]
    phase: u8,
    #[arg(short, long)]
    out: PathBuf,
    #[arg(long, default_value_t = 25)]
    max_tiles: usize,
}

#[derive(Args)]
struct FetchKgsArgs {
    /// min_lon,min_lat,max_lon,max_lat
    #[arg(
        long,
        value_delimiter = ',',
        allow_hyphen_values = true,
        required = true
    )]
    bbox: Vec<f64>,
    /// Output GeoJSON (keep it outside the git repository).
    #[arg(short, long)]
    out: PathBuf,
}

#[derive(Args)]
struct DemArgs {
    /// DEM GeoTIFFs. Several tiles on the same grid are mosaicked first.
    #[arg(required = true)]
    dems: Vec<PathBuf>,
    /// Minimum depression depth in metres.
    #[arg(long, default_value_t = 0.3)]
    min_depth: f32,
    /// Minimum depression area in square metres.
    #[arg(long, default_value_t = 15.0)]
    min_area: f64,
    /// Maximum depression area in square metres.
    #[arg(long, default_value_t = 200_000.0)]
    max_area: f64,
    /// Metres per elevation unit (default: from the file, else the horizontal unit).
    #[arg(long)]
    z_unit_m: Option<f64>,
    /// EPSG code to use when the GeoTIFF does not carry one.
    #[arg(long)]
    epsg: Option<u32>,
    /// Trained model (from `train`) to add a model_score to each candidate.
    #[arg(long)]
    model: Option<PathBuf>,
}

#[derive(Args)]
struct DetectArgs {
    #[command(flatten)]
    dem: DemArgs,
    /// Output directory (keep it outside the git repository).
    #[arg(short, long)]
    out: PathBuf,
    /// Also write depth, label and DEM (metres) rasters.
    #[arg(long)]
    rasters: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum ScoreField {
    Sinkhole,
    Cave,
    Model,
}

#[derive(Args)]
struct ValidateArgs {
    #[command(flatten)]
    dem: DemArgs,
    /// Reference features, GeoJSON in WGS84 (points and/or polygons).
    #[arg(long)]
    reference: PathBuf,
    /// Match distance in metres around each reference feature.
    #[arg(long, default_value_t = 5.0)]
    buffer_m: f64,
    /// Score to evaluate.
    #[arg(long, value_enum, default_value_t = ScoreField::Sinkhole)]
    score: ScoreField,
    #[arg(short, long)]
    out: PathBuf,
}

#[derive(Args)]
struct TrainArgs {
    /// Labelled example CSVs written by `validate` (examples.csv).
    #[arg(required = true)]
    examples: Vec<PathBuf>,
    /// Where to write the model JSON.
    #[arg(short, long)]
    out: PathBuf,
    #[arg(long, default_value_t = 5)]
    folds: usize,
    /// Spatial block size for cross-validation, metres.
    #[arg(long, default_value_t = 2000.0)]
    block_m: f64,
    /// Hold out one examples file at a time (leave-one-area-out) instead of spatial blocks.
    #[arg(long)]
    by_file: bool,
}

fn main() -> Result<()> {
    match Cli::parse().cmd {
        Cmd::FetchKy(a) => {
            if a.bbox.len() != 4 {
                bail!("--bbox needs four numbers");
            }
            let paths = fetch::fetch_ky(
                [a.bbox[0], a.bbox[1], a.bbox[2], a.bbox[3]],
                a.phase,
                &a.out,
                a.max_tiles,
            )?;
            for p in paths {
                println!("{}", p.display());
            }
            Ok(())
        }
        Cmd::FetchKgs(a) => {
            if a.bbox.len() != 4 {
                bail!("--bbox needs four numbers");
            }
            let n =
                fetch::fetch_kgs_sinkholes([a.bbox[0], a.bbox[1], a.bbox[2], a.bbox[3]], &a.out)?;
            eprintln!("{n} sinkholes -> {}", a.out.display());
            Ok(())
        }
        Cmd::Detect(a) => run_detect(a),
        Cmd::Validate(a) => run_validate(a),
        Cmd::Train(a) => run_train(a),
        Cmd::Benchmark(a) => run_benchmark(a),
    }
}

fn run_dem(a: &DemArgs) -> Result<DetectOutput> {
    let opts = DetectOptions {
        params: DepressionParams {
            min_depth: a.min_depth,
            min_area: a.min_area,
            max_area: a.max_area,
            ..Default::default()
        },
        z_unit_m: a.z_unit_m,
        epsg: a.epsg,
    };
    let mut res = detect(&a.dems, &opts)?;
    if let Some(m) = &a.model {
        let model = Model::load(m)?;
        let p = model.score_candidates(&res.candidates)?;
        for (c, s) in res.candidates.iter_mut().zip(p) {
            c.scores.model_score = Some(s);
        }
    }
    Ok(res)
}

fn write_candidates(dir: &Path, cands: &mut [Candidate]) -> Result<()> {
    cands.sort_by(|x, y| y.scores.sinkhole_score.total_cmp(&x.scores.sinkhole_score));
    output::write_geojson(&dir.join("candidates.geojson"), cands)?;
    output::write_csv(&dir.join("candidates.csv"), cands)?;
    Ok(())
}

fn run_detect(a: DetectArgs) -> Result<()> {
    let t = Instant::now();
    std::fs::create_dir_all(&a.out)?;
    let mut res = run_dem(&a.dem)?;
    write_candidates(&a.out, &mut res.candidates)?;
    if a.rasters {
        geotiff::write_f32(&a.out.join("depth_m.tif"), &res.result.depth)?;
        geotiff::write_u32(&a.out.join("labels.tif"), &res.result.labels)?;
        geotiff::write_f32(&a.out.join("dem_m.tif"), &res.dem)?;
    }
    let strong = res
        .candidates
        .iter()
        .filter(|c| c.scores.sinkhole_score >= 0.5)
        .count();
    eprintln!(
        "{} x {} cells, {} depressions ({} with sinkhole score >= 0.5) in {:.1}s -> {}",
        res.dem.width,
        res.dem.height,
        res.candidates.len(),
        strong,
        t.elapsed().as_secs_f64(),
        a.out.display()
    );
    Ok(())
}

fn run_validate(a: ValidateArgs) -> Result<()> {
    std::fs::create_dir_all(&a.out)?;
    let mut res = run_dem(&a.dem)?;
    let epsg = res
        .dem
        .georef
        .epsg
        .context("DEM has no EPSG code; pass --epsg")?;
    let conv = Converter::from_epsg(epsg)?;
    let refs = validate::clip_to_raster(validate::read_reference(&a.reference, &conv)?, &res.dem);
    if refs.is_empty() {
        bail!("no reference features fall on the DEM");
    }
    let (name, f): (&str, fn(&Candidate) -> f64) = match a.score {
        ScoreField::Sinkhole => ("sinkhole_score", |c| c.scores.sinkhole_score),
        ScoreField::Cave => ("cave_score", |c| c.scores.cave_score),
        ScoreField::Model => ("model_score", |c| c.scores.model_score.unwrap_or(f64::NAN)),
    };
    if matches!(a.score, ScoreField::Model) && a.dem.model.is_none() {
        bail!("--score model needs --model");
    }
    let report = validate::evaluate(
        &mut res.candidates,
        &refs,
        a.buffer_m,
        res.dem.georef.xy_unit_m,
        name,
        f,
    );
    std::fs::write(
        a.out.join("report.json"),
        serde_json::to_string_pretty(&report)?,
    )?;
    model::write_examples(
        &a.out.join("examples.csv"),
        &res.candidates,
        res.dem.georef.xy_unit_m,
    )?;
    write_candidates(&a.out, &mut res.candidates)?;
    let b = &report.best_f2;
    eprintln!(
        "{} candidates, {} reference features. Reachable recall {:.2}. ROC AUC {:.3}, AP {:.3}. Best F2 {:.3} at {} >= {:.2} (precision {:.2}, recall {:.2})",
        report.n_candidates,
        report.n_reference,
        report.max_recall,
        report.roc_auc,
        report.average_precision,
        b.f2,
        name,
        b.threshold,
        b.precision,
        b.recall
    );
    Ok(())
}

fn run_train(a: TrainArgs) -> Result<()> {
    let mut ex = Vec::new();
    let mut group = Vec::new();
    for (k, p) in a.examples.iter().enumerate() {
        let e = model::read_examples(p)?;
        group.extend(std::iter::repeat_n(k, e.len()));
        ex.extend(e);
    }
    let cv = if a.by_file {
        if a.examples.len() < 2 {
            bail!("--by-file needs at least two examples files");
        }
        model::cross_validate_groups(&ex, &group)?
    } else {
        model::cross_validate(&ex, a.folds, a.block_m)?
    };
    let split = if a.by_file {
        format!("Leave-one-file-out ({} areas)", cv.folds)
    } else {
        format!("Spatial {}-fold ({} m blocks)", cv.folds, cv.block_m)
    };
    eprintln!(
        "{} examples ({} positive). {split} CV: ROC AUC {:.3}, AP {:.3}, best F1 {:.3} \
         (precision {:.3}, recall {:.3} at p >= {:.3})",
        cv.n_examples,
        cv.n_positive,
        cv.roc_auc,
        cv.average_precision,
        cv.best_f1.f1,
        cv.best_f1.precision,
        cv.best_f1.recall,
        cv.best_f1.threshold
    );
    if a.by_file {
        for (p, auc) in a.examples.iter().zip(&cv.per_fold_auc) {
            eprintln!("  {}: AUC {auc:.3}", p.display());
        }
    }
    let m = Model::fit(&ex)?;
    m.save(&a.out)?;
    std::fs::write(
        a.out.with_extension("cv.json"),
        serde_json::to_string_pretty(&cv)?,
    )?;
    Ok(())
}

fn run_benchmark(a: BenchmarkArgs) -> Result<()> {
    let (names, ex) = model::read_table(&a.table, &a.label, &a.drop)?;
    let spatial = ex.iter().all(|e| e.e_m.is_finite() && e.n_m.is_finite());
    let t0 = Instant::now();
    let cv = if spatial {
        model::cross_validate_named(&ex, &names, a.folds, a.block_m)?
    } else {
        model::cross_validate_random(&ex, &names, a.folds, a.seed)?
    };
    eprintln!(
        "{} examples ({} positive), {} features. {} {}-fold CV: ROC AUC {:.3}, AP {:.3}, \
         best F1 {:.3} (precision {:.3}, recall {:.3} at p >= {:.3}) in {:.0} s",
        cv.n_examples,
        cv.n_positive,
        names.len(),
        if spatial {
            "Spatial-block"
        } else {
            "Stratified random"
        },
        cv.folds,
        cv.roc_auc,
        cv.average_precision,
        cv.best_f1.f1,
        cv.best_f1.precision,
        cv.best_f1.recall,
        cv.best_f1.threshold,
        t0.elapsed().as_secs_f64()
    );
    if let Some(out) = &a.out {
        std::fs::write(out, serde_json::to_string_pretty(&cv)?)?;
    }
    Ok(())
}
