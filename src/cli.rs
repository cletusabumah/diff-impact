//! Command-line interface.

use clap::Parser;

/// Finds the endpoints and tests affected by a git diff.
#[derive(Debug, Parser)]
#[command(name = "diff-impact", version, about, arg_required_else_help = true)]
pub struct Cli {}
