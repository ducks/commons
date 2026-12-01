use serde::{Deserialize, Serialize};
use zbus::zvariant::Type;

#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct Profile {
    pub principal_id: String,
    pub kind: String,
    pub display_name: String,
    pub avatar: String,
}
#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct UserSettings {
    pub profile: Profile,
    pub revision: u64,
    pub timezone: String,
    pub theme: String,
    pub notification_level: String,
}
#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct ProfileUpdate {
    pub expected_revision: u64,
    pub display_name: String,
    pub avatar: String,
}
#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct PreferencesUpdate {
    pub expected_revision: u64,
    pub timezone: String,
    pub theme: String,
    pub notification_level: String,
}
#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct ConversationPreferences {
    pub conversation_id: String,
    pub revision: u64,
    pub muted: bool,
}
#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct SettingsOptions {
    pub avatars: Vec<String>,
    pub themes: Vec<String>,
    pub notification_levels: Vec<String>,
}
#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct NotificationSummary {
    pub conversation_id: String,
    pub notification_level: String,
    pub muted: bool,
    pub unread_count: u32,
    pub unread_capped: bool,
    pub mention_count: u32,
    pub mentions_capped: bool,
    pub attention_count: u32,
    pub attention_capped: bool,
}
#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct NotificationDecision {
    pub message_id: String,
    pub notify: bool,
    pub reason: String,
}
#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct LocalTimestamp {
    pub local_time: String,
    pub timezone: String,
    pub utc_offset_seconds: i32,
}
