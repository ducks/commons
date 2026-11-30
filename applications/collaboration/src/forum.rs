use crate::{
    Service,
    access::{self, database, denied, invalid},
    cursor, delivery, messages,
};
use commons_collaboration_api::{
    AccessError, Conversation, ForumTopic, ForumTopicPage, ForumTopicQuery, OpenTopic, OpenedTopic,
    Scope, SystemEvent, TextContent,
};
use sha2::{Digest, Sha256};
use tokio_postgres::Transaction;

type Result<T> = std::result::Result<T, AccessError>;
pub(crate) enum TopicChange {
    State(bool),
    Title(String),
}

async fn topic(tx: &Transaction<'_>, scope: &Scope, id: &str) -> Result<ForumTopic> {
    let row=tx.query_opt("SELECT title,closed,topic_revision,next_position-1,COALESCE((SELECT id FROM messages WHERE conversation_id=$1 ORDER BY position LIMIT 1),'') FROM conversations WHERE id=$1 AND scope_id=$2 AND kind='topic'", &[&id,&scope.id]).await.map_err(database)?.ok_or_else(denied)?;
    Ok(ForumTopic {
        conversation: Conversation {
            id: id.into(),
            kind: "topic".into(),
            scope_id: scope.id.clone(),
            title: row.get(0),
            role: scope.role.clone(),
        },
        closed: row.get(1),
        revision: row.get::<_, i64>(2) as u64,
        last_position: row.get::<_, i64>(3) as u64,
        first_message_id: row.get(4),
    })
}

