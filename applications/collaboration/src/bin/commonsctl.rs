use clap::{Parser, Subcommand};
use commons_collaboration_api::{CollaborationProxy, ConversationQuery};

#[derive(Parser)]
struct Args {
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    CreateSpace {
        title: String,
    },
    CreateChannel {
        title: String,
    },
    CreateTopic {
        space_id: String,
        title: String,
    },
    Space {
        id: String,
    },
    Conversation {
        id: String,
    },
    SetMember {
        scope_id: String,
        principal_id: String,
        role: String,
    },
    Spaces {
        #[arg(long, default_value = "")]
        cursor: String,
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    Conversations {
        #[arg(long, default_value = "")]
        kind: String,
        #[arg(long, default_value = "")]
        space: String,
        #[arg(long, default_value = "")]
        cursor: String,
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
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
        Command::CreateSpace { title } => {
            println!(
                "{}",
                serde_json::to_string(&proxy.create_space(&title).await?)?
            );
            None
        }
        Command::CreateChannel { title } => {
            println!(
                "{}",
                serde_json::to_string(&proxy.create_channel(&title).await?)?
            );
            None
        }
        Command::CreateTopic { space_id, title } => {
            println!(
                "{}",
                serde_json::to_string(&proxy.create_topic(&space_id, &title).await?)?
            );
            None
        }
        Command::Space { id } => {
            println!("{}", serde_json::to_string(&proxy.get_space(&id).await?)?);
            None
        }
        Command::Conversation { id } => {
            println!(
                "{}",
                serde_json::to_string(&proxy.get_conversation(&id).await?)?
            );
            None
        }
        Command::SetMember {
            scope_id,
            principal_id,
            role,
        } => {
            proxy.set_member(&scope_id, &principal_id, &role).await?;
            None
        }
        Command::Spaces { cursor, limit } => {
            println!(
                "{}",
                serde_json::to_string(&proxy.list_spaces(&cursor, limit).await?)?
            );
            None
        }
        Command::Conversations {
            kind,
            space,
            cursor,
            limit,
        } => {
            let query = ConversationQuery {
                kind,
                space_id: space,
                cursor,
                limit,
            };
            println!(
                "{}",
                serde_json::to_string(&proxy.list_conversations(query).await?)?
            );
            None
        }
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
