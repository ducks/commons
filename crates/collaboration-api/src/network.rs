use crate::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const PROTOCOL_VERSION: u32 = 1;

macro_rules! operations {
    ($($name:ident { $($field:ident: $ty:ty),* } => $result:ty),* $(,)?) => {
        #[derive(Serialize, Deserialize, JsonSchema)]
        #[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
        pub enum Operation { $($name { $($field: $ty),* }),* }

        #[derive(Serialize, Deserialize, JsonSchema)]
        #[serde(tag = "op", content = "result", rename_all = "snake_case")]
        pub enum OperationResponse { $($name($result)),* }
    }
}
operations! {
    Whoami {} => Profile,
    Settings {} => UserSettings,
    Options {} => SettingsOptions,
    Timezones { search: String } => Vec<String>,
    Profile { id: String } => Profile,
    SaveProfile { revision: u64, name: String, avatar: String } => UserSettings,
    SavePreferences { revision: u64, timezone: String, theme: String, level: String } => UserSettings,
    Chats { cursor: String, limit: u32 } => ChatSummaryPage,
    Spaces { cursor: String, limit: u32 } => ScopePage,
    Topics { space: String, state: String, cursor: String, limit: u32 } => ForumTopicPage,
    Conversation { id: String } => Conversation,
    Topic { id: String } => ForumTopic,
    Messages { id: String, cursor: String, limit: u32 } => MessagePage,
    MessageWindow { id: String, direction: String, anchor: u64 } => MessageWindow,
    Message { id: String } => MessageEnvelope,
    Send { id: String, key: String, text: String, reply: String, chat: bool, mentions: Vec<String> } => MessageEnvelope,
    OpenTopic { space: String, title: String, text: String, key: String } => OpenedTopic,
    Edit { id: String, revision: u64, text: String } => MessageEnvelope,
    Hide { id: String, revision: u64 } => MessageEnvelope,
    Close { id: String, revision: u64, closed: bool } => ForumTopic,
    RenameTopic { id: String, revision: u64, title: String } => ForumTopic,
    ReadPosition { id: String } => ReadPosition,
    Read { id: String, position: u64 } => ReadPosition,
    Mute { id: String, revision: u64, muted: bool } => ConversationPreferences,
    ConversationPreferences { id: String } => ConversationPreferences,
    Notifications { id: String } => NotificationSummary,
    ShouldNotify { id: String } => NotificationDecision,
    Activity { id: String, cursor: String, limit: u32 } => ActivityPage,
    Presence { id: String, present: bool } => (),
    Typing { id: String, typing: bool } => (),
    Begin {} => String,
    Changes { cursor: String, limit: u32 } => ChangePage,
    CreateChannel { title: String } => Scope,
    CreateSpace { title: String } => Scope,
    SetMember { scope: String, id: String, role: String } => (),
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct Limits {
    pub max_request_bytes: u32,
    pub max_response_bytes: u32,
    pub max_page_size: u32,
    pub max_message_page_size: u32,
    pub max_event_batch: u32,
    pub max_message_bytes: u32,
    pub request_timeout_seconds: u32,
    pub max_connections: u32,
    pub max_concurrent_requests: u32,
    pub requests_per_minute: u32,
    pub enrollments_per_minute: u32,
}
#[derive(Serialize, Deserialize, JsonSchema)]
pub struct NodeDiscovery {
    pub node_id: String,
    pub community_id: String,
    pub protocol_version: u32,
    pub capabilities: Vec<String>,
    pub limits: Limits,
}
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    Unauthenticated,
    AccessDenied,
    InvalidInput,
    InvalidCursor,
    Conflict,
    TopicClosed,
    ResyncRequired,
    CapacityExceeded,
    Unavailable,
    RateLimited,
    PayloadTooLarge,
    ResponseTooLarge,
    Timeout,
    NotFound,
    MethodNotAllowed,
    UnsupportedMediaType,
}
#[derive(Serialize, Deserialize, JsonSchema)]
pub struct ErrorResponse {
    pub code: ErrorCode,
    pub message: String,
}

pub fn openapi() -> Value {
    let settings = schemars::generate::SchemaSettings::draft2020_12().with(|settings| {
        settings.definitions_path = "/components/schemas".into();
    });
    let mut schemas = settings.into_generator();
    let discovery = schemas.subschema_for::<NodeDiscovery>();
    let enrollment = schemas.subschema_for::<Enrollment>();
    let session = schemas.subschema_for::<DeviceSession>();
    let operation = schemas.subschema_for::<Operation>();
    let response = schemas.subschema_for::<OperationResponse>();
    let error = schemas.subschema_for::<ErrorResponse>();
    let error_response = json!({"description":"Redacted error; transport parser failures may close the connection", "content":{"application/json":{"schema":error}}});
    let request = |schema: schemars::Schema| json!({"required":true,"content":{"application/json":{"schema":schema}}});
    let success = |schema: schemars::Schema| json!({"description":"Success","content":{"application/json":{"schema":schema}}});
    json!({
        "openapi":"3.1.0",
        "info":{"title":"Commons node API","version":"20261130","description":"Direct native-client access. No cookies, browser origins, query parameters, or cross-node federation. Responses are no-store. Limits are advertised by node discovery. A timeout may follow a committed mutation; retry sends with the same request key."},
        "servers":[{"url":"https://commons.example"}],
        "paths":{
            "/v1/node":{"get":{"operationId":"discoverNode","security":[],"responses":{"200":success(discovery),"default":error_response}}},
            "/v1/enroll":{"post":{"operationId":"enrollDevice","security":[],"requestBody":request(enrollment),"responses":{"200":success(session),"default":error_response}}},
            "/v1/operations":{"post":{"operationId":"communityOperation","security":[{"bearerSession":[]}],"requestBody":request(operation),"responses":{"200":success(response),"default":error_response}}},
            "/v1/session":{"delete":{"operationId":"revokeCurrentDevice","security":[{"bearerSession":[]}],"responses":{"204":{"description":"Session revoked"},"default":error_response}}}
        },
        "components":{"securitySchemes":{"bearerSession":{"type":"http","scheme":"bearer","description":"Opaque device session returned by enrollment. Never put it in a URL."}},"schemas":schemas.definitions()}
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn network_requests_cannot_choose_an_actor_or_privileged_operation() {
        for value in [
            json!({"op":"whoami","uid":0}),
            json!({"op":"settings","principal_id":"other"}),
            json!({"op":"issue_invite"}),
            json!({"op":"bind_user","account":"root"}),
            json!({"op":"send","id":"x","key":"k","text":"x","reply":"","chat":true,"mentions":[],"as_bot":true}),
        ] {
            assert!(serde_json::from_value::<Operation>(value).is_err());
        }
        assert!(serde_json::from_value::<Operation>(json!({"op":"whoami"})).is_ok());
    }
}
