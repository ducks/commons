use serde::{Deserialize, Serialize};
use zbus::zvariant::Type;

#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct MessageBase {
    pub id: String,
    pub conversation_id: String,
    pub author_id: String,
    pub position: u64,
    pub revision: u64,
    pub reply_to: String,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub hidden: bool,
}

/// Stable transport envelope; typed extensions are decoded separately.
#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct MessageEnvelope {
    pub base: MessageBase,
    pub kind: String,
    pub payload_version: u32,
    pub payload_json: String,
}

#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextContent {
    pub text: String,
}
#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BotContent {
    pub text: String,
    pub invocation_id: String,
}
#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case", deny_unknown_fields)]
pub enum SystemEvent {
    TopicStateChanged {
        topic_id: String,
        actor_id: String,
        closed: bool,
    },
    TopicRenamed {
        topic_id: String,
        actor_id: String,
        title: String,
    },
    MessageHidden {
        message_id: String,
        actor_id: String,
    },
}

#[derive(Debug)]
pub struct UserMessage {
    pub base: MessageBase,
    pub content: TextContent,
}
#[derive(Debug)]
pub struct BotMessage {
    pub base: MessageBase,
    pub content: BotContent,
}
#[derive(Debug)]
pub struct SystemMessage {
    pub base: MessageBase,
    pub event: SystemEvent,
}

#[derive(Debug)]
pub enum Message {
    User(UserMessage),
    Bot(BotMessage),
    System(SystemMessage),
    Tombstone(MessageBase),
    Unsupported {
        base: MessageBase,
        kind: String,
        payload_version: u32,
    },
}

impl MessageEnvelope {
    pub fn decode(self) -> Message {
        if self.base.hidden {
            return Message::Tombstone(self.base);
        }
        if self.payload_version == 1 {
            match self.kind.as_str() {
                "user" => {
                    if let Ok(content) = serde_json::from_str(&self.payload_json) {
                        return Message::User(UserMessage {
                            base: self.base,
                            content,
                        });
                    }
                }
                "bot" => {
                    if let Ok(content) = serde_json::from_str(&self.payload_json) {
                        return Message::Bot(BotMessage {
                            base: self.base,
                            content,
                        });
                    }
                }
                "system" => {
                    if let Ok(event) = serde_json::from_str(&self.payload_json) {
                        return Message::System(SystemMessage {
                            base: self.base,
                            event,
                        });
                    }
                }
                _ => {}
            }
        }
        Message::Unsupported {
            base: self.base,
            kind: self.kind,
            payload_version: self.payload_version,
        }
    }

    /// Never forward opaque, unknown or hidden bodies to a renderer.
    pub fn sanitized(mut self) -> Self {
        if matches!(
            self.clone().decode(),
            Message::Unsupported { .. } | Message::Tombstone(_)
        ) {
            self.payload_json.clear();
        }
        self
    }
}

#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct SendMessage {
    pub conversation_id: String,
    pub request_key: String,
    pub text: String,
    pub reply_to: String,
}
#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct SendBotMessage {
    pub message: SendMessage,
    pub invocation_id: String,
}
#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct MessageQuery {
    pub conversation_id: String,
    pub cursor: String,
    pub limit: u32,
}
#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct MessagePage {
    pub items: Vec<MessageEnvelope>,
    pub next_cursor: String,
}
#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct EditMessage {
    pub message_id: String,
    pub expected_revision: u64,
    pub text: String,
}

/// A bounded positional window; reading never advances the caller's read marker.
#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct MessageWindowQuery {
    pub conversation_id: String,
    pub direction: String,
    pub anchor: u64,
}
#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct MessageWindow {
    pub items: Vec<MessageEnvelope>,
    pub has_older: bool,
    pub has_newer: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    fn envelope(kind: &str, payload: &str) -> MessageEnvelope {
        MessageEnvelope {
            base: MessageBase {
                id: "m".into(),
                conversation_id: "c".into(),
                author_id: "a".into(),
                position: 1,
                revision: 1,
                reply_to: "".into(),
                created_at_ms: 1,
                updated_at_ms: 1,
                hidden: false,
            },
            kind: kind.into(),
            payload_version: 1,
            payload_json: payload.into(),
        }
    }
    #[test]
    fn extensions_are_typed_and_unknown_payloads_do_not_escape() {
        assert!(matches!(
            envelope("user", r#"{"text":"hello"}"#).decode(),
            Message::User(_)
        ));
        assert!(matches!(
            envelope("bot", r#"{"text":"hello","invocation_id":""}"#).decode(),
            Message::Bot(_)
        ));
        assert!(matches!(
            envelope(
                "system",
                r#"{"event":"message_hidden","message_id":"m","actor_id":"a"}"#
            )
            .decode(),
            Message::System(_)
        ));
        for value in [
            envelope("future", r#"{"html":"<script>bad</script>"}"#),
            envelope("user", r#"{"text":"hello","author":"spoof"}"#),
            envelope("system", r#"{"event":"unknown","secret":"bad"}"#),
        ] {
            assert!(value.sanitized().payload_json.is_empty());
        }
        let mut future = envelope("user", r#"{"text":"future"}"#);
        future.payload_version = 2;
        assert!(matches!(
            future.clone().decode(),
            Message::Unsupported { .. }
        ));
        assert!(future.sanitized().payload_json.is_empty());
        let mut hidden = envelope("user", r#"{"text":"secret"}"#);
        hidden.base.hidden = true;
        assert!(hidden.sanitized().payload_json.is_empty());
    }
}