impl Service {
    pub(crate) async fn open_forum_topic(
        &self,
        caller_context: crate::Caller,
        request: OpenTopic,
    ) -> Result<OpenedTopic> {
        let title = access::title(&request.title)?;
        self.validate_text(&request.text)?;
        access::id(&request.request_key)?;
        let hash = Sha256::digest(
            messages::json((
                "open-topic-v1",
                &request.space_id,
                title,
                &request.text,
                &request.request_key,
            ))?
            .as_bytes(),
        )
        .to_vec();
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let actor = self
            .current_with(&tx, caller_context)
            .await
            .map_err(access::identity)?;
        let lock_key = format!("{}:{}", actor.principal_id, request.request_key);
        tx.execute(
            "SELECT pg_advisory_xact_lock(hashtextextended($1,0))",
            &[&lock_key],
        )
        .await
        .map_err(database)?;
        let scope = access::scope(&tx, &actor.principal_id, &request.space_id).await?;
        if scope.kind != "space" {
            return Err(invalid("topic creation requires a forum space"));
        }
        if let Some(row)=tx.query_opt("SELECT request_hash,message_id FROM message_requests WHERE principal_id=$1 AND request_key=$2", &[&actor.principal_id,&request.request_key]).await.map_err(database)? {
            if row.get::<_,Vec<u8>>(0)!=hash {return Err(AccessError::Conflict("request key already used with different content".into()));}
            let opening=messages::fetch(&tx,row.get(1)).await?;
            let topic=topic(&tx,&scope,&opening.base.conversation_id).await?;
            self.finish(tx, caller_context).await?;
            return Ok(OpenedTopic {topic,opening});
        }
        let id = uuid::Uuid::new_v4().to_string();
        tx.execute("INSERT INTO conversations(id,kind,scope_id,scope_kind,title) VALUES($1,'topic',$2,'space',$3)", &[&id,&scope.id,&title]).await.map_err(database)?;
        delivery::record(&tx, &scope.id, &id, "", "conversation_changed", None).await?;
        let payload = messages::json(TextContent { text: request.text })?;
        let opening = messages::insert(
            &tx,
            messages::NewMessage {
                conversation: &id,
                author: &actor.principal_id,
                kind: "user",
                payload: &payload,
                reply: "",
            },
        )
        .await?;
        tx.execute(
            "INSERT INTO message_requests VALUES($1,$2,$3,$4)",
            &[
                &actor.principal_id,
                &request.request_key,
                &hash,
                &opening.base.id,
            ],
        )
        .await
        .map_err(database)?;
        let topic = topic(&tx, &scope, &id).await?;
        self.finish(tx, caller_context).await?;
        Ok(OpenedTopic { topic, opening })
    }
    pub(crate) async fn forum_topic(
        &self,
        caller_context: crate::Caller,
        id: &str,
    ) -> Result<ForumTopic> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let actor = self
            .actor_with(&tx, caller_context)
            .await
            .map_err(access::identity)?;
        let scope = messages::authorize(&tx, &actor.user.principal_id, id).await?;
        let result = topic(&tx, &scope, id).await?;
        self.finish(tx, caller_context).await?;
        Ok(result)
    }
    pub(crate) async fn forum_topics(
        &self,
        caller_context: crate::Caller,
        query: ForumTopicQuery,
    ) -> Result<ForumTopicPage> {
        let fetch = access::page_limit(query.limit, self.max_page_size)?;
        if !["", "open", "closed"].contains(&query.state.as_str()) {
            return Err(invalid("invalid topic state filter"));
        }
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let actor = self
            .actor_with(&tx, caller_context)
            .await
            .map_err(access::identity)?;
        let scope = access::scope(&tx, &actor.user.principal_id, &query.space_id).await?;
        if scope.kind != "space" {
            return Err(denied());
        }
        let filter = format!("forum:{}:{}", query.space_id, query.state);
        let after = cursor::decode(
            &self.cursor_key,
            &query.cursor,
            &actor.user.principal_id,
            &filter,
            query.limit,
        )?;
        let rows=tx.query("SELECT id FROM conversations WHERE kind='topic' AND scope_id=$1 AND id>$2 AND ($3='' OR ($3='closed' AND closed) OR ($3='open' AND NOT closed)) ORDER BY id LIMIT $4", &[&scope.id,&after,&query.state,&fetch]).await.map_err(database)?;
        let more = rows.len() > query.limit as usize;
        let mut items = Vec::new();
        for row in rows.iter().take(query.limit as usize) {
            items.push(topic(&tx, &scope, row.get(0)).await?);
        }
        let next_cursor = if more {
            cursor::encode(
                &self.cursor_key,
                &actor.user.principal_id,
                &filter,
                &items.last().ok_or_else(denied)?.conversation.id,
                query.limit,
            )?
        } else {
            String::new()
        };
        self.finish(tx, caller_context).await?;
        Ok(ForumTopicPage { items, next_cursor })
    }
    pub(crate) async fn change_topic(
        &self,
        caller_context: crate::Caller,
        id: &str,
        expected_revision: u64,
        change: TopicChange,
    ) -> Result<ForumTopic> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let actor = self
            .current_with(&tx, caller_context)
            .await
            .map_err(access::identity)?;
        let scope = messages::authorize(&tx, &actor.principal_id, id).await?;
        if !["owner", "moderator"].contains(&scope.role.as_str()) {
            return Err(denied());
        }
        let current = topic(&tx, &scope, id).await?;
        if current.revision != expected_revision {
            return Err(AccessError::Conflict(format!(
                "current topic revision is {}",
                current.revision
            )));
        }
        let event = match change {
            TopicChange::State(closed) => {
                if current.closed == closed {
                    self.finish(tx, caller_context).await?;
                    return Ok(current);
                }
                tx.execute("UPDATE conversations SET closed=$2,topic_revision=topic_revision+1 WHERE id=$1", &[&id,&closed]).await.map_err(database)?;
                SystemEvent::TopicStateChanged {
                    topic_id: id.into(),
                    actor_id: actor.principal_id,
                    closed,
                }
            }
            TopicChange::Title(title) => {
                let title = access::title(&title)?;
                if title == current.conversation.title {
                    self.finish(tx, caller_context).await?;
                    return Ok(current);
                }
                tx.execute(
                    "UPDATE conversations SET title=$2,topic_revision=topic_revision+1 WHERE id=$1",
                    &[&id, &title],
                )
                .await
                .map_err(database)?;
                SystemEvent::TopicRenamed {
                    topic_id: id.into(),
                    actor_id: actor.principal_id,
                    title: title.into(),
                }
            }
        };
        let payload = messages::json(event)?;
        messages::insert(
            &tx,
            messages::NewMessage {
                conversation: id,
                author: messages::SYSTEM,
                kind: "system",
                payload: &payload,
                reply: "",
            },
        )
        .await?;
        delivery::record(&tx, &scope.id, id, "", "conversation_changed", None).await?;
        let result = topic(&tx, &scope, id).await?;
        self.finish(tx, caller_context).await?;
        Ok(result)
    }
}
