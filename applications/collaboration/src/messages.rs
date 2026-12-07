use crate::{
    Service,
    access::{self, database, denied, id, invalid},
    cursor,
};
use commons_collaboration_api::*;
use sha2::{Digest, Sha256};
use tokio_postgres::{Row, Transaction};

type Result<T> = std::result::Result<T, AccessError>;
pub(crate) const SYSTEM: &str = "00000000-0000-0000-0000-000000000002";
const COLUMNS: &str = "id,conversation_id,author_id,position,revision,COALESCE(reply_to,'') AS reply_to,created_at_ms,updated_at_ms,hidden,kind,payload_version,COALESCE(payload::text,'') AS payload";

fn envelope(row: &Row) -> MessageEnvelope {
    MessageEnvelope {
        base: MessageBase {
            id: row.get("id"),
            conversation_id: row.get("conversation_id"),
            author_id: row.get("author_id"),
            position: row.get::<_, i64>("position") as u64,
            revision: row.get::<_, i64>("revision") as u64,
            reply_to: row.get("reply_to"),
            created_at_ms: row.get::<_, i64>("created_at_ms") as u64,
            updated_at_ms: row.get::<_, i64>("updated_at_ms") as u64,
            hidden: row.get("hidden"),
        },
        kind: row.get("kind"),
        payload_version: row.get::<_, i32>("payload_version") as u32,
        payload_json: row.get("payload"),
    }
    .sanitized()
}
pub(crate) async fn fetch(tx: &Transaction<'_>, message: &str) -> Result<MessageEnvelope> {
    let row = tx
        .query_opt(
            &format!("SELECT {COLUMNS} FROM messages WHERE id=$1"),
            &[&message],
        )
        .await
        .map_err(database)?
        .ok_or_else(denied)?;
    Ok(envelope(&row))
}
pub(crate) async fn authorize(
    tx: &Transaction<'_>,
    caller: &str,
    conversation: &str,
) -> Result<Scope> {
    id(conversation)?;
    let row = tx
        .query_opt(
            "SELECT scope_id FROM conversations WHERE id=$1",
            &[&conversation],
        )
        .await
        .map_err(database)?
        .ok_or_else(denied)?;
    access::scope(tx, caller, row.get(0)).await
}
pub(crate) async fn authorized_message(
    tx: &Transaction<'_>,
    caller: &str,
    message: &str,
) -> Result<(MessageEnvelope, Scope)> {
    id(message)?;
    let row = tx
        .query_opt(
            "SELECT conversation_id FROM messages WHERE id=$1",
            &[&message],
        )
        .await
        .map_err(database)?
        .ok_or_else(denied)?;
    let scope = authorize(tx, caller, row.get(0)).await?;
    // Fetch after the scope lock, so a concurrent hide cannot leak a stale body.
    Ok((fetch(tx, message).await?, scope))
}
async fn snapshot(tx: &Transaction<'_>, message: &str) -> Result<()> {
    tx.execute("INSERT INTO message_revisions SELECT id,revision,payload,hidden,updated_at_ms FROM messages WHERE id=$1", &[&message]).await.map_err(database)?;
    let row=tx.query_one("SELECT c.scope_id,m.conversation_id FROM messages m JOIN conversations c ON c.id=m.conversation_id WHERE m.id=$1", &[&message]).await.map_err(database)?;
    crate::delivery::record(tx, row.get(0), row.get(1), message, "message_changed", None).await?;
    Ok(())
}
pub(crate) struct NewMessage<'a> {
    pub(crate) conversation: &'a str,
    pub(crate) author: &'a str,
    pub(crate) kind: &'a str,
    pub(crate) payload: &'a str,
    pub(crate) reply: &'a str,
}
pub(crate) async fn insert(
    tx: &Transaction<'_>,
    message: NewMessage<'_>,
) -> Result<MessageEnvelope> {
    let row = tx.query_one("UPDATE conversations SET next_position=next_position+1 WHERE id=$1 RETURNING next_position-1", &[&message.conversation]).await.map_err(database)?;
    let position: i64 = row.get(0);
    let new_id = uuid::Uuid::new_v4().to_string();
    tx.execute("INSERT INTO messages(id,conversation_id,author_id,position,kind,payload_version,payload,reply_to) VALUES($1,$2,$3,$4,$5,1,$6::text::jsonb,NULLIF($7,''))",
        &[&new_id,&message.conversation,&message.author,&position,&message.kind,&message.payload,&message.reply]).await.map_err(database)?;
    snapshot(tx, &new_id).await?;
    fetch(tx, &new_id).await
}
pub(crate) fn json(value: impl serde::Serialize) -> Result<String> {
    serde_json::to_string(&value).map_err(|_| invalid("invalid message payload"))
}
fn conflict(revision: u64) -> AccessError {
    AccessError::Conflict(format!("current revision is {revision}"))
}

