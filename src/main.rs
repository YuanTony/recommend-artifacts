use anyhow::Result;
use artifacts as lib;
use clap::{Parser, Subcommand};
use indicatif::{ProgressBar, ProgressStyle};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "artifacts",
    version,
    about = "Recommend artifacts from a discovery set based on user preferences from a reference set, using AI-powered semantic tagging"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Import CSVs, fetch content, analyze images, generate descriptions, build taxonomy, and tag all items
    Ingest {
        /// Reference set CSV — well-known artifacts users will rank
        reference: PathBuf,
        /// Discovery set CSV — lesser-known artifacts to be recommended
        discovery: PathBuf,
        /// SQLite database file to create
        db: PathBuf,
        #[arg(long)]
        config: Option<PathBuf>,
        #[arg(long)]
        force: bool,
    },
    /// Rank favorites from the reference set, get recommendations from the discovery set
    Match {
        #[arg(long)]
        db: PathBuf,
        /// Comma-separated reference set item IDs, highest priority first
        #[arg(short = 'r', long)]
        ranked: String,
        #[arg(short = 'n', long)]
        top_n: Option<usize>,
        #[arg(short = 'd', long, default_value = "0.5")]
        decay: f64,
    },
}

fn make_progress_bar(len: u64, msg: &str) -> ProgressBar {
    let pb = ProgressBar::new(len);
    pb.set_style(
        ProgressStyle::default_bar()
            .template("{msg} [{bar:40.cyan/blue}] {pos}/{len}")
            .unwrap()
            .progress_chars("█▓░"),
    );
    pb.set_message(msg.to_string());
    pb
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Ingest {
            reference,
            discovery,
            db,
            config,
            force,
        } => {
            let cfg = lib::config::load_config(config.as_deref())?;

            let pb = std::cell::RefCell::new(None::<ProgressBar>);
            let last_phase = std::cell::RefCell::new(String::new());

            let progress = |current: u64, total: u64, phase: &str| {
                let mut lp = last_phase.borrow_mut();
                let mut pb_ref = pb.borrow_mut();
                if lp.as_str() != phase {
                    if let Some(old) = pb_ref.take() {
                        old.finish_and_clear();
                    }
                    let new_pb = make_progress_bar(total, phase);
                    new_pb.set_position(current);
                    *pb_ref = Some(new_pb);
                    *lp = phase.to_string();
                } else if let Some(ref p) = *pb_ref {
                    p.set_position(current);
                }
            };

            let warn = |msg: &str| eprintln!("  ⚠ {}", msg);

            eprintln!("Ingesting...");
            let result = lib::ingest_with_callbacks(
                lib::CsvInput::File(&reference),
                lib::CsvInput::File(&discovery),
                &db,
                &cfg,
                force,
                Some(&progress),
                &warn,
            )?;

            if let Some(p) = pb.borrow_mut().take() {
                p.finish_and_clear();
            }
            eprintln!("✓ Database created: {}", db.display());
            eprintln!(
                "✓ Tagged {} items against {} taxonomy tags",
                result.items_tagged,
                result.taxonomy.len()
            );
            eprintln!("  Tags: {}", result.taxonomy.join(", "));
            Ok(())
        }

        Commands::Match {
            db,
            ranked,
            top_n,
            decay,
        } => {
            let ranked_ids: Vec<i64> = ranked
                .split(',')
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(|s| {
                    s.parse::<i64>()
                        .map_err(|_| anyhow::anyhow!("Invalid ID: {}", s))
                })
                .collect::<Result<Vec<_>>>()?;

            let result = lib::match_items(&db, &ranked_ids, top_n, decay)?;

            // Print preference tags
            eprintln!("User preference tags:");
            for pt in &result.preference_tags {
                if pt.score >= 0.05 {
                    eprintln!("  {}: {:.2}", pt.tag, pt.score);
                }
            }
            eprintln!();

            // Print recommendations
            println!("rank,id,name,match_score,curator_preference,final_score,matching_tags");
            for r in &result.recommendations {
                let name_escaped = r.name.replace('"', "\"\"");
                println!(
                    "{},{},\"{}\",{:.4},{:.4},{:.4},\"{}\"",
                    r.rank,
                    r.id,
                    name_escaped,
                    r.match_score,
                    r.curator_preference,
                    r.final_score,
                    r.matching_tags
                );
            }
            Ok(())
        }
    }
}
