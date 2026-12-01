use crate::{Conversation, MessageEnvelope};
use serde::{Deserialize, Serialize};
use zbus::zvariant::Type;

#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct OpenTopic {
    pub space_id: String,
    pub title: String,
    pub text: String,
    pub request_key: String,
}
#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct ForumTopic {
    pub conversation: Conversation,
    pub closed: bool,
    pub revision: u64,
    pub first_message_id: String,
    pub last_position: u64,
}
#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct OpenedTopic {
    pub topic: ForumTopic,
    pub opening: MessageEnvelope,
}
#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct ForumTopicQuery {
    pub space_id: String,
    pub state: String,
    pub cursor: String,
    pub limit: u32,
}
#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct ForumTopicPage {
    pub items: Vec<ForumTopic>,
    pub next_cursor: String,
}