impl Service {
    pub(crate) fn validate_text(&self, text: &str) -> Result<()> {
        if text.trim().is_empty() || text.len() > self.max_message_bytes || text.contains('\0') {
            return Err(invalid(
                "message must be nonblank UTF-8 text within the configured byte limit, without NUL",
            ));
        }
        Ok(())
    }
    pub(crate) async fn send(
        &self,
        caller_context: crate::Caller,
        request: SendMessage,
        invocation: Option<String>,
    ) -> Result<MessageEnvelope> {
        self.send_with_mentions(caller_context, request, invocation, None)
            .await
    }
    pub(crate) async fn send_with_mentions(
        &self,
        caller_context: crate::Caller,
        request: SendMessage,
        invocation: Option<String>,
        mut mentions: Option<Vec<String>>,
    ) -> Result<MessageEnvelope> {
        if let Some(mentions) = &mut mentions {
            if mentions.len() > self.chat_config.max_mentions as usize {
                return Err(invalid("too many explicit mentions"));
            }
            for principal in mentions.iter() {
                id(principal)?;
            }
            mentions.sort();
            mentions.dedup();
        }
        self.validate_text(&request.text)?;
        id(&request.request_key)?;
        if !request.reply_to.is_empty() {
            id(&request.reply_to)?;
        }
        let (kind, principal_kind, payload) = match invocation.as_deref() {
            Some(invocation_id) => {
                if !invocation_id.is_empty() {
                    id(invocation_id)?;
                }
                (
                    "bot",
                    "bot",
                    json(BotContent {
                        text: request.text.clone(),
                        invocation_id: invocation_id.into(),
                    })?,
                )
            }
            None => (
                "user",
                "human",
                json(TextContent {
                    text: request.text.clone(),
                })?,
            ),
        };
        let fingerprint = if let Some(mentions) = &mentions {
            json((&request, kind, &invocation, mentions))?
        } else {
            json((&request, kind, &invocation))?
        };
        let hash = Sha256::digest(fingerprint.as_bytes()).to_vec();
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let actor = self
            .actor_with(&tx, caller_context)
            .await
            .map_err(access::identity)?;
        if actor.kind != principal_kind {
            return Err(denied());
        }
        let lock_key = format!("{}:{}", actor.user.principal_id, request.request_key);
        tx.execute(
            "SELECT pg_advisory_xact_lock(hashtextextended($1,0))",
            &[&lock_key],
        )
        .await
        .map_err(database)?;
        let scope = authorize(&tx, &actor.user.principal_id, &request.conversation_id).await?;
        if mentions.is_some() && scope.kind != "channel" {
            return Err(invalid("chat composition requires a channel"));
        }
        if let Some(row) = tx.query_opt("SELECT request_hash,message_id FROM message_requests WHERE principal_id=$1 AND request_key=$2", &[&actor.user.principal_id,&request.request_key]).await.map_err(database)? {
            if row.get::<_, Vec<u8>>(0) != hash { return Err(AccessError::Conflict("request key already used with different content".into())); }
            let result = fetch(&tx, row.get(1)).await?;
            self.finish(tx, caller_context).await?;
            return Ok(result);
        }
        let closed: bool = tx
            .query_one(
                "SELECT closed FROM conversations WHERE id=$1",
                &[&request.conversation_id],
            )
            .await
            .map_err(database)?
            .get(0);
        if closed {
            return Err(AccessError::TopicClosed(
                "topic is closed to new replies".into(),
            ));
        }
        if !request.reply_to.is_empty()
            && tx
                .query_opt(
                    "SELECT id FROM messages WHERE id=$1 AND conversation_id=$2",
                    &[&request.reply_to, &request.conversation_id],
                )
                .await
                .map_err(database)?
                .is_none()
        {
            return Err(invalid("reply target unavailable"));
        }
        if let Some(mentions) = &mentions {
            let targets=tx.query("SELECT p.id FROM principals p JOIN memberships m ON m.principal_id=p.id WHERE m.scope_id=$1 AND p.enabled AND p.kind IN ('human','bot') AND p.id=ANY($2) ORDER BY p.id FOR SHARE OF p", &[&scope.id,mentions]).await.map_err(database)?;
            if targets.len() != mentions.len() {
                return Err(invalid("mention target unavailable"));
            }
        }
        let result = insert(
            &tx,
            NewMessage {
                conversation: &request.conversation_id,
                author: &actor.user.principal_id,
                kind,
                payload: &payload,
                reply: &request.reply_to,
            },
        )
        .await?;
        if let Some(mentions) = &mentions {
            tx.execute("INSERT INTO message_mentions(message_id,principal_id) SELECT $1,unnest($2::text[])", &[&result.base.id,mentions]).await.map_err(database)?;
        }
        tx.execute(
            "INSERT INTO message_requests VALUES($1,$2,$3,$4)",
            &[
                &actor.user.principal_id,
                &request.request_key,
                &hash,
                &result.base.id,
            ],
        )
        .await
        .map_err(database)?;
        self.finish(tx, caller_context).await?;
        Ok(result)
    }
    pub(crate) async fn read_message(
        &self,
        caller_context: crate::Caller,
        message: &str,
    ) -> Result<MessageEnvelope> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let actor = self
            .actor_with(&tx, caller_context)
            .await
            .map_err(access::identity)?;
        let (result, _) = authorized_message(&tx, &actor.user.principal_id, message).await?;
        self.finish(tx, caller_context).await?;
        Ok(result)
    }
    pub(crate) async fn change_message(
        &self,
        caller_context: crate::Caller,
        request: EditMessage,
        hide: bool,
    ) -> Result<MessageEnvelope> {
        if !hide {
            self.validate_text(&request.text)?;
        }
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let actor = self
            .actor_with(&tx, caller_context)
            .await
            .map_err(access::identity)?;
        let (message, scope) =
            authorized_message(&tx, &actor.user.principal_id, &request.message_id).await?;
        let author = message.base.author_id == actor.user.principal_id;
        if !matches!(message.kind.as_str(), "user" | "bot")
            || !(author || hide && ["owner", "moderator"].contains(&scope.role.as_str()))
        {
            return Err(denied());
        }
        if message.base.revision != request.expected_revision || message.base.hidden {
            return Err(conflict(message.base.revision));
        }
        let payload = if hide {
            None
        } else {
            Some(match message.clone().decode() {
                Message::User(_) => json(TextContent { text: request.text })?,
                Message::Bot(bot) => json(BotContent {
                    text: request.text,
                    invocation_id: bot.content.invocation_id,
                })?,
                _ => return Err(invalid("unsupported message extension")),
            })
        };
        tx.execute("UPDATE messages SET revision=revision+1,payload=$2::text::jsonb,hidden=$3,updated_at_ms=(extract(epoch FROM clock_timestamp())*1000)::bigint WHERE id=$1", &[&request.message_id,&payload,&hide]).await.map_err(database)?;
        snapshot(&tx, &request.message_id).await?;
        if hide {
            let payload = json(SystemEvent::MessageHidden {
                message_id: request.message_id.clone(),
                actor_id: actor.user.principal_id,
            })?;
            insert(
                &tx,
                NewMessage {
                    conversation: &message.base.conversation_id,
                    author: SYSTEM,
                    kind: "system",
                    payload: &payload,
                    reply: "",
                },
            )
            .await?;
        }
        let result = fetch(&tx, &request.message_id).await?;
        self.finish(tx, caller_context).await?;
        Ok(result)
    }
    pub(crate) async fn message_window(
        &self,
        caller: crate::Caller,
        query: MessageWindowQuery,
        transport_cap: u32,
    ) -> Result<MessageWindow> {
        let anchor = i64::try_from(query.anchor).map_err(|_| invalid("invalid position"))?;
        let (comparison, order) = match query.direction.as_str() {
            "latest" if anchor == 0 => (">", "DESC"),
            "before" => ("<", "DESC"),
            "after" => (">", "ASC"),
            _ => return Err(invalid("invalid message window direction or anchor")),
        };
        let limit = i64::from(self.max_page_size.min(transport_cap).min(20));
        if limit == 0 {
            return Err(invalid("message windows unavailable"));
        }
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let actor = self
            .actor_with(&tx, caller)
            .await
            .map_err(access::identity)?;
        authorize(&tx, &actor.user.principal_id, &query.conversation_id).await?;
        let mut items: Vec<_> = tx.query(
            &format!("SELECT {COLUMNS} FROM messages WHERE conversation_id=$1 AND position{comparison}$2 ORDER BY position {order} LIMIT $3"),
            &[&query.conversation_id, &anchor, &limit],
        ).await.map_err(database)?.iter().map(envelope).collect();
        if order == "DESC" {
            items.reverse();
        }
        let (has_older, has_newer) = if let (Some(first), Some(last)) =
            (items.first(), items.last())
        {
            let first = first.base.position as i64;
            let last = last.base.position as i64;
            let row = tx.query_one("SELECT EXISTS(SELECT 1 FROM messages WHERE conversation_id=$1 AND position<$2), EXISTS(SELECT 1 FROM messages WHERE conversation_id=$1 AND position>$3)", &[&query.conversation_id, &first, &last]).await.map_err(database)?;
            (row.get(0), row.get(1))
        } else {
            (false, false)
        };
        self.finish(tx, caller).await?;
        Ok(MessageWindow {
            items,
            has_older,
            has_newer,
        })
    }
    pub(crate) async fn message_page(
        &self,
        caller_context: crate::Caller,
        query: MessageQuery,
        history: bool,
    ) -> Result<MessagePage> {
        let fetch_limit = access::page_limit(query.limit, self.max_page_size)?;
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let actor = self
            .actor_with(&tx, caller_context)
            .await
            .map_err(access::identity)?;
        let current = if history {
            let (message, _) =
                authorized_message(&tx, &actor.user.principal_id, &query.conversation_id).await?;
            if message.base.hidden {
                return Err(denied());
            }
            Some(message)
        } else {
            authorize(&tx, &actor.user.principal_id, &query.conversation_id).await?;
            None
        };
        let filter = format!("messages:{history}:{}", query.conversation_id);
        let after = cursor::decode(
            &self.cursor_key,
            &query.cursor,
            &actor.user.principal_id,
            &filter,
            query.limit,
        )?;
        let after: i64 = if after.is_empty() {
            0
        } else {
            after
                .parse()
                .map_err(|_| AccessError::InvalidCursor("restart pagination".into()))?
        };
        let mut items = if let Some(current) = current {
            tx.query("SELECT revision,payload::text,hidden,updated_at_ms FROM message_revisions WHERE message_id=$1 AND revision>$2 ORDER BY revision LIMIT $3", &[&query.conversation_id,&after,&fetch_limit]).await.map_err(database)?.iter().map(|row| {
                let mut message = current.clone();
                message.base.revision = row.get::<_, i64>(0) as u64;
                message.payload_json = row.get::<_, Option<String>>(1).unwrap_or_default();
                message.base.hidden = row.get(2);
                message.base.updated_at_ms = row.get::<_, i64>(3) as u64;
                message.sanitized()
            }).collect::<Vec<_>>()
        } else {
            tx.query(&format!("SELECT {COLUMNS} FROM messages WHERE conversation_id=$1 AND position>$2 ORDER BY position LIMIT $3"), &[&query.conversation_id,&after,&fetch_limit]).await.map_err(database)?.iter().map(envelope).collect()
        };
        let more = items.len() > query.limit as usize;
        items.truncate(query.limit as usize);
        let next_cursor = if more {
            let last = &items.last().expect("nonempty page").base;
            cursor::encode(
                &self.cursor_key,
                &actor.user.principal_id,
                &filter,
                &if history {
                    last.revision
                } else {
                    last.position
                }
                .to_string(),
                query.limit,
            )?
        } else {
            String::new()
        };
        self.finish(tx, caller_context).await?;
        Ok(MessagePage { items, next_cursor })
    }
}

pub(crate) async fn unread_counts(
    tx: &Transaction<'_>,
    principal: &str,
    channel: &str,
    read: i64,
    cap: i64,
) -> Result<(i64, i64)> {
    let counts=tx.query_one("SELECT (SELECT count(*) FROM (SELECT 1 FROM messages WHERE conversation_id=$1 AND position>$3 AND NOT hidden AND kind IN ('user','bot') AND author_id<>$2 LIMIT $4) unread), (SELECT count(*) FROM (SELECT 1 FROM messages m JOIN message_mentions n ON n.message_id=m.id WHERE m.conversation_id=$1 AND m.position>$3 AND NOT m.hidden AND m.kind IN ('user','bot') AND m.author_id<>$2 AND n.principal_id=$2 LIMIT $4) mentioned)", &[&channel,&principal,&read,&(cap+1)]).await.map_err(database)?;
    Ok((counts.get(0), counts.get(1)))
}
