mod atomic_file;
mod cli;
mod docs;
mod gitignore;
mod handlers;
mod http_date;
mod legacy_cleanup;
mod onboarding;
mod output;
mod skills;
mod ste_onboarding;
mod wiki;

use anyhow::Context;
use clap::Parser;
use cli::Cli;

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let quiet = cli.quiet;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("failed to initialize async runtime")?;
    runtime.block_on(handlers::dispatch(cli.command, quiet))
}
