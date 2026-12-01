use clap::Parser;
use commons_collaboration::{ChatConfig, Config, RemoteConfig, Service};
use commons_collaboration_api::{BUS_NAME, OBJECT_PATH};

#[derive(Parser)]
struct Args {
    #[command(flatten)]
    chat: ChatConfig,
    #[command(flatten)]
    remote: RemoteConfig,
    #[command(flatten)]
    gateway: commons_collaboration::gateway::GatewayConfig,
    #[arg(long, env = "COMMONS_DATABASE_URL")]
    database_url: String,
    #[arg(long, default_value = "commons-members")]
    member_group: String,
    #[arg(long, default_value_t = 100)]
    max_page_size: u32,
    #[arg(long, default_value_t = 65536)]
    max_message_bytes: usize,
    #[arg(long, default_value_t = 100)]
    max_event_batch: u32,
    #[arg(long, default_value_t = 10000)]
    retained_events: u32,
    #[arg(long, default_value_t=5, value_parser=clap::value_parser!(u32).range(0..=3600))]
    wakeup_interval_seconds: u32,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    let (service, database_task) = Service::connect(
        &args.database_url,
        Config {
            group: args.member_group,
            max_page_size: args.max_page_size,
            max_message_bytes: args.max_message_bytes,
            max_event_batch: args.max_event_batch,
            retained_events: args.retained_events,
            chat: args.chat,
            remote: args.remote,
        },
    )
    .await?;
    let listener = if let Some(address) = args.gateway.http_listen {
        args.gateway.validate(&service)?;
        Some(tokio::net::TcpListener::bind(address).await?)
    } else {
        None
    };
    let http_service = service.clone();
    let mut http = Box::pin(async move {
        match listener {
            Some(listener) => {
                commons_collaboration::gateway::serve(listener, http_service, args.gateway).await
            }
            None => std::future::pending::<std::io::Result<()>>().await,
        }
    });
    let connection = zbus::connection::Builder::system()?
        .name(BUS_NAME)?
        .serve_at(OBJECT_PATH, service)?
        .build()
        .await?;
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    let period = std::time::Duration::from_secs(u64::from(args.wakeup_interval_seconds.max(1)));
    let mut wakeups = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
    wakeups.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let emitter = zbus::object_server::SignalEmitter::new(&connection, OBJECT_PATH)?;
    let mut database_task = database_task;
    loop {
        tokio::select! {
            result = &mut http => {
                result?;
                return Err("HTTP listener stopped".into());
            },
            result = tokio::signal::ctrl_c() => { result?; break; },
            _ = terminate.recv() => break,
            result = &mut database_task => {
                result??;
                return Err("database connection closed".into());
            },
            _ = wakeups.tick(), if args.wakeup_interval_seconds>0 => {
                Service::changes_available(&emitter).await?;
            },
        }
    }
    Ok(())
}
