use commons_collaboration_api::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::Mutex;

#[derive(Default)]
pub struct Bus(Mutex<Option<zbus::Connection>>);

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Settings {},
    Options {},
    Timezones {
        search: String,
    },
    Profile {
        id: String,
    },
    SaveProfile {
        revision: u64,
        name: String,
        avatar: String,
    },
    SavePreferences {
        revision: u64,
        timezone: String,
        theme: String,
        level: String,
    },
    Chats {
        cursor: String,
    },
    Spaces {
        cursor: String,
    },
    Topics {
        space: String,
        cursor: String,
    },
    Conversation {
        id: String,
    },
    Topic {
        id: String,
    },
    Messages {
        id: String,
        cursor: String,
    },
    Message {
        id: String,
    },
    MessageWindow {
        id: String,
        direction: String,
        anchor: u64,
    },
    Send {
        id: String,
        key: String,
        text: String,
        reply: String,
        chat: bool,
        mentions: Vec<String>,
    },
    OpenTopic {
        space: String,
        title: String,
        text: String,
        key: String,
    },
    Edit {
        id: String,
        revision: u64,
        text: String,
    },
    Hide {
        id: String,
        revision: u64,
    },
    Close {
        id: String,
        revision: u64,
        closed: bool,
    },
    Read {
        id: String,
        position: u64,
    },
    Mute {
        id: String,
        revision: u64,
        muted: bool,
    },
    ConversationPreferences {
        id: String,
    },
    Notifications {
        id: String,
    },
    ShouldNotify {
        id: String,
    },
    Activity {
        id: String,
        cursor: String,
    },
    Presence {
        id: String,
        present: bool,
    },
    Typing {
        id: String,
        typing: bool,
    },
    Begin {},
    Changes {
        cursor: String,
    },
}

