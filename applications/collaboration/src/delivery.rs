use crate::{
    Service,
    access::{self, database, invalid},
    messages,
};
use commons_collaboration_api::{AccessError, Change, ChangePage, ReadPosition};
use hmac::{Hmac, Mac};
use sha2::Sha256;
use tokio_postgres::Transaction;

type Result<T> = std::result::Result<T, AccessError>;
fn resync() -> AccessError {
    AccessError::ResyncRequired("clear cached state and begin an authorized resync".into())
}
fn cursor_error() -> AccessError {
    AccessError::InvalidCursor("invalid delivery cursor".into())
}
fn encode(key: &[u8], principal: &str, sequence: i64) -> Result<String> {
    let payload = format!("delivery-v1:{principal}:{sequence}");
    let mut mac = Hmac::<Sha256>::new_from_slice(key).map_err(|_| cursor_error())?;
    mac.update(payload.as_bytes());
    Ok(format!(
        "{}.{}",
        hex::encode(payload),
        hex::encode(mac.finalize().into_bytes())
    ))
}
fn decode(key: &[u8], principal: &str, token: &str) -> Result<i64> {
    if token.is_empty() {
        return Err(resync());
    }
    if token.len() > 512 {
        return Err(cursor_error());
    }
    let (payload, signature) = token.split_once('.').ok_or_else(cursor_error)?;
    let payload = hex::decode(payload).map_err(|_| cursor_error())?;
    let signature = hex::decode(signature).map_err(|_| cursor_error())?;
    let mut mac = Hmac::<Sha256>::new_from_slice(key).map_err(|_| cursor_error())?;
    mac.update(&payload);
    mac.verify_slice(&signature).map_err(|_| cursor_error())?;
    let payload = String::from_utf8(payload).map_err(|_| cursor_error())?;
    let value = payload
        .strip_prefix(&format!("delivery-v1:{principal}:"))
        .ok_or_else(cursor_error)?;
    let sequence: i64 = value.parse().map_err(|_| cursor_error())?;
    if sequence < 0 {
        return Err(cursor_error());
    }
    Ok(sequence)
}

pub(crate) async fn record(
    tx: &Transaction<'_>,
    scope: &str,
    conversation: &str,
    message: &str,
    kind: &str,
    recipient: Option<&str>,
) -> Result<()> {
    tx.execute(
        "SELECT commons_emit($1,$2,$3,$4,$5)",
        &[&scope, &conversation, &message, &kind, &recipient],
    )
    .await
    .map_err(database)?;
    Ok(())
}

