//! `karst`: find karst depressions and possible cave entrances in LiDAR DEMs.

mod entrances;
mod fetch;
mod maphtml;
mod nationalmap;
mod region;
mod regionmap;
mod usgs3dep;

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
    /// Download a Kentucky Geological Survey layer (sinkholes, springs, dye traces) for a lon/lat box.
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
    /// Write per-cell training samples for the cave entrance model from DEM tiles
    /// and known openings (presence-background sampling).
    EntranceSamples(EntranceSamplesArgs),
    /// Spatial cross-validation of the cave entrance model, scored as the share of
    /// each held-out tile ranked above its known openings.
    EntranceCv(EntranceCvArgs),
    /// Train the cave entrance model on all samples from `entrance-samples`.
    EntranceTrain(EntranceTrainArgs),
    /// Score DEM tiles with a cave entrance model and write the best-scoring
    /// spots as candidate openings (keep the output private).
    EntranceMap(EntranceMapArgs),
    /// Rank known openings on new tiles with an already-trained entrance model
    /// (for example a Kentucky model on Tennessee 3DEP tiles).
    EntranceEval(EntranceEvalArgs),
    /// Cut windows of USGS 3DEP 1 m DEM tiles around points (public bucket).
    #[command(name = "fetch-3dep")]
    Fetch3dep(Fetch3depArgs),
    /// Write a single-file HTML map of known openings, suspected openings and
    /// a heat map of the best chances (keep it private).
    MapHtml(MapHtmlArgs),
    /// Plan a region run: KyFromAbove tiles near karst rock, grouped in blocks.
    RegionPlan(RegionPlanArgs),
    /// Score every cell of a region with the entrance model, job by job
    /// (download, score, delete). Restartable: finished jobs are skipped.
    RegionRun(RegionRunArgs),
    /// Single-file HTML map of region runs: heat of best chances, strongest
    /// suspected openings and known openings (keep it private).
    RegionMap(RegionMapArgs),
    /// Static web site of every region run on one map: tiled heat, suspected
    /// openings, best picks and known openings, optionally password-encrypted.
    NationalMap(NationalMapArgs),
}

#[derive(Args)]
struct NationalMapArgs {
    /// A state's result folders, as LABEL=DIR[,DIR...] (searched recursively). Repeatable.
    #[arg(long, required = true)]
    run: Vec<String>,
    /// Heat images from a `region-map` HTML for a state without `.cells.bin`
    /// grids, as LABEL=FILE. Repeatable.
    #[arg(long)]
    heat_html: Vec<String>,
    /// Known openings (WGS84 GeoJSON points). Repeatable.
    #[arg(long)]
    known: Vec<PathBuf>,
    /// JSON object: label -> {name, kind, note}.
    #[arg(long)]
    meta: Option<PathBuf>,
    #[arg(long, default_value_t = 10)]
    heat_zoom: u32,
    #[arg(long, default_value_t = 4)]
    min_zoom: u32,
    #[arg(long, default_value_t = 0.5)]
    hot_score: f32,
    #[arg(long, value_enum, default_value_t = regionmap::HeatMode::Depressions)]
    heat: regionmap::HeatMode,
    #[arg(long, default_value_t = 4)]
    smooth_px: u32,
    /// Keep suspected openings in this top share of their state.
    #[arg(long, default_value_t = 0.5)]
    keep_top: f64,
    /// Best picks per state (far from known openings).
    #[arg(long, default_value_t = 150)]
    top_per_state: usize,
    #[arg(long, default_value_t = 300.0)]
    top_min_known_m: f64,
    /// Best picks of one state are at least about this far apart (metres).
    #[arg(long, default_value_t = 3000.0)]
    top_spacing_m: f64,
    #[arg(long, default_value = "karst-scout cave map")]
    title: String,
    /// Encrypt the data with the password in this environment variable.
    #[arg(long)]
    password_env: Option<String>,
    #[arg(short, long)]
    out: PathBuf,
}

