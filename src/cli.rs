//! CLI argument parsing with clap derive.

use clap::Parser;
use std::path::PathBuf;

/// Convert a Gramps XML file into a Zola static website.
#[derive(Parser, Debug)]
#[command(name = "gramps_to_zola", version, about)]
pub struct Cli {
    /// Path to the .gramps XML file
    pub input: PathBuf,

    /// Output directory for the Zola project
    pub output: PathBuf,

    /// Site title [default: "Family Genealogy"]
    #[arg(long, default_value = "Family Genealogy")]
    pub title: String,

    /// Skip copying media files
    #[arg(long)]
    pub no_media: bool,

    /// Overwrite an existing non-empty output directory
    #[arg(long)]
    pub force: bool,

    /// Increase verbosity (repeatable: -v info, -vv debug, -vvv trace)
    #[arg(short, long, action = clap::ArgAction::Count)]
    pub verbose: u8,
}
