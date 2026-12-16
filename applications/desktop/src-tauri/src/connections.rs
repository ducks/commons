use crate::bridge::{Failure, Request};
use commons_collaboration_api::invitation::{PrivateInvitation, https_origin};
use commons_collaboration_api::{DeviceSession, Enrollment, network::*};
use reqwest::{Client, Method};
use secret_service::{EncryptionType, SecretService};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::Mutex;

fn fail(code: &'static str, message: &str) -> Failure {
    Failure {
        code,
        message: message.into(),
        retry_after_seconds: None,
    }
}
fn unavailable() -> Failure {
    fail(
        "Unavailable",
        "Could not reach this community over verified HTTPS. Check its address, certificate and network connection.",
    )
}
fn rate_limited(seconds: u64) -> Failure {
    Failure {
        code: "RateLimited",
        message: "The community is limiting requests. Wait before trying again.".into(),
        retry_after_seconds: Some(seconds),
    }
}
fn transport(error: reqwest::Error) -> Failure {
    use std::error::Error;
    let mut cause = error.source();
    while let Some(value) = cause {
        if value
            .to_string()
            .to_ascii_lowercase()
            .contains("certificate")
        {
            return fail(
                "TlsFailure",
                "The community's HTTPS certificate could not be verified. Ask its administrator to fix the certificate or address.",
            );
        }
        cause = value.source();
    }
    unavailable()
}
fn retry_seconds(value: Option<&str>) -> u64 {
    value
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|s| *s <= 86400)
        .unwrap_or(60)
}
fn storage() -> Failure {
    fail(
        "CredentialStorage",
        "Unlock your Linux keyring and try again, or explicitly choose session-only enrollment.",
    )
}
fn metadata() -> Failure {
    fail(
        "ConnectionStorage",
        "Could not read or save connection metadata.",
    )
}
fn identity() -> Failure {
    fail(
        "IdentityMismatch",
        "This address no longer identifies the accepted node and community. No credential was sent.",
    )
}
const BODY_LIMIT: usize = 8 * 1024 * 1024;
const MAX_CONNECTIONS: usize = 16;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectionInfo {
    pub id: String,
    pub origin: String,
    #[serde(default)]
    pub label: String,
    pub node_id: String,
    pub community_id: String,
    pub principal_id: String,
    pub remembered: bool,
    #[serde(default)]
    pub storage_pending: bool,
    pub removing: bool,
    #[serde(default)]
    pub credential_slot: String,
    #[serde(default)]
    pub replacement_pending: bool,
    #[serde(default)]
    pub replacement_invite: String,
    #[serde(default)]
    pub replacement_slot: String,
    #[serde(default)]
    pub cleanup_slot: String,
    #[serde(default)]
    pub cleanup_revoked: bool,
}
#[derive(Serialize)]
pub struct JoinResult {
    pub connection: ConnectionInfo,
    pub warning: String,
}
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    List {},
    Label {
        id: String,
        label: String,
    },
    Selection {
        id: Option<String>,
    },
    InspectInvitation {
        text: String,
    },
    Inspect {
        address: String,
    },
    Join {
        address: String,
        node_id: String,
        community_id: String,
        invite: String,
        device_label: String,
        remember: bool,
    },
    Replace {
        id: String,
        text: String,
        device_label: String,
    },
    ResumeReplacement {
        id: String,
    },
    DiscardReplacement {
        id: String,
    },
    Cleanup {
        id: String,
    },
    Save {
        id: String,
    },
    Remove {
        id: String,
    },
}
struct Remote {
    info: ConnectionInfo,
    secret: Mutex<Option<String>>,
    removed: Arc<AtomicBool>,
}
pub struct Connections {
    path: PathBuf,
    client: Client,
    entries: Mutex<BTreeMap<String, Arc<Remote>>>,
    administration: Mutex<()>,
    cooldowns: Mutex<BTreeMap<String, Instant>>,
}
pub fn origin(address: &str) -> Result<String, Failure> {
    https_origin(address).map_err(|message| fail("InvalidInput", message))
}
fn client() -> Result<Client, Failure> {
    Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(20))
        .no_proxy()
        .build()
        .map_err(|_| unavailable())
}
fn attributes(id: &str) -> HashMap<&str, &str> {
    HashMap::from([("application", "org.commons.Desktop"), ("connection", id)])
}
fn credential_key(info: &ConnectionInfo) -> &str {
    if info.credential_slot.is_empty() {
        &info.id
    } else {
        &info.credential_slot
    }
}
fn valid_session_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}
fn valid_slot(id: &str, slot: &str) -> bool {
    slot.is_empty()
        || slot == id
        || slot
            .strip_prefix(&format!("{id}:"))
            .is_some_and(valid_session_id)
}
async fn keyring(action: &str, id: &str, secret: Option<&str>) -> Result<Option<String>, Failure> {
    tokio::time::timeout(Duration::from_secs(10), async {
        let service = SecretService::connect(EncryptionType::Dh)
            .await
            .map_err(|_| storage())?;
        let collection = service
            .get_default_collection()
            .await
            .map_err(|_| storage())?;
        collection.ensure_unlocked().await.map_err(|_| storage())?;
        if action == "check" {
            return Ok(None);
        }
        if action == "save" {
            collection
                .create_item(
                    "Commons community session",
                    attributes(id),
                    secret.ok_or_else(storage)?.as_bytes(),
                    true,
                    "text/plain",
                )
                .await
                .map_err(|_| storage())?;
            return Ok(None);
        }
        let items = collection
            .search_items(attributes(id))
            .await
            .map_err(|_| storage())?;
        if action == "delete" {
            for item in items {
                item.delete().await.map_err(|_| storage())?;
            }
            return Ok(None);
        }
        if items.is_empty() && action == "optional" {
            return Ok(None);
        }
        if items.len() != 1 {
            return Err(storage());
        }
        let bytes = items[0].get_secret().await.map_err(|_| storage())?;
        String::from_utf8(bytes).map(Some).map_err(|_| storage())
    })
    .await
    .map_err(|_| storage())?
}
impl Connections {
    pub fn new(path: PathBuf) -> Result<Self, Failure> {
        Self::with_client(path, client()?)
    }
    fn with_client(path: PathBuf, client: Client) -> Result<Self, Failure> {
        let infos: Vec<ConnectionInfo> = match std::fs::read(&path) {
            Ok(bytes) if bytes.len() <= 65536 => {
                serde_json::from_slice(&bytes).map_err(|_| metadata())?
            }
            Ok(_) => return Err(metadata()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
            Err(_) => return Err(metadata()),
        };
        if infos.len() > MAX_CONNECTIONS {
            return Err(metadata());
        }
        let mut entries = BTreeMap::new();
        for info in infos {
            if info.label.len() > 80
                || info.label.chars().any(char::is_control)
                || origin(&info.origin)? != info.origin
                || info.id
                    != format!(
                        "{}:{}:{}",
                        info.node_id, info.community_id, info.principal_id
                    )
                || !valid_slot(&info.id, &info.credential_slot)
                || !valid_slot(&info.id, &info.replacement_slot)
                || !valid_slot(&info.id, &info.cleanup_slot)
                || (!info.replacement_slot.is_empty()
                    && (!info.replacement_pending
                        || info.replacement_slot == credential_key(&info)))
                || (!info.cleanup_slot.is_empty()
                    && (info.cleanup_slot == credential_key(&info) || info.replacement_pending))
                || (info.cleanup_revoked && info.cleanup_slot.is_empty())
                || (!info.replacement_invite.is_empty()
                    && !valid_session_id(&info.replacement_invite))
                || !(info.remembered
                    || info.storage_pending
                    || info.replacement_pending
                    || !info.cleanup_slot.is_empty())
            {
                return Err(metadata());
            }
            let id = info.id.clone();
            let removed = Arc::new(AtomicBool::new(info.removing));
            if entries
                .insert(
                    id,
                    Arc::new(Remote {
                        info,
                        secret: Mutex::new(None),
                        removed,
                    }),
                )
                .is_some()
            {
                return Err(metadata());
            }
        }
        Ok(Self {
            path,
            client,
            entries: Mutex::new(entries),
            administration: Mutex::new(()),
            cooldowns: Mutex::new(BTreeMap::new()),
        })
    }
    async fn persist(&self) -> Result<(), Failure> {
        let entries = self.entries.lock().await;
        let infos: Vec<_> = entries
            .values()
            .filter(|entry| {
                entry.info.remembered
                    || entry.info.storage_pending
                    || entry.info.replacement_pending
                    || !entry.info.cleanup_slot.is_empty()
            })
            .map(|entry| &entry.info)
            .collect();
        let bytes = serde_json::to_vec(&infos).map_err(|_| metadata())?;
        write_private(&self.path, &bytes)
    }

    async fn exchange(
        &self,
        origin: &str,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> Result<Value, Failure> {
        {
            let mut cooldowns = self.cooldowns.lock().await;
            let now = Instant::now();
            cooldowns.retain(|_, until| *until > now);
            if let Some(until) = cooldowns.get(origin) {
                return Err(rate_limited(until.duration_since(now).as_secs() + 1));
            }
            // Bound inspection of arbitrary new origins without evicting active delays.
            if cooldowns.len() >= 64 {
                return Err(rate_limited(60));
            }
        }
        let mut request = self.client.request(method, format!("{origin}{path}"));
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        let mut response = request.send().await.map_err(transport)?;
        let status = response.status();
        if status.as_u16() == 429 {
            let seconds = retry_seconds(
                response
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|h| h.to_str().ok()),
            );
            let until = Instant::now() + Duration::from_secs(seconds);
            self.cooldowns
                .lock()
                .await
                .entry(origin.into())
                .and_modify(|previous| *previous = (*previous).max(until))
                .or_insert(until);
            return Err(rate_limited(seconds));
        }
        if status.is_redirection() {
            return Err(fail(
                "Redirect",
                "Community redirects are not followed. Use the final HTTPS address and inspect its identity.",
            ));
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| unavailable())? {
            if bytes.len() + chunk.len() > BODY_LIMIT {
                return Err(fail(
                    "InvalidResponse",
                    "Community response exceeds the desktop limit.",
                ));
            }
            bytes.extend_from_slice(&chunk);
        }
        if status.as_u16() == 204 {
            return Ok(Value::Null);
        }
        if !status.is_success() {
            let code = match status.as_u16() {
                401 => "Unauthenticated",
                403 => "AccessDenied",
                409 => match serde_json::from_slice::<ErrorResponse>(&bytes).map(|e| e.code) {
                    Ok(ErrorCode::ResyncRequired) => "ResyncRequired",
                    Ok(ErrorCode::TopicClosed) => "TopicClosed",
                    _ => "Conflict",
                },
                429 => "RateLimited",
                504 => "Unavailable",
                400 => "InvalidInput",
                _ => "Unavailable",
            };
            return Err(fail(
                code,
                "The community could not accept this request. Reconnect or reload before retrying; preserve keys for uncertain sends.",
            ));
        }
        serde_json::from_slice(&bytes)
            .map_err(|_| fail("InvalidResponse", "Invalid community response."))
    }
    async fn discovery(&self, address: &str) -> Result<NodeDiscovery, Failure> {
        let value = self
            .exchange(address, Method::GET, "/v1/node", None, None)
            .await?;
        let node: NodeDiscovery = serde_json::from_value(value)
            .map_err(|_| fail("InvalidResponse", "Invalid node discovery."))?;
        if node.protocol_version != PROTOCOL_VERSION {
            return Err(fail(
                "ProtocolMismatch",
                "This community uses an unsupported protocol version.",
            ));
        }
        if node.node_id.len() != 36
            || node.community_id.len() != 36
            || node.limits.max_page_size == 0
            || node.limits.max_message_page_size == 0
            || node.limits.max_event_batch == 0
        {
            return Err(fail("InvalidResponse", "Invalid node identity or limits."));
        }
        Ok(node)
    }
    async fn verify(&self, info: &ConnectionInfo) -> Result<NodeDiscovery, Failure> {
        let node = self.discovery(&info.origin).await?;
        if node.node_id != info.node_id || node.community_id != info.community_id {
            return Err(identity());
        }
        Ok(node)
    }
    async fn remote(&self, id: &str) -> Result<Arc<Remote>, Failure> {
        self.entries
            .lock()
            .await
            .get(id)
            .cloned()
            .ok_or_else(|| fail("Unauthenticated", "Community connection was removed."))
    }
    async fn token(&self, remote: &Remote) -> Result<String, Failure> {
        let mut secret = remote.secret.lock().await;
        if secret.is_none() && (remote.info.remembered || remote.info.storage_pending) {
            *secret = keyring("load", credential_key(&remote.info), None).await?;
        }
        secret.clone().ok_or_else(|| fail("Unauthenticated", "This session is no longer available. Ask an administrator for a new pairing invitation."))
    }
    pub async fn operation(&self, id: &str, request: Request) -> Result<Value, Failure> {
        let remote = self.remote(id).await?;
        if remote.removed.load(Ordering::SeqCst) {
            return Err(fail("Unauthenticated", "Connection removal is pending."));
        }
        if remote.info.replacement_pending {
            return Err(fail(
                "ReplacementPending",
                "Credential replacement needs attention in Community settings.",
            ));
        }
        let node = self.verify(&remote.info).await?;
        if matches!(&request, Request::Timezones { .. })
            && !node.capabilities.iter().any(|c| c == "timezones")
        {
            return Err(fail(
                "Unsupported",
                "Timezone search needs a community server update. You can keep your current timezone or enter its exact name.",
            ));
        }
        if matches!(&request, Request::MessageWindow { .. })
            && !node.capabilities.iter().any(|c| c == "message_windows")
        {
            return Err(fail(
                "ProtocolMismatch",
                "This community needs an update to support message navigation.",
            ));
        }
        let token = self.token(&remote).await?;
        let mut body = serde_json::to_value(request).map_err(|_| metadata())?;
        let op = body["op"].as_str().unwrap_or_default().to_owned();
        if matches!(
            op.as_str(),
            "chats" | "spaces" | "topics" | "messages" | "activity" | "changes"
        ) {
            body["limit"] = 1.into();
        }
        if op == "topics" {
            body["state"] = "".into();
        }
        let typed: Operation = serde_json::from_value(body)
            .map_err(|_| fail("InvalidInput", "Unsupported operation."))?;
        let body = serde_json::to_value(typed).map_err(|_| metadata())?;
        let response = self
            .exchange(
                &remote.info.origin,
                Method::POST,
                "/v1/operations",
                Some(&token),
                Some(body),
            )
            .await?;
        let _: OperationResponse = serde_json::from_value(response.clone())
            .map_err(|_| fail("InvalidResponse", "Invalid operation response."))?;
        if response["op"] != op || remote.removed.load(Ordering::SeqCst) {
            return Err(fail(
                "Unauthenticated",
                "Connection changed while the request was running.",
            ));
        }
        if op == "settings"
            && response["result"]["profile"]["principal_id"] != remote.info.principal_id
        {
            return Err(fail(
                "IdentityMismatch",
                "Session principal differs from this connection.",
            ));
        }
        Ok(response["result"].clone())
    }
    async fn save(&self, id: &str) -> Result<(), Failure> {
        let remote = self.remote(id).await?;
        if remote.removed.load(Ordering::SeqCst) {
            return Err(fail(
                "Unauthenticated",
                "Finish removing this connection first.",
            ));
        }
        if remote.info.replacement_pending {
            return Err(fail(
                "ReplacementPending",
                "Finish credential replacement first.",
            ));
        }
        let secret = self.token(&remote).await?;
        let mut info = remote.info.clone();
        info.storage_pending = true;
        // Persist intent first: a cancelled keyring reply may still have stored the item.
        self.entries.lock().await.insert(
            id.into(),
            Arc::new(Remote {
                info: info.clone(),
                secret: Mutex::new(Some(secret.clone())),
                removed: remote.removed.clone(),
            }),
        );
        self.persist().await?;
        keyring("save", credential_key(&info), Some(&secret)).await?;
        info.storage_pending = false;
        info.remembered = true;
        self.entries.lock().await.insert(
            id.into(),
            Arc::new(Remote {
                info,
                secret: Mutex::new(Some(secret)),
                removed: remote.removed.clone(),
            }),
        );
        self.persist().await
    }
    async fn publish(&self, info: ConnectionInfo, secret: Option<String>) -> Result<(), Failure> {
        let mut entries = self.entries.lock().await;
        let old = entries.get(&info.id).cloned().ok_or_else(metadata)?;
        // Stop old in-flight responses before persisting intent. A failed write stays
        // blocked in this process because rename may have succeeded before fsync failed.
        old.removed.store(true, Ordering::SeqCst);
        let infos: Vec<_> = entries
            .values()
            .map(|entry| {
                if entry.info.id == info.id {
                    &info
                } else {
                    &entry.info
                }
            })
            .filter(|info| {
                info.remembered
                    || info.storage_pending
                    || info.replacement_pending
                    || !info.cleanup_slot.is_empty()
            })
            .collect();
        write_private(
            &self.path,
            &serde_json::to_vec(&infos).map_err(|_| metadata())?,
        )?;
        entries.insert(
            info.id.clone(),
            Arc::new(Remote {
                info,
                secret: Mutex::new(secret),
                removed: Arc::new(AtomicBool::new(false)),
            }),
        );
        Ok(())
    }
    async fn revoke(&self, info: &ConnectionInfo, secret: &str) -> bool {
        if self.verify(info).await.is_err() {
            return false;
        }
        match self
            .exchange(
                &info.origin,
                Method::DELETE,
                "/v1/session",
                Some(secret),
                None,
            )
            .await
        {
            Ok(_) => true,
            Err(error) => error.code == "Unauthenticated",
        }
    }
    async fn cleanup(&self, id: &str) -> Result<(), Failure> {
        let remote = self.remote(id).await?;
        let mut info = remote.info.clone();
        if info.cleanup_slot.is_empty() {
            return Ok(());
        }
        if !info.cleanup_revoked {
            let old = keyring("load", &info.cleanup_slot, None).await?;
            if !self
                .revoke(&info, old.as_deref().ok_or_else(storage)?)
                .await
            {
                return Err(fail(
                    "CleanupPending",
                    "The replacement works, but revocation of the previous device session is unconfirmed. Retry cleanup when the community is available.",
                ));
            }
            // Persist confirmation before deletion, so a crash after deletion is resumable.
            info.cleanup_revoked = true;
            self.publish(info.clone(), remote.secret.lock().await.clone())
                .await?;
        }
        keyring("delete", &info.cleanup_slot, None).await?;
        info.cleanup_slot.clear();
        info.cleanup_revoked = false;
        self.publish(info, remote.secret.lock().await.clone()).await
    }
    async fn discard_replacement(&self, id: &str) -> Result<Value, Failure> {
        let remote = self.remote(id).await?;
        let mut info = remote.info.clone();
        if info.removing || !info.replacement_pending {
            return Err(fail("Conflict", "No interrupted pairing to discard."));
        }
        if !info.replacement_slot.is_empty() {
            if info.remembered || info.storage_pending {
                // Missing credentials require operator inspection; never claim
                // that a remote session with a lost credential was revoked.
                if let Some(secret) = keyring("optional", &info.replacement_slot, None).await?
                    && !self.revoke(&info, &secret).await
                {
                    return Err(fail(
                        "CleanupPending",
                        "Staged-session revocation is unconfirmed. Retry when the community is available.",
                    ));
                }
                keyring("delete", &info.replacement_slot, None).await?;
            }
            info.replacement_slot.clear();
        }
        self.publish(info.clone(), remote.secret.lock().await.clone())
            .await?;
        serde_json::to_value(JoinResult { connection: info, warning: "Interrupted pairing cleared locally. Ask the administrator to inspect that invitation and revoke any orphaned session before issuing a new pairing invitation. The saved workspace remains blocked until pairing finishes.".into() }).map_err(|_| metadata())
    }
    async fn replace(&self, id: &str, text: &str, device_label: String) -> Result<Value, Failure> {
        let remote = self.remote(id).await?;
        if remote.info.storage_pending {
            return Err(fail(
                "Conflict",
                "Finish saving this device session before pairing again. Unlock your keyring and use Save session.",
            ));
        }
        if remote.info.removing || !remote.info.cleanup_slot.is_empty() {
            return Err(fail(
                "Conflict",
                "Finish removal or previous-session cleanup before pairing again.",
            ));
        }
        let invitation = PrivateInvitation::parse(text).map_err(|e| fail("InvalidInput", e))?;
        if invitation.origin != remote.info.origin
            || invitation.node_id != remote.info.node_id
            || invitation.community_id != remote.info.community_id
        {
            return Err(identity());
        }
        if remote.info.replacement_invite == invitation.invite_id {
            return Err(fail(
                "EnrollmentUncertain",
                "This invitation was already attempted. Ask the administrator to inspect it and issue a new pairing invitation.",
            ));
        }
        self.verify(&remote.info).await?;
        let remember = remote.info.remembered || remote.info.storage_pending;
        if remember {
            keyring("check", "", None).await?;
        }
        if !remote.info.replacement_slot.is_empty() {
            return Err(fail(
                "ReplacementPending",
                "Resume the staged replacement before requesting another invitation.",
            ));
        }
        let mut info = remote.info.clone();
        info.replacement_pending = true;
        info.replacement_invite = invitation.invite_id;
        self.publish(info.clone(), remote.secret.lock().await.clone())
            .await?;
        let body = serde_json::to_value(Enrollment {
            node_id: info.node_id.clone(),
            community_id: info.community_id.clone(),
            secret: invitation.secret,
            device_label,
        })
        .map_err(|_| metadata())?;
        let response = self.exchange(&info.origin, Method::POST, "/v1/enroll", None, Some(body)).await
            .map_err(|_| fail("EnrollmentUncertain", "Pairing was not confirmed. Ask the administrator to inspect the invitation before supplying a new one. This invitation will not be retried automatically."))?;
        let session: DeviceSession = serde_json::from_value(response).map_err(|_| fail("EnrollmentUncertain", "Pairing returned an invalid response. Ask the administrator to inspect its status."))?;
        if session.principal_id != info.principal_id {
            let revoked = self.revoke(&info, &session.secret).await;
            return Err(fail(
                "AccountMismatch",
                if revoked {
                    "This invitation paired a different account. Its session was revoked and was not installed. Request a pairing invitation for the saved account."
                } else {
                    "This invitation paired a different account. It was not installed; revocation is unconfirmed. Ask the administrator to revoke that session and pair the saved account."
                },
            ));
        }
        let slot = format!("{}:{}", id, session.session_id);
        if !valid_slot(id, &slot) || slot == credential_key(&info) {
            let _ = self.revoke(&info, &session.secret).await;
            return Err(fail(
                "EnrollmentUncertain",
                "Invalid replacement session identity. Ask the administrator to inspect pairing and revocation status.",
            ));
        }
        info.replacement_slot = slot;
        self.publish(info.clone(), remote.secret.lock().await.clone())
            .await?;
        if remember {
            keyring("save", &info.replacement_slot, Some(&session.secret)).await?;
        }
        self.install_replacement(info, session.secret, remote.secret.lock().await.clone())
            .await
    }
    async fn resume_replacement(&self, id: &str) -> Result<Value, Failure> {
        let remote = self.remote(id).await?;
        let info = remote.info.clone();
        if info.removing || !info.replacement_pending || info.replacement_slot.is_empty() {
            return Err(fail(
                "EnrollmentUncertain",
                "No staged credential can be resumed. Ask the administrator to inspect the invitation and issue a new pairing invitation.",
            ));
        }
        let secret = keyring("optional", &info.replacement_slot, None).await?.ok_or_else(|| fail("EnrollmentUncertain", "The staged credential is missing. Clear interrupted pairing and ask the administrator to inspect its status before issuing a new invitation."))?;
        self.verify(&info).await?;
        let response = self
            .exchange(
                &info.origin,
                Method::POST,
                "/v1/operations",
                Some(&secret),
                Some(serde_json::json!({"op":"settings"})),
            )
            .await?;
        if response["op"] != "settings"
            || response["result"]["profile"]["principal_id"] != info.principal_id
        {
            return Err(fail(
                "AccountMismatch",
                "Staged credential does not identify the saved account. It was not installed.",
            ));
        }
        self.install_replacement(info, secret, None).await
    }
    async fn install_replacement(
        &self,
        mut info: ConnectionInfo,
        secret: String,
        old_secret: Option<String>,
    ) -> Result<Value, Failure> {
        let remembered = info.remembered || info.storage_pending;
        if remembered {
            info.cleanup_slot = credential_key(&info).to_owned();
        }
        info.credential_slot = info.replacement_slot.clone();
        info.replacement_slot.clear();
        info.replacement_pending = false;
        info.storage_pending = false;
        info.remembered = remembered;
        let id = info.id.clone();
        self.publish(info.clone(), Some(secret)).await?;
        let warning = if remembered {
            match self.cleanup(&id).await {
                Ok(()) => "",
                Err(_) => {
                    "Replacement activated. Previous-session cleanup is incomplete; use Finish cleanup in Community settings."
                }
            }
        } else if let Some(old) = old_secret {
            if self.revoke(&info, &old).await {
                ""
            } else {
                "Replacement activated for this process only. Previous-session revocation is unconfirmed; ask the administrator to revoke the old device."
            }
        } else {
            "Replacement activated for this process only. Ask the administrator to revoke the previous device if it remains active."
        };
        serde_json::to_value(JoinResult {
            connection: self.remote(&id).await?.info.clone(),
            warning: warning.into(),
        })
        .map_err(|_| metadata())
    }
    pub async fn command(&self, command: Command) -> Result<Value, Failure> {
        // Management changes serialize, while independent communities keep serving requests.
        let _guard = self.administration.lock().await;
        match command {
            Command::List {} => serde_json::to_value(
                self.entries
                    .lock()
                    .await
                    .values()
                    .map(|r| &r.info)
                    .collect::<Vec<_>>(),
            )
            .map_err(|_| metadata()),
            Command::Label { id, label } => {
                let label = label.trim().to_owned();
                if label.len() > 80 || label.chars().any(char::is_control) {
                    return Err(fail(
                        "InvalidInput",
                        "Use a local label of at most 80 UTF-8 bytes without control characters.",
                    ));
                }
                let remote = self.remote(&id).await?;
                if remote.info.removing {
                    return Err(fail("Conflict", "Finish removing this connection first."));
                }
                let mut info = remote.info.clone();
                info.label = label;
                let replacement = Arc::new(Remote {
                    info,
                    secret: Mutex::new(remote.secret.lock().await.clone()),
                    removed: remote.removed.clone(),
                });
                self.entries.lock().await.insert(id.clone(), replacement);
                if let Err(error) = self.persist().await {
                    self.entries.lock().await.insert(id, remote);
                    return Err(error);
                }
                Ok(Value::Null)
            }
            Command::Selection { id } => {
                let path = self.path.with_file_name("selection.json");
                if let Some(id) = id {
                    if id != "local"
                        && !id.is_empty()
                        && !self.entries.lock().await.contains_key(&id)
                    {
                        return Err(fail("InvalidInput", "Unknown community selection."));
                    }
                    write_private(&path, &serde_json::to_vec(&id).map_err(|_| metadata())?)?;
                    Ok(Value::Null)
                } else {
                    match std::fs::read(&path) {
                        Ok(bytes) if bytes.len() <= 256 => serde_json::from_slice::<String>(&bytes)
                            .map(Value::String)
                            .map_err(|_| metadata()),
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                            Ok(Value::String(String::new()))
                        }
                        _ => Err(metadata()),
                    }
                }
            }
            Command::InspectInvitation { text } => {
                let invitation = PrivateInvitation::parse(&text)
                    .map_err(|message| fail("InvalidInput", message))?;
                let node = self.discovery(&origin(&invitation.origin)?).await?;
                if node.node_id != invitation.node_id
                    || node.community_id != invitation.community_id
                {
                    return Err(identity());
                }
                Ok(serde_json::json!({"invitation":invitation, "discovery":node}))
            }
            Command::Inspect { address } => {
                serde_json::to_value(self.discovery(&origin(&address)?).await?)
                    .map_err(|_| metadata())
            }
            Command::Join {
                address,
                node_id,
                community_id,
                invite,
                device_label,
                remember,
            } => {
                let address = origin(&address)?;
                if self.entries.lock().await.len() >= MAX_CONNECTIONS {
                    return Err(fail(
                        "CapacityExceeded",
                        "Remove a connection before adding another (limit 16).",
                    ));
                }
                let node = self.discovery(&address).await?;
                if node.node_id != node_id || node.community_id != community_id {
                    return Err(identity());
                }
                if self
                    .entries
                    .lock()
                    .await
                    .values()
                    .any(|r| r.info.node_id == node_id && r.info.community_id == community_id)
                {
                    return Err(fail(
                        "Conflict",
                        "This community is already connected. Remove its connection before pairing again.",
                    ));
                }
                if remember {
                    keyring("check", "", None).await?;
                }
                let body = serde_json::to_value(Enrollment {
                    node_id: node_id.clone(),
                    community_id: community_id.clone(),
                    secret: invite,
                    device_label,
                })
                .map_err(|_| metadata())?;
                let response = self
                    .exchange(&address, Method::POST, "/v1/enroll", None, Some(body))
                    .await.map_err(|error| {
                        if matches!(error.code, "Unavailable" | "InvalidResponse" | "Redirect") {
                            fail("EnrollmentUncertain", "Joining could not be confirmed. Do not reuse this invitation yet. Ask the administrator to check its status and issue a pairing invitation if it was consumed.")
                        } else { error }
                    })?;
                let session: DeviceSession = serde_json::from_value(response).map_err(|_| fail("InvalidResponse", "Enrollment response was lost or invalid. Ask the administrator to inspect the invite before pairing again."))?;
                let id = format!("{node_id}:{community_id}:{}", session.principal_id);
                let info = ConnectionInfo {
                    id: id.clone(),
                    origin: address,
                    label: String::new(),
                    node_id,
                    community_id,
                    principal_id: session.principal_id,
                    remembered: false,
                    storage_pending: false,
                    removing: false,
                    credential_slot: String::new(),
                    replacement_pending: false,
                    replacement_invite: String::new(),
                    replacement_slot: String::new(),
                    cleanup_slot: String::new(),
                    cleanup_revoked: false,
                };
                self.entries.lock().await.insert(
                    id.clone(),
                    Arc::new(Remote {
                        info,
                        secret: Mutex::new(Some(session.secret)),
                        removed: Arc::new(AtomicBool::new(false)),
                    }),
                );
                let warning = if remember && self.save(&id).await.is_err() {
                    "Enrollment succeeded but saving the session did not finish. Keep this window open and use Save session after unlocking your keyring, or remove this connection."
                } else {
                    ""
                };
                let info = self.remote(&id).await?.info.clone();
                serde_json::to_value(JoinResult {
                    connection: info,
                    warning: warning.into(),
                })
                .map_err(|_| metadata())
            }
            Command::Replace {
                id,
                text,
                device_label,
            } => self.replace(&id, &text, device_label).await,
            Command::ResumeReplacement { id } => self.resume_replacement(&id).await,
            Command::DiscardReplacement { id } => self.discard_replacement(&id).await,
            Command::Cleanup { id } => {
                self.cleanup(&id).await?;
                serde_json::to_value(self.remote(&id).await?.info.clone()).map_err(|_| metadata())
            }
            Command::Save { id } => {
                self.save(&id).await?;
                serde_json::to_value(self.remote(&id).await?.info.clone()).map_err(|_| metadata())
            }
            Command::Remove { id } => {
                let remote = self.remote(&id).await?;
                remote.removed.store(true, Ordering::SeqCst);
                let mut info = remote.info.clone();
                info.removing = true;
                let token = self.token(&remote).await;
                let pending = Arc::new(Remote {
                    info,
                    secret: Mutex::new(token.as_ref().ok().cloned()),
                    removed: remote.removed.clone(),
                });
                self.entries.lock().await.insert(id.clone(), pending);
                self.persist().await?;
                let revoked = if let Ok(token) = token {
                    self.revoke(&remote.info, &token).await
                } else {
                    false
                };
                let mut revoked = revoked
                    && !(remote.info.replacement_pending
                        && remote.info.replacement_slot.is_empty());
                for slot in [&remote.info.replacement_slot, &remote.info.cleanup_slot] {
                    if !slot.is_empty() {
                        if !(remote.info.remembered || remote.info.storage_pending) {
                            revoked = false;
                            continue;
                        }
                        if slot == &remote.info.cleanup_slot && remote.info.cleanup_revoked {
                            // Confirmation was persisted before an interrupted deletion.
                        } else if let Ok(Some(token)) = keyring("load", slot, None).await {
                            revoked &= self.revoke(&remote.info, &token).await;
                        } else {
                            revoked = false;
                        }
                        keyring("delete", slot, None).await?;
                    }
                }
                if remote.info.remembered || remote.info.storage_pending {
                    keyring("delete", credential_key(&remote.info), None).await?;
                }
                self.entries.lock().await.remove(&id);
                self.persist().await?;
                Ok(
                    serde_json::json!({"revoked":revoked,"warning":if revoked { "" } else { "Local connection removed. Remote revocation could not be confirmed; ask the community administrator to revoke this device session." }}),
                )
            }
        }
    }
}

