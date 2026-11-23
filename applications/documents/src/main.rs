use clap::Parser;
use commons_documents::{BUS_NAME, Documents, OBJECT_PATH};
use std::path::PathBuf;

#[derive(Parser)]
struct Args {
    #[arg(long)]
    state_directory: PathBuf,
    /// Development only: use the current user's session bus.
    #[arg(long)]
    session: bool,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    let documents = Documents::open(args.state_directory)?;
    let builder = if args.session {
        zbus::connection::Builder::session()?
    } else {
        zbus::connection::Builder::system()?
    };
    let _connection = builder
        .name(BUS_NAME)?
        .serve_at(OBJECT_PATH, documents)?
        .build()
        .await?;
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    tokio::select! {
        result = tokio::signal::ctrl_c() => result?,
        _ = terminate.recv() => {},
    }
    Ok(())
}