#[derive(Args)]
struct RegionMapArgs {
    /// Output directory of `region-run` with a label, as DIR=LABEL. Repeatable.
    #[arg(long, required = true)]
    run: Vec<String>,
    /// Known openings (WGS84 GeoJSON points). Repeatable.
    #[arg(long)]
    known: Vec<PathBuf>,
    /// Zoom of the heat image (10 is about 120 m pixels).
    #[arg(long, default_value_t = 10)]
    zoom: u32,
    /// A 30 m cell counts towards the heat when its best score reaches this.
    #[arg(long, default_value_t = 0.5)]
    hot_score: f32,
    /// Suspected openings kept per run, best first.
    #[arg(long, default_value_t = 40_000)]
    max_cands: usize,
    #[arg(long, default_value_t = 0.5)]
    min_cand_score: f64,
    #[arg(long, default_value = "karst-scout cave map")]
    title: String,
    /// What the heat layer shows.
    #[arg(long, value_enum, default_value_t = regionmap::HeatMode::Depressions)]
    heat: regionmap::HeatMode,
    /// Average the heat over this many pixels around each pixel.
    #[arg(long, default_value_t = 4)]
    smooth_px: u32,
    #[arg(short, long)]
    out: PathBuf,
}

#[derive(Args)]
struct RegionPlanArgs {
    /// KyFromAbove DEM tile grid (GeoPackage with tilename, aws_url).
    #[arg(long, required_unless_present = "usgs_index")]
    ky_grid: Option<PathBuf>,
    /// Or a USGS 3DEP 1 m tile index CSV from `fetch-3dep` (one job per tile).
    #[arg(long)]
    usgs_index: Option<PathBuf>,
    /// Cache of 3DEP tile EPSG codes (CSV), read from the files when missing.
    #[arg(long)]
    epsg_cache: Option<PathBuf>,
    /// Skip 3DEP tiles lying wholly west of this longitude.
    #[arg(long, allow_hyphen_values = true)]
    west_limit_lon: Option<f64>,
    /// Karst polygons (WGS84 GeoJSON), e.g. the KGS karst potential map.
    #[arg(long)]
    mask: Option<PathBuf>,
    /// Property of the mask polygons that marks karst.
    #[arg(long, default_value = "KARST")]
    mask_field: String,
    /// Values of that property that count as karst (comma separated).
    #[arg(long, default_value = "INTENSE,PRONE", value_delimiter = ',')]
    mask_values: Vec<String>,
    /// Keep tiles within this distance of karst, metres.
    #[arg(long, default_value_t = 2000.0)]
    buffer_m: f64,
    /// Tiles per block side.
    #[arg(long, default_value_t = 4)]
    block: u32,
    #[arg(short, long)]
    out: PathBuf,
}

#[derive(Args)]
struct RegionRunArgs {
    /// Jobs file from `region-plan`.
    #[arg(long)]
    jobs: PathBuf,
    /// Model from `entrance-train`.
    #[arg(long)]
    model: PathBuf,
    /// Known openings (WGS84 GeoJSON points), for distance to the nearest known.
    #[arg(long)]
    openings: PathBuf,
    /// Sinkholes and springs, needed when the model uses context features.
    #[arg(long)]
    sinkholes: Option<PathBuf>,
    #[arg(long)]
    springs: Option<PathBuf>,
    /// This process runs jobs i, i+n, i+2n, ... given as i/n.
    #[arg(long, default_value = "0/1")]
    shard: String,
    /// Scratch directory for downloads.
    #[arg(long)]
    work: PathBuf,
    /// Output directory (keep it outside the git repository).
    #[arg(short, long)]
    out: PathBuf,
    #[arg(long, default_value_t = 2)]
    factor: usize,
    /// Window size (cells after downsampling) and overlap margin.
    #[arg(long, default_value_t = 2500)]
    window: usize,
    #[arg(long, default_value_t = 160)]
    margin: usize,
    #[arg(long, default_value_t = 3)]
    stride: usize,
    /// Heat-map bin size, metres.
    #[arg(long, default_value_t = 30.0)]
    bin_m: f64,
    #[arg(long, default_value_t = 30.0)]
    min_sep_m: f64,
    #[arg(long, default_value_t = 0.3)]
    min_score: f64,
    #[arg(long, default_value_t = 10.0)]
    cands_per_km2: f64,
    /// Depth (m) of a closed depression counted in the karst-intensity layer.
    #[arg(long, default_value_t = 0.3)]
    depression_m: f32,
}