#[tauri::command]
pub async fn connections(
    state: tauri::State<'_, Connections>,
    command: Command,
) -> Result<Value, Failure> {
    state.command(command).await
}

fn write_private(path: &std::path::Path, bytes: &[u8]) -> Result<(), Failure> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let parent = path.parent().ok_or_else(metadata)?;
    std::fs::create_dir_all(parent).map_err(|_| metadata())?;
    std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))
        .map_err(|_| metadata())?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| metadata())?
        .as_nanos();
    let temporary = path.with_extension(format!("{nonce}.tmp"));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temporary)
        .map_err(|_| metadata())?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        std::fs::rename(&temporary, path)?;
        std::fs::File::open(parent)?.sync_all()
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result.map_err(|_| metadata())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn persists_recovery_metadata_without_credentials_or_session_only_entries() {
        use std::os::unix::fs::PermissionsExt;
        let directory = std::env::temp_dir().join(format!(
            "commons-metadata-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = directory.join("connections.json");
        let store = Connections::new(path.clone()).unwrap();
        for (principal, pending) in [("saved", true), ("temporary", false)] {
            let info = ConnectionInfo {
                id: format!("node:community:{principal}"),
                origin: "https://example.org".into(),
                label: if pending {
                    "Saved label".into()
                } else {
                    String::new()
                },
                node_id: "node".into(),
                community_id: "community".into(),
                principal_id: principal.into(),
                remembered: false,
                storage_pending: pending,
                removing: pending,
                credential_slot: String::new(),
                replacement_pending: false,
                replacement_invite: String::new(),
                replacement_slot: String::new(),
                cleanup_slot: String::new(),
                cleanup_revoked: false,
            };
            store.entries.lock().await.insert(
                info.id.clone(),
                Arc::new(Remote {
                    info,
                    secret: Mutex::new(Some("never-write-this-secret".into())),
                    removed: Arc::new(AtomicBool::new(pending)),
                }),
            );
        }
        store
            .command(Command::Label {
                id: "node:community:temporary".into(),
                label: "Temporary label".into(),
            })
            .await
            .unwrap();
        assert_eq!(
            store
                .remote("node:community:temporary")
                .await
                .unwrap()
                .info
                .label,
            "Temporary label"
        );
        assert!(
            store
                .command(Command::Label {
                    id: "node:community:temporary".into(),
                    label: "é".repeat(41)
                })
                .await
                .is_err()
        );
        assert!(
            store
                .command(Command::Label {
                    id: "node:community:temporary".into(),
                    label: "bad\nlabel".into()
                })
                .await
                .is_err()
        );
        store.persist().await.unwrap();
        let contents = std::fs::read_to_string(&path).unwrap();
        assert!(!contents.contains("never-write-this-secret"));
        assert!(!contents.contains("temporary"));
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(
            store
                .command(Command::Selection {
                    id: Some("never-write-this-secret".into())
                })
                .await
                .is_err()
        );
        store
            .command(Command::Selection {
                id: Some("node:community:saved".into()),
            })
            .await
            .unwrap();
        let reopened = Connections::new(path).unwrap();
        assert_eq!(
            reopened
                .command(Command::Selection { id: None })
                .await
                .unwrap(),
            "node:community:saved"
        );
        let selection_path = directory.join("selection.json");
        assert_eq!(
            std::fs::metadata(&selection_path)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        assert!(
            !std::fs::read_to_string(selection_path)
                .unwrap()
                .contains("secret")
        );
        let remote = reopened.remote("node:community:saved").await.unwrap();
        assert_eq!(remote.info.label, "Saved label");
        assert!(remote.info.storage_pending && remote.info.removing);
        assert!(remote.removed.load(Ordering::SeqCst));
        assert!(remote.secret.lock().await.is_none());
        std::fs::remove_dir_all(directory).unwrap();
    }
    #[tokio::test]
    async fn interrupted_pairing_blocks_old_requests_and_same_invitation_after_restart() {
        let directory =
            std::env::temp_dir().join(format!("commons-pairing-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("connections.json");
        let node = "11111111-1111-4111-8111-111111111111";
        let community = "22222222-2222-4222-8222-222222222222";
        let invite = "33333333-3333-4333-8333-333333333333";
        let id = format!("{node}:{community}:member");
        // Existing metadata without recovery fields remains readable.
        let original = serde_json::json!([{"id":id,"origin":"https://example.org","node_id":node,"community_id":community,"principal_id":"member","remembered":true,"removing":false}]);
        write_private(&path, &serde_json::to_vec(&original).unwrap()).unwrap();
        let store = Connections::new(path.clone()).unwrap();
        let old = store.remote(&id).await.unwrap();
        let mut info = old.info.clone();
        info.replacement_pending = true;
        info.replacement_invite = invite.into();
        store
            .publish(info.clone(), Some("old-secret-never-persisted".into()))
            .await
            .unwrap();
        assert!(old.removed.load(Ordering::SeqCst));
        let mut reopened = Connections::new(path.clone()).unwrap();
        assert_eq!(
            reopened
                .operation(&id, Request::Settings {})
                .await
                .unwrap_err()
                .code,
            "ReplacementPending"
        );
        let invitation = serde_json::json!({"version":1,"origin":"https://example.org","node_id":node,"community_id":community,"invite_id":invite,"expires_at_ms":1,"secret":"private-invitation-code"});
        assert_eq!(
            reopened
                .replace(&id, &invitation.to_string(), "test".into())
                .await
                .unwrap_err()
                .code,
            "EnrollmentUncertain"
        );
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(!saved.contains("old-secret") && !saved.contains("private-invitation-code"));
        // Reject aliasing a staged or cleanup slot to the active credential.
        for field in ["replacement_slot", "cleanup_slot"] {
            let mut invalid: Value = serde_json::from_str(&saved).unwrap();
            invalid[0][field] = id.clone().into();
            write_private(&path, &serde_json::to_vec(&invalid).unwrap()).unwrap();
            assert!(Connections::new(path.clone()).is_err());
        }
        // A failed publication cannot re-enable an old in-flight request.
        reopened.path = path.join("not-a-directory");
        let blocked = reopened.remote(&id).await.unwrap();
        assert_eq!(
            reopened.publish(info, None).await.unwrap_err().code,
            "ConnectionStorage"
        );
        assert!(blocked.removed.load(Ordering::SeqCst));
        std::fs::remove_dir_all(directory).unwrap();
    }
    #[tokio::test]
    async fn cooldown_rejects_requests_before_connecting_and_expires() {
        let store =
            Connections::new(std::env::temp_dir().join("commons-unused-cooldown-test.json"))
                .unwrap();
        let address = "https://127.0.0.1:1";
        store
            .cooldowns
            .lock()
            .await
            .insert(address.into(), Instant::now() + Duration::from_secs(2));
        let error = store
            .exchange(address, Method::GET, "/v1/node", None, None)
            .await
            .unwrap_err();
        assert_eq!(error.code, "RateLimited");
        assert!((1..=2).contains(&error.retry_after_seconds.unwrap()));
        let other = store
            .exchange("https://127.0.0.1:2", Method::GET, "/v1/node", None, None)
            .await
            .unwrap_err();
        assert_eq!(other.code, "Unavailable");
        store
            .cooldowns
            .lock()
            .await
            .insert(address.into(), Instant::now());
        assert_eq!(
            store
                .exchange(address, Method::GET, "/v1/node", None, None)
                .await
                .unwrap_err()
                .code,
            "Unavailable"
        );
        assert_eq!(retry_seconds(Some("2")), 2);
        assert_eq!(retry_seconds(Some("0")), 0);
        for value in [None, Some("bad"), Some("-1"), Some("86401")] {
            assert_eq!(retry_seconds(value), 60);
        }
    }
    #[test]
    fn rejects_unsafe_origins() {
        for value in [
            "http://example.com",
            "https://user@example.com",
            "https://example.com/path",
            "https://example.com/?token=x",
            "https://example.com/#secret",
            "file:///tmp/x",
        ] {
            assert!(origin(value).is_err(), "{value}");
        }
        assert_eq!(
            origin("https://EXAMPLE.com:443/").unwrap(),
            "https://example.com"
        );
    }
}
