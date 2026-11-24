use commons_collaboration_api::AccessError;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Serialize, Deserialize)]
struct Cursor {
    principal: String,
    filter: String,
    after: String,
    limit: u32,
    issued: u64,
}

fn invalid() -> AccessError {
    AccessError::InvalidCursor("restart pagination".into())
}

fn now() -> Result<u64, AccessError> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|time| time.as_secs())
        .map_err(|_| invalid())
}

pub fn encode(
    key: &[u8; 32],
    principal: &str,
    filter: &str,
    after: &str,
    limit: u32,
) -> Result<String, AccessError> {
    let payload = serde_json::to_vec(&Cursor {
        principal: principal.into(),
        filter: filter.into(),
        after: after.into(),
        limit,
        issued: now()?,
    })
    .map_err(|_| invalid())?;
    let mut mac = Hmac::<Sha256>::new_from_slice(key).map_err(|_| invalid())?;
    mac.update(&payload);
    Ok(format!(
        "{}.{}",
        hex::encode(&payload),
        hex::encode(mac.finalize().into_bytes())
    ))
}

pub fn decode(
    key: &[u8; 32],
    token: &str,
    principal: &str,
    filter: &str,
    limit: u32,
) -> Result<String, AccessError> {
    if token.is_empty() {
        return Ok(String::new());
    }
    if token.len() > 2048 {
        return Err(invalid());
    }
    let (payload, signature) = token.split_once('.').ok_or_else(invalid)?;
    let payload = hex::decode(payload).map_err(|_| invalid())?;
    let signature = hex::decode(signature).map_err(|_| invalid())?;
    let mut mac = Hmac::<Sha256>::new_from_slice(key).map_err(|_| invalid())?;
    mac.update(&payload);
    mac.verify_slice(&signature).map_err(|_| invalid())?;
    let cursor: Cursor = serde_json::from_slice(&payload).map_err(|_| invalid())?;
    let age = now()?.checked_sub(cursor.issued).ok_or_else(invalid)?;
    if cursor.principal != principal
        || cursor.filter != filter
        || cursor.limit != limit
        || age > 300
    {
        return Err(invalid());
    }
    Ok(cursor.after)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn binds_cursor_to_caller_filter_limit_and_service_key() {
        let key = [7; 32];
        let token = encode(&key, "alice", "spaces", "last", 2).unwrap();
        assert_eq!(decode(&key, &token, "alice", "spaces", 2).unwrap(), "last");
        assert!(decode(&key, &token, "bob", "spaces", 2).is_err());
        assert!(decode(&key, &token, "alice", "topics", 2).is_err());
        assert!(decode(&key, &token, "alice", "spaces", 3).is_err());
        assert!(decode(&[8; 32], &token, "alice", "spaces", 2).is_err());
        assert!(decode(&key, &(token + "0"), "alice", "spaces", 2).is_err());
    }
}
