#[cfg(feature = "network")]
pub mod network;
use serde::{Deserialize, Serialize};
use zbus::zvariant::Type;
pub mod invitation;
mod remote;
pub use remote::*;
mod inventory;
pub use inventory::*;
mod settings;
pub use settings::*;
mod forum;
pub use forum::*;
mod chat;
pub use chat::*;
mod delivery;
pub use delivery::*;
mod messages;
pub use messages::*;

pub const BUS_NAME: &str = "org.commons.Collaboration";
pub const OBJECT_PATH: &str = "/org/commons/Collaboration";

#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type, PartialEq, Eq)]
pub struct NodeIdentity {
    pub node_id: String,
    pub community_id: String,
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.commons.Collaboration.Error")]
pub enum AccessError {
    #[zbus(error)]
    Transport(zbus::Error),
    AccessDenied(String),
    InvalidInput(String),
    InvalidCursor(String),
    ResyncRequired(String),
    Conflict(String),
    TopicClosed(String),
    CapacityExceeded(String),
    Unavailable(String),
}

#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct Scope {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub role: String,
}

#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct Conversation {
    pub id: String,
    pub kind: String,
    pub scope_id: String,
    pub title: String,
    pub role: String,
}

#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct ConversationQuery {
    pub kind: String,
    pub space_id: String,
    pub cursor: String,
    pub limit: u32,
}

#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct ScopePage {
    pub items: Vec<Scope>,
    pub next_cursor: String,
}

#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct ConversationPage {
    pub items: Vec<Conversation>,
    pub next_cursor: String,
}

#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct CurrentUser {
    pub principal_id: String,
    pub account: String,
    pub uid: u32,
}

