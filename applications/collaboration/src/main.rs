use clap::Parser;
use commons_collaboration::Service;
use commons_collaboration_api::{BUS_NAME, OBJECT_PATH};

#[derive(Parser)]
struct Args {
    #[arg(long, env = "COMMONS_DATABASE_URL")]
    database_url: String,
    #[arg(long, default_value = "commons-members")]
    member_group: String,
    #[arg(long, default_value_t = 100)]
    max_page_size: u32,
    #[arg(long, default_value_t = 65536)]
    max_message_bytes: usize,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    let (service, database_task) = Service::connect(
        &args.database_url,
        args.member_group,
        args.max_page_size,
        args.max_message_bytes,
    )
    .await?;
    let _connection = zbus::connection::Builder::system()?
        .name(BUS_NAME)?
        .serve_at(OBJECT_PATH, service)?
        .build()
        .await?;
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    tokio::select! {
        result = tokio::signal::ctrl_c() => result?,
        _ = terminate.recv() => {},
        result = database_task => {
            result??;
            return Err("database connection closed".into());
        },
    }
    Ok(())
}
