use clap::{Parser, Subcommand};
use commons_collaboration_api::CollaborationProxy;

#[derive(Parser)]
struct Args {
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    Whoami,
    Ready,
    BindUser {
        account: String,
    },
    DisableUser {
        principal_id: String,
    },
    RebindUser {
        principal_id: String,
        account: String,
        expected_old_uid: u32,
    },
}
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    let connection = zbus::Connection::system().await?;
    let proxy = CollaborationProxy::new(&connection).await?;
    let user = match args.command {
        Command::Whoami => Some(proxy.get_current_user().await?),
        Command::Ready => {
            println!("{}", proxy.ready().await?);
            None
        }
        Command::BindUser { account } => Some(proxy.bind_user(&account).await?),
        Command::DisableUser { principal_id } => {
            proxy.disable_user(&principal_id).await?;
            None
        }
        Command::RebindUser {
            principal_id,
            account,
            expected_old_uid,
        } => Some(
            proxy
                .rebind_user(&principal_id, &account, expected_old_uid)
                .await?,
        ),
    };
    if let Some(user) = user {
        println!("{}", serde_json::to_string(&user)?);
    }
    Ok(())
}