#[zbus::proxy(
    interface = "org.commons.Collaboration1",
    default_service = "org.commons.Collaboration",
    default_path = "/org/commons/Collaboration"
)]
pub trait Collaboration {
    fn list_remote_members(&self, after: &str, limit: u32)
    -> Result<RemoteMemberPage, AccessError>;
    fn list_device_sessions(
        &self,
        principal_id: &str,
        after: &str,
        limit: u32,
    ) -> Result<SessionPage, AccessError>;
    fn issue_invite(&self, request: InviteRequest) -> Result<Invitation, AccessError>;
    fn get_invite_status(&self, id: &str) -> Result<InviteStatus, AccessError>;
    fn revoke_invite(&self, id: &str) -> Result<(), AccessError>;
    fn revoke_session(&self, id: &str) -> Result<(), AccessError>;
    fn get_node_identity(&self) -> zbus::Result<NodeIdentity>;
    fn get_own_settings(&self) -> Result<UserSettings, AccessError>;
    fn update_own_profile(&self, request: ProfileUpdate) -> Result<UserSettings, AccessError>;
    fn update_own_preferences(
        &self,
        request: PreferencesUpdate,
    ) -> Result<UserSettings, AccessError>;
    fn get_profile(&self, principal_id: &str) -> Result<Profile, AccessError>;
    fn get_settings_options(&self) -> Result<SettingsOptions, AccessError>;
    fn find_timezones(&self, search: &str) -> Result<Vec<String>, AccessError>;
    fn get_conversation_preferences(
        &self,
        conversation_id: &str,
    ) -> Result<ConversationPreferences, AccessError>;
    fn set_conversation_muted(
        &self,
        conversation_id: &str,
        expected_revision: u64,
        muted: bool,
    ) -> Result<ConversationPreferences, AccessError>;
    fn get_notification_summary(
        &self,
        conversation_id: &str,
    ) -> Result<NotificationSummary, AccessError>;
    fn should_notify(&self, message_id: &str) -> Result<NotificationDecision, AccessError>;
    fn format_timestamp(&self, timestamp_ms: u64) -> Result<LocalTimestamp, AccessError>;
    fn open_topic(&self, request: OpenTopic) -> Result<OpenedTopic, AccessError>;
    fn get_topic(&self, id: &str) -> Result<ForumTopic, AccessError>;
    fn list_topics(&self, query: ForumTopicQuery) -> Result<ForumTopicPage, AccessError>;
    fn set_topic_closed(
        &self,
        id: &str,
        expected_revision: u64,
        closed: bool,
    ) -> Result<ForumTopic, AccessError>;
    fn rename_topic(
        &self,
        id: &str,
        expected_revision: u64,
        title: &str,
    ) -> Result<ForumTopic, AccessError>;
    fn send_chat_message(&self, request: SendChatMessage) -> Result<MessageEnvelope, AccessError>;
    fn list_chat_summaries(&self, cursor: &str, limit: u32)
    -> Result<ChatSummaryPage, AccessError>;
    fn get_message_mentions(&self, id: &str) -> Result<Vec<String>, AccessError>;
    fn set_presence(&self, channel_id: &str, present: bool) -> Result<(), AccessError>;
    fn set_typing(&self, channel_id: &str, typing: bool) -> Result<(), AccessError>;
    fn get_channel_activity(
        &self,
        channel_id: &str,
        cursor: &str,
        limit: u32,
    ) -> Result<ActivityPage, AccessError>;
    fn begin_sync(&self) -> Result<String, AccessError>;
    fn fetch_changes(&self, cursor: &str, limit: u32) -> Result<ChangePage, AccessError>;
    fn get_read_position(&self, conversation_id: &str) -> Result<ReadPosition, AccessError>;
    fn mark_read(&self, conversation_id: &str, position: u64) -> Result<ReadPosition, AccessError>;
    #[zbus(signal)]
    fn changes_available(&self) -> zbus::Result<()>;
    fn send_user_message(&self, request: SendMessage) -> Result<MessageEnvelope, AccessError>;
    fn send_bot_message(&self, request: SendBotMessage) -> Result<MessageEnvelope, AccessError>;
    fn get_message(&self, id: &str) -> Result<MessageEnvelope, AccessError>;
    fn list_messages(&self, query: MessageQuery) -> Result<MessagePage, AccessError>;
    fn get_message_window(&self, query: MessageWindowQuery) -> Result<MessageWindow, AccessError>;
    fn edit_message(&self, request: EditMessage) -> Result<MessageEnvelope, AccessError>;
    fn hide_message(
        &self,
        id: &str,
        expected_revision: u64,
    ) -> Result<MessageEnvelope, AccessError>;
    fn message_history(
        &self,
        id: &str,
        cursor: &str,
        limit: u32,
    ) -> Result<MessagePage, AccessError>;
    fn bind_bot(&self, account: &str) -> zbus::Result<CurrentUser>;
    fn create_space(&self, title: &str) -> Result<Scope, AccessError>;
    fn create_channel(&self, title: &str) -> Result<Conversation, AccessError>;
    fn create_topic(&self, space_id: &str, title: &str) -> Result<Conversation, AccessError>;
    fn get_space(&self, id: &str) -> Result<Scope, AccessError>;
    fn get_conversation(&self, id: &str) -> Result<Conversation, AccessError>;
    fn list_spaces(&self, cursor: &str, limit: u32) -> Result<ScopePage, AccessError>;
    fn list_conversations(&self, query: ConversationQuery)
    -> Result<ConversationPage, AccessError>;
    fn set_member(&self, scope_id: &str, principal_id: &str, role: &str)
    -> Result<(), AccessError>;
    fn get_current_user(&self) -> zbus::Result<CurrentUser>;
    fn ready(&self) -> zbus::Result<u32>;
    fn bind_user(&self, account: &str) -> zbus::Result<CurrentUser>;
    fn disable_user(&self, principal_id: &str) -> zbus::Result<()>;
    fn rebind_user(
        &self,
        principal_id: &str,
        account: &str,
        expected_old_uid: u32,
    ) -> zbus::Result<CurrentUser>;
}
