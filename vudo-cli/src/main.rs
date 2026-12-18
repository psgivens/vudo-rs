mod cli;
mod config;
mod exceptions;
mod secure;
mod vault;
mod wrapper;

use anyhow::Result;

fn main() -> Result<()> {
    cli::run()
}
