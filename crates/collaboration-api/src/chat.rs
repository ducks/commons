use crate::{Conversation, SendMessage};
use serde::{Deserialize, Serialize};
use zbus::zvariant::Type;

#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct SendChatMessage {
    pub message: SendMessage,
    pub mentions: Vec<String>,
    pub as_bot: bool,
    pub invocation_id: String,
}
#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct ChatSummary {
    pub channel: Conversation,
    pub last_position: u64,
    pub read_position: u64,
    pub unread_count: u32,
    pub unread_capped: bool,
    pub mention_count: u32,
    pub mentions_capped: bool,
}
#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct ChatSummaryPage {
    pub items: Vec<ChatSummary>,
    pub next_cursor: String,
}
#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct ChannelActivity {
    pub principal_id: String,
    pub kind: String,
    pub typing: bool,
    pub expires_in_ms: u64,
}
#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct ActivityPage {
    pub items: Vec<ChannelActivity>,
    pub next_cursor: String,
}
