use clap::{Parser, Subcommand};
use commons_documents::{BUS_NAME, INTERFACE, MAX_DOCUMENT_BYTES, OBJECT_PATH};
use std::io::{self, Read, Write};

#[derive(Parser)]
struct Args {
    #[arg(long)]
    session: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    List,
    Read {
        name: String,
    },
    /// Read UTF-8 content from stdin; existing documents are never replaced.
    Create {
        name: String,
    },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    let connection = if args.session {
        zbus::Connection::session().await?
    } else {
        zbus::Connection::system().await?
    };
    let proxy = zbus::Proxy::new(&connection, BUS_NAME, OBJECT_PATH, INTERFACE).await?;
    match args.command {
        Command::List => {
            let names: Vec<String> = proxy.call("List", &()).await?;
            for name in names {
                println!("{name}");
            }
        }
        Command::Read { name } => {
            let text: String = proxy.call("Read", &(name,)).await?;
            io::stdout().write_all(text.as_bytes())?;
        }
        Command::Create { name } => {
            let mut text = String::new();
            io::stdin()
                .take(MAX_DOCUMENT_BYTES as u64 + 1)
                .read_to_string(&mut text)?;
            if text.len() > MAX_DOCUMENT_BYTES {
                return Err("document exceeds 1 MiB".into());
            }
            proxy.call::<_, _, ()>("Create", &(name, text)).await?;
        }
    }
    Ok(())
}
