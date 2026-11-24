use serde::{Deserialize, Serialize};
use zbus::zvariant::Type;

pub const BUS_NAME: &str = "org.commons.Collaboration";
pub const OBJECT_PATH: &str = "/org/commons/Collaboration";

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.commons.Collaboration.Error")]
pub enum AccessError {
    #[zbus(error)]
    Transport(zbus::Error),
    AccessDenied(String),
    InvalidInput(String),
    InvalidCursor(String),
    Conflict(String),
    Unavailable(String),
}

#[derive(Debug, Serialize, Deserialize, Type)]
pub struct Scope {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub role: String,
}

#[derive(Debug, Serialize, Deserialize, Type)]
pub struct Conversation {
    pub id: String,
    pub kind: String,
    pub scope_id: String,
    pub title: String,
    pub role: String,
}

#[derive(Debug, Serialize, Deserialize, Type)]
pub struct ConversationQuery {
    pub kind: String,
    pub space_id: String,
    pub cursor: String,
    pub limit: u32,
}

#[derive(Debug, Serialize, Deserialize, Type)]
pub struct ScopePage {
    pub items: Vec<Scope>,
    pub next_cursor: String,
}

#[derive(Debug, Serialize, Deserialize, Type)]
pub struct ConversationPage {
    pub items: Vec<Conversation>,
    pub next_cursor: String,
}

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
