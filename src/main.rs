//! Gramps-to-Zola CLI: converts a Gramps XML file into a Zola static
//! website with interlinked pages for every genealogy object.
//!
//! The pipeline follows three clearly separated stages (see
//! `docs/research/gramps-to-zola-plan.md`):
//!
//! 1. **Ingestion** — parse and validate the `.gramps` XML file.
//! 2. **Transformation** — build the cross-reference index.
//! 3. **Output** — scaffold the Zola project, generate pages, copy media.

mod cli;
mod error;
mod generator;
mod index;
mod model;
mod parser;
mod templates;
mod zola_init;

use clap::Parser;
use log::{info, warn};

use cli::Cli;

/// Configure `env_logger` from the `--verbose` flag:
/// default = warn, `-v` = info, `-vv` = debug, `-vvv` = trace.
fn init_logging(verbose: u8) {
    let level = match verbose {
        0 => "warn",
        1 => "info",
        2 => "debug",
        _ => "trace",
    };
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(level)).init();
}

fn run(args: &Cli) -> anyhow::Result<()> {
    // --- Stage 1: Ingestion (validate, do not transform) ---
    let (db, metadata) = parser::parse_file(&args.input)?;
    info!(
        "Parsed {} objects from {}",
        metadata.counts.total(),
        args.input.display()
    );

    // --- Stage 2: Transformation (build cross-reference index) ---
    let (idx, warnings) = index::build_index(&db);
    for w in &warnings {
        warn!(
            "Dangling reference: {} referenced handle {} ({})",
            db.gramps_id(w.source),
            w.missing_handle,
            w.context
        );
    }

    // --- Stage 3: Output (scaffold + generate + copy media) ---
    zola_init::scaffold(&args.output, &args.title, &metadata, args.force)?;

    let g = generator::Generator::new(&db, &idx, &args.output).with_source_file(&args.input);
    g.generate_home(&metadata)?;
    g.generate_people()?;
    g.generate_families()?;
    g.generate_events()?;
    g.generate_places()?;
    g.generate_sources()?;
    g.generate_media()?;
    g.generate_repositories()?;
    g.generate_notes()?;
    g.generate_timeline()?;
    g.generate_search()?;

    if !args.no_media {
        zola_init::copy_media(&db, &args.input, &args.output)?;
    }

    info!(
        "Done. Run `zola serve` in {} to preview.",
        args.output.display()
    );
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let args = Cli::parse();
    init_logging(args.verbose);

    let result = run(&args);
    if let Err(err) = &result {
        // Prepend the input/output paths for context on pipeline errors.
        let input = args.input.display();
        let output = args.output.display();
        eprintln!("error: converting {input} to {output}: {err}");
    }
    result
}
