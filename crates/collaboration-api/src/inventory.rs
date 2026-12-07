use serde::{Deserialize, Serialize};
use zbus::zvariant::Type;

#[derive(Debug, Serialize, Deserialize, Type)]
pub struct RemoteMember {
    pub principal_id: String,
    pub display_name: String,
    pub enabled: bool,
}

#[derive(Debug, Serialize, Deserialize, Type)]
pub struct RemoteMemberPage {
    pub items: Vec<RemoteMember>,
    pub next_after: String,
}

#[derive(Debug, Serialize, Deserialize, Type)]
pub struct SessionInfo {
    pub session_id: String,
    pub device_label: String,
    pub expires_at_ms: u64,
    pub revoked: bool,
    pub expired: bool,
    pub active: bool,
}

#[derive(Debug, Serialize, Deserialize, Type)]
pub struct SessionPage {
    pub items: Vec<SessionInfo>,
    pub next_after: String,
}
