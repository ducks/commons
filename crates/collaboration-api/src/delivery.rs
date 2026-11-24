use serde::{Deserialize, Serialize};
use zbus::zvariant::Type;

/// References only: fetch current content through authorized resource methods.
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct Change {
    pub sequence: u64,
    pub kind: String,
    pub scope_id: String,
    pub conversation_id: String,
    pub message_id: String,
}
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct ChangePage {
    pub items: Vec<Change>,
    pub cursor: String,
    pub has_more: bool,
}
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct ReadPosition {
    pub conversation_id: String,
    pub position: u64,
}
