use clap::{Parser, Subcommand};
use commons_collaboration_api::{
    CollaborationProxy, ConversationQuery, EditMessage, ForumTopicQuery, MessageQuery, OpenTopic,
    SendBotMessage, SendChatMessage, SendMessage,
};
use commons_collaboration_api::{PreferencesUpdate, ProfileUpdate};

#[derive(Parser)]
struct Args {
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    Settings,
    SettingsOptions,
    Profile {
        principal_id: String,
    },
    SetProfile {
        expected_revision: u64,
        display_name: String,
        avatar: String,
    },
    SetPreferences {
        expected_revision: u64,
        timezone: String,
        theme: String,
        notification_level: String,
    },
    ConversationPreferences {
        conversation_id: String,
    },
    SetMuted {
        conversation_id: String,
        expected_revision: u64,
        #[arg(action=clap::ArgAction::Set)]
        muted: bool,
    },
    Notifications {
        conversation_id: String,
    },
    ShouldNotify {
        message_id: String,
    },
    FormatTimestamp {
        timestamp_ms: u64,
    },
    OpenTopic {
        space_id: String,
        title: String,
        text: String,
        #[arg(long)]
        request_key: String,
    },
    Topic {
        id: String,
    },
    Topics {
        space_id: String,
        #[arg(long, default_value = "")]
        state: String,
        #[arg(long, default_value = "")]
        cursor: String,
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    CloseTopic {
        id: String,
        expected_revision: u64,
    },
    ReopenTopic {
        id: String,
        expected_revision: u64,
    },
    RenameTopic {
        id: String,
        expected_revision: u64,
        title: String,
    },
    ChatSend {
        channel_id: String,
        text: String,
        #[arg(long)]
        request_key: String,
        #[arg(long, default_value = "")]
        reply_to: String,
        #[arg(long)]
        mention: Vec<String>,
        #[arg(long)]
        bot: bool,
        #[arg(long, requires = "bot", default_value = "")]
        invocation_id: String,
    },
    Chats {
        #[arg(long, default_value = "")]
        cursor: String,
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    Mentions {
        id: String,
    },
    Presence {
        channel_id: String,
        #[arg(action=clap::ArgAction::Set)]
        present: bool,
    },
    Typing {
        channel_id: String,
        #[arg(action=clap::ArgAction::Set)]
        typing: bool,
    },
    Activity {
        channel_id: String,
        #[arg(long, default_value = "")]
        cursor: String,
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    BeginSync,
    Changes {
        cursor: String,
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    ReadPosition {
        conversation_id: String,
    },
    MarkRead {
        conversation_id: String,
        position: u64,
    },
    BindBot {
        account: String,
    },
    Send {
        conversation_id: String,
        text: String,
        #[arg(long)]
        request_key: String,
        #[arg(long, default_value = "")]
        reply_to: String,
        #[arg(long)]
        bot: bool,
        #[arg(long, requires = "bot", default_value = "")]
        invocation_id: String,
    },
    Message {
        id: String,
    },
    Messages {
        conversation_id: String,
        #[arg(long, default_value = "")]
        cursor: String,
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    History {
        id: String,
        #[arg(long, default_value = "")]
        cursor: String,
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    Edit {
        id: String,
        expected_revision: u64,
        text: String,
    },
    Hide {
        id: String,
        expected_revision: u64,
    },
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
    NodeIdentity,
    /// List remote members, including disabled accounts (root only).
    RemoteMembers {
        #[arg(long, default_value = "")]
        after: String,
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    /// List retained device sessions for a remote member (root only).
    DeviceSessions {
        principal_id: String,
        #[arg(long, default_value = "")]
        after: String,
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    IssueInvite {
        /// Export private desktop invitation text for this HTTPS origin.
        #[arg(long)]
        desktop_origin: Option<String>,
        #[arg(long, default_value = "")]
        target_principal: String,
        #[arg(long)]
        scope: Vec<String>,
        #[arg(long, default_value = "member", value_parser = ["member", "moderator"])]
        role: String,
    },
    InviteStatus {
        id: String,
    },
    RevokeInvite {
        id: String,
    },
    RevokeSession {
        id: String,
    },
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
        Command::Settings => {
            println!(
                "{}",
                serde_json::to_string(&proxy.get_own_settings().await?)?
            );
            None
        }
        Command::SettingsOptions => {
            println!(
                "{}",
                serde_json::to_string(&proxy.get_settings_options().await?)?
            );
            None
        }
        Command::Profile { principal_id } => {
            println!(
                "{}",
                serde_json::to_string(&proxy.get_profile(&principal_id).await?)?
            );
            None
        }
        Command::SetProfile {
            expected_revision,
            display_name,
            avatar,
        } => {
            println!(
                "{}",
                serde_json::to_string(
                    &proxy
                        .update_own_profile(ProfileUpdate {
                            expected_revision,
                            display_name,
                            avatar
                        })
                        .await?
                )?
            );
            None
        }
        Command::SetPreferences {
            expected_revision,
            timezone,
            theme,
            notification_level,
        } => {
            println!(
                "{}",
                serde_json::to_string(
                    &proxy
                        .update_own_preferences(PreferencesUpdate {
                            expected_revision,
                            timezone,
                            theme,
                            notification_level
                        })
                        .await?
                )?
            );
            None
        }
        Command::ConversationPreferences { conversation_id } => {
            println!(
                "{}",
                serde_json::to_string(
                    &proxy.get_conversation_preferences(&conversation_id).await?
                )?
            );
            None
        }
        Command::SetMuted {
            conversation_id,
            expected_revision,
            muted,
        } => {
            println!(
                "{}",
                serde_json::to_string(
                    &proxy
                        .set_conversation_muted(&conversation_id, expected_revision, muted)
                        .await?
                )?
            );
            None
        }
        Command::Notifications { conversation_id } => {
            println!(
                "{}",
                serde_json::to_string(&proxy.get_notification_summary(&conversation_id).await?)?
            );
            None
        }
        Command::ShouldNotify { message_id } => {
            println!(
                "{}",
                serde_json::to_string(&proxy.should_notify(&message_id).await?)?
            );
            None
        }
        Command::FormatTimestamp { timestamp_ms } => {
            println!(
                "{}",
                serde_json::to_string(&proxy.format_timestamp(timestamp_ms).await?)?
            );
            None
        }
        Command::OpenTopic {
            space_id,
            title,
            text,
            request_key,
        } => {
            println!(
                "{}",
                serde_json::to_string(
                    &proxy
                        .open_topic(OpenTopic {
                            space_id,
                            title,
                            text,
                            request_key
                        })
                        .await?
                )?
            );
            None
        }
        Command::Topic { id } => {
            println!("{}", serde_json::to_string(&proxy.get_topic(&id).await?)?);
            None
        }
        Command::Topics {
            space_id,
            state,
            cursor,
            limit,
        } => {
            println!(
                "{}",
                serde_json::to_string(
                    &proxy
                        .list_topics(ForumTopicQuery {
                            space_id,
                            state,
                            cursor,
                            limit
                        })
                        .await?
                )?
            );
            None
        }
        Command::CloseTopic {
            id,
            expected_revision,
        } => {
            println!(
                "{}",
                serde_json::to_string(
                    &proxy.set_topic_closed(&id, expected_revision, true).await?
                )?
            );
            None
        }
        Command::ReopenTopic {
            id,
            expected_revision,
        } => {
            println!(
                "{}",
                serde_json::to_string(
                    &proxy
                        .set_topic_closed(&id, expected_revision, false)
                        .await?
                )?
            );
            None
        }
        Command::RenameTopic {
            id,
            expected_revision,
            title,
        } => {
            println!(
                "{}",
                serde_json::to_string(&proxy.rename_topic(&id, expected_revision, &title).await?)?
            );
            None
        }
        Command::ChatSend {
            channel_id,
            text,
            request_key,
            reply_to,
            mention,
            bot,
            invocation_id,
        } => {
            let request = SendChatMessage {
                message: SendMessage {
                    conversation_id: channel_id,
                    text,
                    request_key,
                    reply_to,
                },
                mentions: mention,
                as_bot: bot,
                invocation_id,
            };
            println!(
                "{}",
                serde_json::to_string(&proxy.send_chat_message(request).await?)?
            );
            None
        }
        Command::Chats { cursor, limit } => {
            println!(
                "{}",
                serde_json::to_string(&proxy.list_chat_summaries(&cursor, limit).await?)?
            );
            None
        }
        Command::Mentions { id } => {
            println!(
                "{}",
                serde_json::to_string(&proxy.get_message_mentions(&id).await?)?
            );
            None
        }
        Command::Presence {
            channel_id,
            present,
        } => {
            proxy.set_presence(&channel_id, present).await?;
            None
        }
        Command::Typing { channel_id, typing } => {
            proxy.set_typing(&channel_id, typing).await?;
            None
        }
        Command::Activity {
            channel_id,
            cursor,
            limit,
        } => {
            println!(
                "{}",
                serde_json::to_string(
                    &proxy
                        .get_channel_activity(&channel_id, &cursor, limit)
                        .await?
                )?
            );
            None
        }
        Command::BeginSync => {
            println!("{}", serde_json::to_string(&proxy.begin_sync().await?)?);
            None
        }
        Command::Changes { cursor, limit } => {
            println!(
                "{}",
                serde_json::to_string(&proxy.fetch_changes(&cursor, limit).await?)?
            );
            None
        }
        Command::ReadPosition { conversation_id } => {
            println!(
                "{}",
                serde_json::to_string(&proxy.get_read_position(&conversation_id).await?)?
            );
            None
        }
        Command::MarkRead {
            conversation_id,
            position,
        } => {
            println!(
                "{}",
                serde_json::to_string(&proxy.mark_read(&conversation_id, position).await?)?
            );
            None
        }
        Command::BindBot { account } => Some(proxy.bind_bot(&account).await?),
        Command::Send {
            conversation_id,
            text,
            request_key,
            reply_to,
            bot,
            invocation_id,
        } => {
            let request = SendMessage {
                conversation_id,
                text,
                request_key,
                reply_to,
            };
            let message = if bot {
                proxy
                    .send_bot_message(SendBotMessage {
                        message: request,
                        invocation_id,
                    })
                    .await?
            } else {
                proxy.send_user_message(request).await?
            };
            println!("{}", serde_json::to_string(&message)?);
            None
        }
        Command::Message { id } => {
            println!("{}", serde_json::to_string(&proxy.get_message(&id).await?)?);
            None
        }
        Command::Messages {
            conversation_id,
            cursor,
            limit,
        } => {
            println!(
                "{}",
                serde_json::to_string(
                    &proxy
                        .list_messages(MessageQuery {
                            conversation_id,
                            cursor,
                            limit
                        })
                        .await?
                )?
            );
            None
        }
        Command::History { id, cursor, limit } => {
            println!(
                "{}",
                serde_json::to_string(&proxy.message_history(&id, &cursor, limit).await?)?
            );
            None
        }
        Command::Edit {
            id,
            expected_revision,
            text,
        } => {
            println!(
                "{}",
                serde_json::to_string(
                    &proxy
                        .edit_message(EditMessage {
                            message_id: id,
                            expected_revision,
                            text
                        })
                        .await?
                )?
            );
            None
        }
        Command::Hide {
            id,
            expected_revision,
        } => {
            println!(
                "{}",
                serde_json::to_string(&proxy.hide_message(&id, expected_revision).await?)?
            );
            None
        }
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
        Command::RemoteMembers { after, limit } => {
            println!(
                "{}",
                serde_json::to_string(&proxy.list_remote_members(&after, limit).await?)?
            );
            None
        }
        Command::DeviceSessions {
            principal_id,
            after,
            limit,
        } => {
            println!(
                "{}",
                serde_json::to_string(
                    &proxy
                        .list_device_sessions(&principal_id, &after, limit)
                        .await?
                )?
            );
            None
        }
        Command::IssueInvite {
            desktop_origin,
            target_principal,
            scope,
            role,
        } => {
            let origin = desktop_origin
                .as_deref()
                .map(commons_collaboration_api::invitation::https_origin)
                .transpose()?;
            let request = commons_collaboration_api::InviteRequest {
                target_principal,
                grants: scope
                    .into_iter()
                    .map(|scope_id| commons_collaboration_api::InviteGrant {
                        scope_id,
                        role: role.clone(),
                    })
                    .collect(),
            };
            let invite = proxy.issue_invite(request).await?;
            if let Some(origin) = origin {
                println!(
                    "{}",
                    serde_json::to_string(
                        &commons_collaboration_api::invitation::PrivateInvitation {
                            version: 1,
                            origin,
                            invite_id: invite.id,
                            expires_at_ms: invite.expires_at_ms,
                            node_id: invite.node_id,
                            community_id: invite.community_id,
                            secret: invite.secret,
                        }
                    )?
                );
            } else {
                println!("{}", serde_json::to_string(&invite)?);
            }
            None
        }
        Command::InviteStatus { id } => {
            println!(
                "{}",
                serde_json::to_string(&proxy.get_invite_status(&id).await?)?
            );
            None
        }
        Command::RevokeInvite { id } => {
            proxy.revoke_invite(&id).await?;
            None
        }
        Command::RevokeSession { id } => {
            proxy.revoke_session(&id).await?;
            None
        }
        Command::NodeIdentity => {
            println!(
                "{}",
                serde_json::to_string(&proxy.get_node_identity().await?)?
            );
            None
        }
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