#[derive(Args)]
struct MapHtmlArgs {
    /// Known openings (WGS84 GeoJSON points). Repeatable.
    #[arg(long)]
    known: Vec<PathBuf>,
    /// Candidates from `entrance-map`. Repeatable.
    #[arg(long, required = true)]
    candidates: Vec<PathBuf>,
    #[arg(long, default_value = "karst-scout cave map")]
    title: String,
    #[arg(short, long)]
    out: PathBuf,
}

#[derive(Args)]
struct Fetch3depArgs {
    /// WGS84 GeoJSON points to cover.
    #[arg(long)]
    points: PathBuf,
    /// Only index projects whose names start with these (e.g. TN_). Repeatable.
    #[arg(long)]
    project_prefix: Vec<String>,
    /// Tile index cache (CSV); built by listing the bucket when missing.
    #[arg(long)]
    index: PathBuf,
    /// Window size in metres.
    #[arg(long, default_value_t = 1524.0)]
    window_m: f64,
    #[arg(short, long)]
    out: PathBuf,
}

#[derive(Args)]
struct EntranceEvalArgs {
    #[command(flatten)]
    input: EntranceInputs,
    /// Model from `entrance-train`; its first N features must match the tiles.
    #[arg(long)]
    model: PathBuf,
    #[arg(long, default_value_t = 3)]
    stride: usize,
    #[arg(long, default_value_t = 10.0)]
    radius_m: f64,
    #[arg(short, long)]
    out: PathBuf,
}

#[derive(Args)]
struct EntranceTrainArgs {
    /// Samples CSV from `entrance-samples`.
    samples: PathBuf,
    #[arg(long, default_value_t = 100)]
    n_trees: u16,
    /// Leave out the context features (distances to sinkholes and springs).
    #[arg(long)]
    terrain_only: bool,
    #[arg(short, long)]
    out: PathBuf,
}

#[derive(Args)]
struct EntranceMapArgs {
    #[command(flatten)]
    input: EntranceInputs,
    /// Model from `entrance-train`.
    #[arg(long)]
    model: PathBuf,
    #[arg(long, default_value_t = 3)]
    stride: usize,
    /// Minimum spacing between candidates, metres.
    #[arg(long, default_value_t = 30.0)]
    min_sep_m: f64,
    /// Candidates kept per tile.
    #[arg(long, default_value_t = 25)]
    top: usize,
    /// Output GeoJSON (keep it outside the git repository).
    #[arg(short, long)]
    out: PathBuf,
}

#[derive(Args)]
struct EntranceInputs {
    /// DEM tiles, each processed on its own. All must share one CRS.
    #[arg(required = true)]
    tiles: Vec<PathBuf>,
    /// Known openings, WGS84 GeoJSON points with a `kind` property
    /// (cave, swallet, karst window).
    #[arg(long)]
    openings: PathBuf,
    /// Mapped sinkholes (points or polygons), for context features.
    #[arg(long)]
    sinkholes: PathBuf,
    /// Springs (points), for context features.
    #[arg(long)]
    springs: PathBuf,
    /// Downsampling factor applied to each tile before computing features.
    #[arg(long, default_value_t = 2)]
    factor: usize,
    /// Add point-cloud features from KyFromAbove COPC tiles, caching the
    /// computed layers in this directory (keep it outside the repository).
    #[arg(long)]
    pc_cache: Option<PathBuf>,
    /// Add bedrock geology features (Kentucky: KGS 1:24,000 lithology),
    /// caching each tile's polygons in this directory.
    #[arg(long)]
    geo_cache: Option<PathBuf>,
}