impl Service {
    pub(crate) async fn sync_start(&self, caller_context: crate::Caller) -> Result<String> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let actor = self
            .actor_with(&tx, caller_context)
            .await
            .map_err(access::identity)?;
        let row = tx
            .query_opt(
                "SELECT sequence FROM delivery_streams WHERE principal_id=$1",
                &[&actor.user.principal_id],
            )
            .await
            .map_err(database)?;
        let sequence = row.map_or(0, |row| row.get(0));
        let token = encode(&self.delivery_key, &actor.user.principal_id, sequence)?;
        self.finish(tx, caller_context).await?;
        Ok(token)
    }
    pub(crate) async fn changes(
        &self,
        caller_context: crate::Caller,
        token: &str,
        limit: u32,
    ) -> Result<ChangePage> {
        access::page_limit(limit, self.max_event_batch)?;
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let actor = self
            .actor_with(&tx, caller_context)
            .await
            .map_err(access::identity)?;
        let principal = &actor.user.principal_id;
        let after = decode(&self.delivery_key, principal, token)?;
        let rows = tx.query("SELECT sequence,kind,COALESCE(scope_id,''),conversation_id,message_id FROM delivery_events WHERE principal_id=$1 AND sequence>$2 ORDER BY sequence LIMIT $3", &[&principal,&after,&i64::from(limit)]).await.map_err(database)?;
        let scopes: Vec<String> = rows.iter().map(|row| row.get(2)).collect();
        // Lock before checking membership, with a new statement after any wait.
        tx.query(
            "SELECT id FROM access_scopes WHERE id=ANY($1) ORDER BY id FOR UPDATE",
            &[&scopes],
        )
        .await
        .map_err(database)?;
        let stream = tx
            .query_opt(
                "SELECT sequence,floor FROM delivery_streams WHERE principal_id=$1",
                &[&principal],
            )
            .await
            .map_err(database)?;
        let (head, floor) =
            stream.map_or((0, 0), |row| (row.get::<_, i64>(0), row.get::<_, i64>(1)));
        if after < floor {
            return Err(resync());
        }
        if after > head {
            return Err(cursor_error());
        }
        let allowed: Vec<String> = tx
            .query(
                "SELECT scope_id FROM memberships WHERE principal_id=$1 AND scope_id=ANY($2)",
                &[&principal, &scopes],
            )
            .await
            .map_err(database)?
            .iter()
            .map(|row| row.get(0))
            .collect();
        let scanned = rows.last().map_or(after, |row| row.get(0));
        let items = rows
            .iter()
            .filter(|row| {
                row.get::<_, &str>(1) == "access_lost"
                    || (row.get::<_, &str>(1) == "settings_changed"
                        && row.get::<_, &str>(2).is_empty())
                    || allowed.iter().any(|scope| scope == row.get::<_, &str>(2))
            })
            .map(|row| Change {
                sequence: row.get::<_, i64>(0) as u64,
                kind: row.get(1),
                scope_id: row.get(2),
                conversation_id: row.get(3),
                message_id: row.get(4),
            })
            .collect();
        let cursor = encode(&self.delivery_key, principal, scanned)?;
        self.finish(tx, caller_context).await?;
        Ok(ChangePage {
            items,
            cursor,
            has_more: scanned < head,
        })
    }
    pub(crate) async fn read_state(
        &self,
        caller_context: crate::Caller,
        conversation: &str,
        mark: Option<u64>,
    ) -> Result<ReadPosition> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let actor = self
            .actor_with(&tx, caller_context)
            .await
            .map_err(access::identity)?;
        let scope = messages::authorize(&tx, &actor.user.principal_id, conversation).await?;
        let previous = tx
            .query_opt(
                "SELECT position FROM read_positions WHERE principal_id=$1 AND conversation_id=$2",
                &[&actor.user.principal_id, &conversation],
            )
            .await
            .map_err(database)?
            .map_or(0, |row| row.get::<_, i64>(0));
        let mut position = previous;
        if let Some(mark) = mark {
            let mark = i64::try_from(mark)
                .map_err(|_| invalid("read position exceeds conversation head"))?;
            let head: i64 = tx
                .query_one(
                    "SELECT next_position-1 FROM conversations WHERE id=$1",
                    &[&conversation],
                )
                .await
                .map_err(database)?
                .get(0);
            if mark > head {
                return Err(invalid("read position exceeds conversation head"));
            }
            if mark > previous {
                position = mark;
                tx.execute("INSERT INTO read_positions VALUES($1,$2,$3) ON CONFLICT(principal_id,conversation_id) DO UPDATE SET position=GREATEST(read_positions.position,excluded.position)", &[&actor.user.principal_id,&conversation,&position]).await.map_err(database)?;
                record(
                    &tx,
                    &scope.id,
                    conversation,
                    "",
                    "read_changed",
                    Some(&actor.user.principal_id),
                )
                .await?;
            }
        }
        self.finish(tx, caller_context).await?;
        Ok(ReadPosition {
            conversation_id: conversation.into(),
            position: position as u64,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn durable_cursor_binds_principal_and_key_without_page_size_or_clock() {
        let key = [7; 32];
        let token = encode(&key, "alice", 42).unwrap();
        assert_eq!(decode(&key, "alice", &token).unwrap(), 42);
        assert!(decode(&key, "bob", &token).is_err());
        assert!(decode(&[8; 32], "alice", &token).is_err());
        assert!(decode(&key, "alice", &(token + "0")).is_err());
        assert!(matches!(
            decode(&key, "alice", ""),
            Err(AccessError::ResyncRequired(_))
        ));
    }
}
