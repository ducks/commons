//! Private, explicit invitation handoff. Never include this text in public URLs or logs.
use serde::{Deserialize, Serialize};

pub const MAX_BYTES: usize = 4096;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrivateInvitation {
    pub version: u8,
    pub origin: String,
    pub invite_id: String,
    pub expires_at_ms: u64,
    pub node_id: String,
    pub community_id: String,
    pub secret: String,
}

pub fn https_origin(address: &str) -> Result<String, &'static str> {
    if address.len() > 1024 || address.chars().any(char::is_whitespace) {
        return Err("Invalid community address.");
    }
    let url = url::Url::parse(address).map_err(|_| "Enter a full HTTPS community address.")?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path() != "/"
    {
        return Err("Use an HTTPS origin without a path, credentials, query or fragment.");
    }
    Ok(url.origin().ascii_serialization())
}
impl PrivateInvitation {
    pub fn parse(text: &str) -> Result<Self, &'static str> {
        if text.len() > MAX_BYTES {
            return Err("Invitation exceeds the 4096-byte limit.");
        }
        let value: Self = serde_json::from_str(text)
            .map_err(|_| "Paste the complete private invitation text.")?;
        if value.version != 1 {
            return Err("Unsupported invitation version.");
        }
        https_origin(&value.origin)?;
        for id in [&value.node_id, &value.community_id, &value.invite_id] {
            if uuid::Uuid::parse_str(id)
                .map(|v| v.to_string() != *id)
                .unwrap_or(true)
            {
                return Err("Invalid invitation identity.");
            }
        }
        if value.secret.is_empty()
            || value.secret.len() > 256
            || !value
                .secret
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err("Invalid invitation code.");
        }
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> serde_json::Value {
        serde_json::json!({"version":1,"origin":"https://example.org","invite_id":"33333333-3333-4333-8333-333333333333","expires_at_ms":1,"node_id":"11111111-1111-4111-8111-111111111111","community_id":"22222222-2222-4222-8222-222222222222","secret":"private-code"})
    }
    #[test]
    fn private_handoff_is_bounded_and_strict() {
        assert!(PrivateInvitation::parse(&sample().to_string()).is_ok());
        for (key, value) in [
            ("version", serde_json::json!(2)),
            ("origin", serde_json::json!("http://example.org")),
            ("node_id", serde_json::json!("not-a-uuid")),
            ("secret", serde_json::json!("x".repeat(257))),
            ("extra", serde_json::json!(true)),
        ] {
            let mut input = sample();
            input[key] = value;
            assert!(PrivateInvitation::parse(&input.to_string()).is_err());
        }
        assert!(PrivateInvitation::parse(&" ".repeat(MAX_BYTES + 1)).is_err());
        assert!(PrivateInvitation::parse("{}").is_err());
        for address in [
            "https://user@example.org",
            "https://example.org/path",
            "https://example.org/?secret=x",
            "https://example.org/#x",
            "https://example.org\n",
        ] {
            assert!(https_origin(address).is_err());
        }
    }
}
