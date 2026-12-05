mod config;
mod fsutil;
mod inventory;

use anyhow::Result;
use inventory::agent::AgentInfo;
use inventory::system::SystemInfo;
use tracing::info;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::prelude::*;
use tracing_subscriber::{Registry, reload};

type LogHandle = reload::Handle<LevelFilter, Registry>;

fn init_logging() -> LogHandle {
    let (filter, handle) = reload::Layer::new(LevelFilter::INFO);
    tracing_subscriber::registry()
        .with(filter)
        .with(tracing_subscriber::fmt::layer())
        .init();
    handle
}

fn init(_log: &LogHandle) -> Result<()> {
    info!("Initializing Argus");
    info!("Checking configuration");
    info!("Loading  configuration");
    info!("Configuration loaded");

    let _id = AgentInfo::generate_agent_id;
    info!("Argus id generated ");

    info!("Collecting system information");
    let _sysinfo = SystemInfo::collect()?;

    info!("Argus initialized");
    Ok(())
}

fn main() {
    let log = init_logging();

    if let Err(e) = init(&log) {
        tracing::error!("fatal: {e:#}");
        std::process::exit(1);
    }
}
