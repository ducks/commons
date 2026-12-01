use serde::{Deserialize, Serialize};
use zbus::zvariant::Type;

#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct InviteGrant {
    pub scope_id: String,
    pub role: String,
}

#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct InviteRequest {
    pub target_principal: String,
    pub grants: Vec<InviteGrant>,
}

// Credential-bearing responses intentionally do not implement Debug.
#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Serialize, Deserialize, Type)]
pub struct Invitation {
    pub id: String,
    pub secret: String,
    pub node_id: String,
    pub community_id: String,
    pub expires_at_ms: u64,
}

#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Enrollment {
    pub node_id: String,
    pub community_id: String,
    pub secret: String,
    pub device_label: String,
}

#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Serialize, Deserialize)]
pub struct DeviceSession {
    pub principal_id: String,
    pub session_id: String,
    pub secret: String,
    pub expires_at_ms: u64,
}

#[cfg_attr(feature = "network", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct InviteStatus {
    pub id: String,
    pub target_principal: String,
    pub consumed_principal: String,
    pub consumed_session: String,
    pub revoked: bool,
    pub expires_at_ms: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enrollment_cannot_choose_its_author_or_kind() {
        let request = serde_json::json!({
            "node_id": "n", "community_id": "c", "secret": "s", "device_label": "laptop"
        });
        assert!(serde_json::from_value::<Enrollment>(request.clone()).is_ok());
        for field in ["uid", "principal_id", "kind", "author_id", "grants"] {
            let mut spoofed = request.clone();
            spoofed[field] = serde_json::json!("override");
            assert!(serde_json::from_value::<Enrollment>(spoofed).is_err());
        }
    }
}