impl EntranceInputs {
    fn geo(&self) -> Option<entrances::GeoSource> {
        self.geo_cache.as_ref().map(|d| entrances::GeoSource {
            cache_dir: d.clone(),
        })
    }

    fn pc(&self) -> Option<entrances::PcSource> {
        self.pc_cache.as_ref().map(|d| entrances::PcSource {
            cache_dir: d.clone(),
        })
    }
}

#[derive(Args)]
struct EntranceSamplesArgs {
    #[command(flatten)]
    input: EntranceInputs,
    /// Presence cells are drawn within this distance of an opening (position error).
    #[arg(long, default_value_t = 8.0)]
    pos_radius_m: f64,
    #[arg(long, default_value_t = 15)]
    pos_per_opening: usize,
    #[arg(long, default_value_t = 200)]
    background_per_tile: usize,
    /// Background cells keep at least this far from any known opening.
    #[arg(long, default_value_t = 50.0)]
    exclude_m: f64,
    #[arg(short, long)]
    out: PathBuf,
}

#[derive(Args)]
struct EntranceCvArgs {
    #[command(flatten)]
    input: EntranceInputs,
    /// Samples CSV from `entrance-samples`.
    #[arg(long)]
    samples: PathBuf,
    #[arg(long, default_value_t = 5)]
    folds: usize,
    /// Spatial block size for folds, metres.
    #[arg(long, default_value_t = 20_000.0)]
    block_m: f64,
    #[arg(long, default_value_t = 100)]
    n_trees: u16,
    /// Score every n-th cell of the (downsampled) grid.
    #[arg(long, default_value_t = 3)]
    stride: usize,
    /// An opening's score is the best score within this distance.
    #[arg(long, default_value_t = 10.0)]
    radius_m: f64,
    /// Only the terrain model (by default a second model with context features
    /// such as distance to sinkholes and springs is also scored).
    #[arg(long)]
    terrain_only: bool,
    /// Output JSON report.
    #[arg(short, long)]
    out: PathBuf,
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
    #[arg(long, value_enum, default_value_t = fetch::KgsLayer::Sinkholes)]
    layer: fetch::KgsLayer,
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
            let bbox = [a.bbox[0], a.bbox[1], a.bbox[2], a.bbox[3]];
            let n = fetch::fetch_kgs(a.layer, bbox, &a.out)?;
            eprintln!("{n} features -> {}", a.out.display());
            Ok(())
        }
        Cmd::Detect(a) => run_detect(a),
        Cmd::Validate(a) => run_validate(a),
        Cmd::Train(a) => run_train(a),
        Cmd::Benchmark(a) => run_benchmark(a),
        Cmd::EntranceSamples(a) => run_entrance_samples(a),
        Cmd::EntranceCv(a) => run_entrance_cv(a),
        Cmd::EntranceTrain(a) => run_entrance_train(a),
        Cmd::EntranceMap(a) => run_entrance_map(a),
        Cmd::EntranceEval(a) => run_entrance_eval(a),
        Cmd::RegionPlan(a) => {
            let mask = match &a.mask {
                Some(m) => Some(region::Mask::from_geojson(
                    m,
                    &a.mask_field,
                    &a.mask_values,
                    250.0,
                )?),
                None => None,
            };
            let jobs = match (&a.ky_grid, &a.usgs_index) {
                (Some(g), _) => region::plan_ky(g, mask.as_ref(), a.buffer_m, a.block)?,
                (None, Some(i)) => {
                    let cache = a
                        .epsg_cache
                        .clone()
                        .unwrap_or_else(|| i.with_extension("epsg.csv"));
                    region::plan_3dep(i, &cache, mask.as_ref(), a.buffer_m, a.west_limit_lon)?
                }
                _ => bail!("give --ky-grid or --usgs-index"),
            };
            region::write_jobs(&a.out, &jobs)?;
            Ok(())
        }
        Cmd::RegionRun(a) => {
            let (i, n) = a
                .shard
                .split_once('/')
                .and_then(|(i, n)| Some((i.parse().ok()?, n.parse().ok()?)))
                .context("--shard must look like 0/3")?;
            let jobs = region::read_jobs(&a.jobs)?;
            let model = Model::load(&a.model)?;
            let src = region::ContextSource {
                openings: a.openings.clone(),
                sinkholes: a.sinkholes.clone(),
                springs: a.springs.clone(),
            };
            let p = region::RunParams {
                work: a.work.clone(),
                out: a.out.clone(),
                factor: a.factor,
                window: a.window,
                margin: a.margin,
                stride: a.stride,
                bin_m: a.bin_m,
                min_sep_m: a.min_sep_m,
                min_score: a.min_score,
                cands_per_km2: a.cands_per_km2,
                depression_m: a.depression_m,
            };
            region::run(&jobs, (i, n), &model, &src, &p)
        }
        Cmd::RegionMap(a) => {
            let runs = a
                .run
                .iter()
                .map(|r| {
                    let (d, l) = r.split_once('=').unwrap_or((r.as_str(), r.as_str()));
                    regionmap::RunInput {
                        dir: PathBuf::from(d),
                        label: l.to_string(),
                    }
                })
                .collect::<Vec<_>>();
            let p = regionmap::MapParams {
                zoom: a.zoom,
                hot_score: a.hot_score,
                max_cands: a.max_cands,
                min_cand_score: a.min_cand_score,
                title: a.title.clone(),
                heat: a.heat,
                smooth_px: a.smooth_px,
            };
            regionmap::write(&runs, &a.known, &p, &a.out)
        }
        Cmd::NationalMap(a) => {
            let mut html: std::collections::HashMap<String, PathBuf> = a
                .heat_html
                .iter()
                .filter_map(|s| {
                    s.split_once('=')
                        .map(|(l, f)| (l.to_string(), PathBuf::from(f)))
                })
                .collect();
            let runs = a
                .run
                .iter()
                .map(|r| {
                    let (l, d) = r.split_once('=').context("--run wants LABEL=DIR")?;
                    Ok(nationalmap::StateRun {
                        label: l.to_string(),
                        dirs: d.split(',').map(PathBuf::from).collect(),
                        heat_html: html.remove(l),
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            let meta = match &a.meta {
                Some(m) => serde_json::from_slice(&std::fs::read(m)?)?,
                None => serde_json::json!({}),
            };
            let password = match &a.password_env {
                Some(v) => Some(std::env::var(v).with_context(|| format!("{v} is not set"))?),
                None => None,
            };
            let p = nationalmap::Params {
                heat_zoom: a.heat_zoom,
                min_zoom: a.min_zoom,
                hot_score: a.hot_score,
                smooth_px: a.smooth_px,
                heat: a.heat,
                keep_top: a.keep_top,
                top_per_state: a.top_per_state,
                top_min_known_m: a.top_min_known_m,
                top_spacing_m: a.top_spacing_m,
                title: a.title.clone(),
                password,
            };
            nationalmap::build(&runs, &a.known, &meta, &p, &a.out)
        }
        Cmd::MapHtml(a) => {
            let k: Vec<&Path> = a.known.iter().map(|p| p.as_path()).collect();
            let c: Vec<&Path> = a.candidates.iter().map(|p| p.as_path()).collect();
            maphtml::write(&k, &c, &a.title, &a.out)?;
            eprintln!("map -> {}", a.out.display());
            Ok(())
        }
        Cmd::Fetch3dep(a) => {
            let pts: Vec<(f64, f64)> = entrances::read_points(&a.points, None)?
                .into_iter()
                .map(|(x, y, _)| (x, y))
                .collect();
            let idx = usgs3dep::index(&a.project_prefix, &a.index)?;
            eprintln!("{} tiles in index", idx.len());
            let paths = usgs3dep::fetch_windows(&pts, &idx, &a.out, a.window_m)?;
            for p in paths {
                println!("{}", p.display());
            }
            Ok(())
        }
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

fn run_entrance_samples(a: EntranceSamplesArgs) -> Result<()> {
    let i = &a.input;
    let ctx = entrances::load_context(&i.tiles[0], &i.openings, &i.sinkholes, &i.springs)?;
    let p = entrances::SampleParams {
        pos_radius_m: a.pos_radius_m,
        pos_per_opening: a.pos_per_opening,
        background_per_tile: a.background_per_tile,
        exclude_m: a.exclude_m,
    };
    let t0 = Instant::now();
    let mut lines = Vec::new();
    let pc = i.pc();
    let geo = i.geo();
    for (k, path) in i.tiles.iter().enumerate() {
        match entrances::Tile::load(path, i.factor, pc.as_ref(), geo.as_ref()) {
            Ok(tile) => lines.extend(entrances::sample_tile(&tile, &ctx, &p)),
            Err(e) => eprintln!("skipping {}: {e:#}", path.display()),
        }
        if k % 50 == 0 {
            eprintln!(
                "{} / {} tiles, {} rows, {:.0} s",
                k + 1,
                i.tiles.len(),
                lines.len(),
                t0.elapsed().as_secs_f64()
            );
        }
    }
    entrances::write_lines(
        &a.out,
        &entrances::sample_header(pc.is_some(), geo.is_some()),
        &lines,
    )?;
    let pos = lines
        .iter()
        .filter(|l| l.split(',').nth(1) == Some("1"))
        .count();
    eprintln!(
        "{} rows ({pos} presence) -> {}",
        lines.len(),
        a.out.display()
    );
    Ok(())
}

fn run_entrance_cv(a: EntranceCvArgs) -> Result<()> {
    let i = &a.input;
    let n_raster = karst_core::entrance::RASTER_FEATURES.len();
    let pc = i.pc();
    let n_pc = if pc.is_some() {
        karst_core::pointcloud::PC_FEATURES.len()
    } else {
        0
    };
    let geo = i.geo();
    let n_geo = if geo.is_some() {
        karst_core::geology::GEO_FEATURES.len()
    } else {
        0
    };
    let n_all = n_raster + n_pc + n_geo + entrances::CONTEXT_FEATURES.len();
    let all: Vec<usize> = (0..n_all).collect();
    let n_cols = entrances::sample_feature_count(&a.samples)?;
    if n_cols != n_all {
        bail!(
            "samples have {n_cols} features, expected {n_all}: use the same --pc-cache and --geo-cache settings as entrance-samples"
        );
    }
    let samples = entrances::read_samples(&a.samples, &all)?;
    let mut feature_sets = vec![("terrain".to_string(), (0..n_raster).collect::<Vec<_>>())];
    if n_pc > 0 {
        feature_sets.push((
            "terrain_pointcloud".to_string(),
            (0..n_raster + n_pc).collect(),
        ));
    }
    if n_geo > 0 {
        feature_sets.push((
            format!(
                "terrain{}_geology",
                if n_pc > 0 { "_pointcloud" } else { "" }
            ),
            (0..n_raster + n_pc + n_geo).collect(),
        ));
    }
    if !a.terrain_only {
        feature_sets.push(("all".to_string(), all));
    }
    let ctx = entrances::load_context(&i.tiles[0], &i.openings, &i.sinkholes, &i.springs)?;
    let p = entrances::CvParams {
        folds: a.folds,
        block_m: a.block_m,
        n_trees: a.n_trees,
        stride: a.stride,
        radius_m: a.radius_m,
        factor: i.factor,
        feature_sets,
        pc,
        geo,
    };
    let (names, rows) = entrances::cross_validate(&samples, &i.tiles, &ctx, &p)?;
    let mut report = serde_json::Map::new();
    for (label, kind) in [
        ("all", None),
        ("cave", Some(1u8)),
        ("swallet", Some(2)),
        ("karst_window", Some(3)),
    ] {
        let s = entrances::summarise(&rows, &names, kind);
        eprintln!("{label}:");
        for r in &s {
            eprintln!(
                "  {:16} n {:4}  median share above {:.4}  top 1% {:4}  top 5% {:4}  top 10% {:4}",
                r.scorer, r.n, r.median_share_above, r.top_1pct, r.top_5pct, r.top_10pct
            );
        }
        report.insert(label.to_string(), serde_json::to_value(s)?);
    }
    report.insert("features".into(), serde_json::to_value(&samples.names)?);
    let lines: Vec<String> = rows
        .iter()
        .map(|r| {
            let v: Vec<String> = r.share_above.iter().map(|x| format!("{x:.5}")).collect();
            format!("{},{},{}", r.tile, r.kind, v.join(","))
        })
        .collect();
    entrances::write_lines(
        &a.out.with_extension("openings.csv"),
        &format!("tile,kind,{}", names.join(",")),
        &lines,
    )?;
    std::fs::write(&a.out, serde_json::to_string_pretty(&report)?)?;
    Ok(())
}

fn run_entrance_train(a: EntranceTrainArgs) -> Result<()> {
    let n_cols = entrances::sample_feature_count(&a.samples)?;
    let n = if a.terrain_only {
        karst_core::entrance::RASTER_FEATURES.len()
    } else {
        n_cols
    };
    let keep: Vec<usize> = (0..n).collect();
    let s = entrances::read_samples(&a.samples, &keep)?;
    let m = Model::fit_with(&s.ex, s.names.clone(), a.n_trees, 42)?;
    m.save(&a.out)?;
    eprintln!(
        "{} samples, {} features -> {}",
        s.ex.len(),
        n,
        a.out.display()
    );
    Ok(())
}

fn run_entrance_map(a: EntranceMapArgs) -> Result<()> {
    let i = &a.input;
    let model = Model::load(&a.model)?;
    let ctx = entrances::load_context(&i.tiles[0], &i.openings, &i.sinkholes, &i.springs)?;
    let mut all = Vec::new();
    for path in &i.tiles {
        let tile = entrances::Tile::load(path, i.factor, i.pc().as_ref(), i.geo().as_ref())?;
        let epsg = tile.dem.georef.epsg.context("tile has no EPSG code")?;
        let conv = Converter::from_epsg(epsg)?;
        all.extend(entrances::map_tile(
            &tile,
            &ctx,
            &model,
            &conv,
            a.stride,
            a.min_sep_m,
            a.top,
        )?);
    }
    all.sort_by(|x, y| y.score.total_cmp(&x.score));
    entrances::write_candidates(&a.out, &all)?;
    eprintln!("{} candidates -> {}", all.len(), a.out.display());
    Ok(())
}

fn run_entrance_eval(a: EntranceEvalArgs) -> Result<()> {
    let i = &a.input;
    let model = Model::load(&a.model)?;
    let ctx = entrances::load_context(&i.tiles[0], &i.openings, &i.sinkholes, &i.springs)?;
    let keep: Vec<usize> = (0..model.feature_names.len()).collect();
    let mut rows = Vec::new();
    for path in &i.tiles {
        let tile = match entrances::Tile::load(path, i.factor, i.pc().as_ref(), i.geo().as_ref()) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("skipping {}: {e:#}", path.display());
                continue;
            }
        };
        rows.extend(entrances::rank_tile(
            &tile,
            &ctx,
            &[(&model, keep.as_slice())],
            a.stride,
            a.radius_m,
        )?);
    }
    let mut names = vec!["model".to_string()];
    names.extend(entrances::BASELINES.iter().map(|(n, _)| n.to_string()));
    let s = entrances::summarise(&rows, &names, None);
    for r in &s {
        eprintln!(
            "  {:16} n {:4}  median share above {:.4}  top 1% {:4}  top 5% {:4}  top 10% {:4}",
            r.scorer, r.n, r.median_share_above, r.top_1pct, r.top_5pct, r.top_10pct
        );
    }
    std::fs::write(&a.out, serde_json::to_string_pretty(&s)?)?;
    Ok(())
}