#[derive(Debug, Serialize)]
pub struct Failure {
    pub code: &'static str,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_seconds: Option<u64>,
}
impl From<AccessError> for Failure {
    fn from(error: AccessError) -> Self {
        let code = match &error {
            AccessError::AccessDenied(_) => "AccessDenied",
            AccessError::Conflict(_) => "Conflict",
            AccessError::TopicClosed(_) => "TopicClosed",
            AccessError::InvalidInput(_) => "InvalidInput",
            AccessError::InvalidCursor(_) => "InvalidCursor",
            AccessError::ResyncRequired(_) => "ResyncRequired",
            AccessError::CapacityExceeded(_) => "CapacityExceeded",
            _ => "Unavailable",
        };
        Self {
            code,
            message: error.to_string(),
            retry_after_seconds: None,
        }
    }
}
fn unavailable(error: impl std::fmt::Display) -> Failure {
    Failure {
        code: "Unavailable",
        message: error.to_string(),
        retry_after_seconds: None,
    }
}
fn json(value: impl Serialize) -> Result<Value, Failure> {
    serde_json::to_value(value).map_err(unavailable)
}
async fn dispatch(proxy: &CollaborationProxy<'_>, request: Request) -> Result<Value, Failure> {
    // One-item pages honor even the smallest supported service page limit.
    match request {
        Request::Settings {} => json(proxy.get_own_settings().await?),
        Request::Options {} => json(proxy.get_settings_options().await?),
        Request::Timezones { search } => json(proxy.find_timezones(&search).await?),
        Request::Profile { id } => json(proxy.get_profile(&id).await?),
        Request::SaveProfile {
            revision,
            name,
            avatar,
        } => json(
            proxy
                .update_own_profile(ProfileUpdate {
                    expected_revision: revision,
                    display_name: name,
                    avatar,
                })
                .await?,
        ),
        Request::SavePreferences {
            revision,
            timezone,
            theme,
            level,
        } => json(
            proxy
                .update_own_preferences(PreferencesUpdate {
                    expected_revision: revision,
                    timezone,
                    theme,
                    notification_level: level,
                })
                .await?,
        ),
        Request::Chats { cursor } => json(proxy.list_chat_summaries(&cursor, 1).await?),
        Request::Spaces { cursor } => json(proxy.list_spaces(&cursor, 1).await?),
        Request::Topics { space, cursor } => json(
            proxy
                .list_topics(ForumTopicQuery {
                    space_id: space,
                    state: String::new(),
                    cursor,
                    limit: 1,
                })
                .await?,
        ),
        Request::Conversation { id } => json(proxy.get_conversation(&id).await?),
        Request::Topic { id } => json(proxy.get_topic(&id).await?),
        Request::Messages { id, cursor } => json(
            proxy
                .list_messages(MessageQuery {
                    conversation_id: id,
                    cursor,
                    limit: 1,
                })
                .await?,
        ),
        Request::MessageWindow {
            id,
            direction,
            anchor,
        } => json(
            proxy
                .get_message_window(MessageWindowQuery {
                    conversation_id: id,
                    direction,
                    anchor,
                })
                .await?,
        ),
        Request::Message { id } => json(proxy.get_message(&id).await?),
        Request::Send {
            id,
            key,
            text,
            reply,
            chat,
            mentions,
        } => {
            let message = SendMessage {
                conversation_id: id,
                request_key: key,
                text,
                reply_to: reply,
            };
            if chat {
                json(
                    proxy
                        .send_chat_message(SendChatMessage {
                            message,
                            mentions,
                            as_bot: false,
                            invocation_id: String::new(),
                        })
                        .await?,
                )
            } else {
                json(proxy.send_user_message(message).await?)
            }
        }
        Request::OpenTopic {
            space,
            title,
            text,
            key,
        } => json(
            proxy
                .open_topic(OpenTopic {
                    space_id: space,
                    title,
                    text,
                    request_key: key,
                })
                .await?,
        ),
        Request::Edit { id, revision, text } => json(
            proxy
                .edit_message(EditMessage {
                    message_id: id,
                    expected_revision: revision,
                    text,
                })
                .await?,
        ),
        Request::Hide { id, revision } => json(proxy.hide_message(&id, revision).await?),
        Request::Close {
            id,
            revision,
            closed,
        } => json(proxy.set_topic_closed(&id, revision, closed).await?),
        Request::Read { id, position } => json(proxy.mark_read(&id, position).await?),
        Request::Mute {
            id,
            revision,
            muted,
        } => json(proxy.set_conversation_muted(&id, revision, muted).await?),
        Request::ConversationPreferences { id } => {
            json(proxy.get_conversation_preferences(&id).await?)
        }
        Request::Notifications { id } => json(proxy.get_notification_summary(&id).await?),
        Request::ShouldNotify { id } => json(proxy.should_notify(&id).await?),
        Request::Activity { id, cursor } => {
            json(proxy.get_channel_activity(&id, &cursor, 1).await?)
        }
        Request::Presence { id, present } => json(proxy.set_presence(&id, present).await?),
        Request::Typing { id, typing } => json(proxy.set_typing(&id, typing).await?),
        Request::Begin {} => json(proxy.begin_sync().await?),
        Request::Changes { cursor } => json(proxy.fetch_changes(&cursor, 1).await?),
    }
}

#[tauri::command]
pub async fn service(
    bus: tauri::State<'_, Bus>,
    connections: tauri::State<'_, crate::connections::Connections>,
    connection: Option<String>,
    request: Request,
) -> Result<Value, Failure> {
    if let Some(id) = connection.filter(|id| id != "local") {
        return connections.operation(&id, request).await;
    }
    let mut connection = bus.0.lock().await;
    let result = tokio::time::timeout(std::time::Duration::from_secs(8), async {
        if connection.is_none() {
            *connection = Some(zbus::Connection::system().await.map_err(unavailable)?);
        }
        let proxy = CollaborationProxy::new(connection.as_ref().expect("connected bus"))
            .await
            .map_err(unavailable)?;
        dispatch(&proxy, request).await
    })
    .await
    .unwrap_or_else(|_| Err(unavailable("service request timed out")));
    if result
        .as_ref()
        .is_err_and(|error| error.code == "Unavailable")
    {
        *connection = None;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bridge_rejects_privileged_or_arbitrary_operations() {
        for value in [
            r#"{"op":"bind_user","account":"root"}"#,
            r#"{"op":"shell","command":"touch /tmp/pwned"}"#,
            r#"{"op":"settings","uid":0}"#,
            r#"{"op":"save_profile","revision":1,"name":"X","avatar":"circle","principal_id":"other"}"#,
            r#"{"op":"send","id":"c","key":"k","text":"x","reply":"","chat":true,"mentions":[],"as_bot":true}"#,
        ] {
            assert!(serde_json::from_str::<Request>(value).is_err(), "{value}");
        }
    }
}
