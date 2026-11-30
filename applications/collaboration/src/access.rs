use crate::{Service, cursor};
use commons_collaboration_api::{
    AccessError, Conversation, ConversationPage, ConversationQuery, Scope, ScopePage,
};
use tokio_postgres::{Row, Transaction};

type Result<T> = std::result::Result<T, AccessError>;

pub(crate) fn denied() -> AccessError {
    AccessError::AccessDenied("resource unavailable".into())
}
pub(crate) fn invalid(message: &str) -> AccessError {
    AccessError::InvalidInput(message.into())
}
pub(crate) fn database(error: tokio_postgres::Error) -> AccessError {
    eprintln!("conversation database operation failed: {error}");
    AccessError::Unavailable("operation unavailable".into())
}
pub(crate) fn identity(error: zbus::fdo::Error) -> AccessError {
    match error {
        zbus::fdo::Error::AccessDenied(_) => denied(),
        _ => AccessError::Unavailable("identity unavailable".into()),
    }
}
pub(crate) fn title(value: &str) -> Result<&str> {
    let value = value.trim();
    if value.is_empty() || value.len() > 200 || value.chars().any(char::is_control) {
        return Err(invalid(
            "title must contain 1-200 UTF-8 bytes without control characters",
        ));
    }
    Ok(value)
}
pub(crate) fn id(value: &str) -> Result<()> {
    if uuid::Uuid::parse_str(value).is_err() {
        return Err(invalid("invalid identifier"));
    }
    Ok(())
}
pub(crate) fn page_limit(limit: u32, maximum: u32) -> Result<i64> {
    if !(1..=maximum).contains(&limit) {
        return Err(invalid("page size exceeds configured bounds"));
    }
    Ok(i64::from(limit) + 1)
}
fn conversation(row: Row) -> Conversation {
    Conversation {
        id: row.get(0),
        kind: row.get(1),
        scope_id: row.get(2),
        title: row.get(3),
        role: row.get(4),
    }
}
pub(crate) async fn scope(tx: &Transaction<'_>, caller: &str, scope_id: &str) -> Result<Scope> {
    id(scope_id)?;
    let row = tx
        .query_opt(
            "SELECT id,kind,title FROM access_scopes WHERE id=$1 FOR UPDATE",
            &[&scope_id],
        )
        .await
        .map_err(database)?
        .ok_or_else(denied)?;
    // Read membership in a fresh statement after any lock wait. A join in the
    // locking query could retain a membership snapshot from before revocation.
    let membership = tx
        .query_opt(
            "SELECT role FROM memberships WHERE scope_id=$1 AND principal_id=$2",
            &[&scope_id, &caller],
        )
        .await
        .map_err(database)?
        .ok_or_else(denied)?;
    Ok(Scope {
        id: row.get(0),
        kind: row.get(1),
        title: row.get(2),
        role: membership.get(0),
    })
}

impl Service {
    pub(crate) async fn new_scope(
        &self,
        caller_context: crate::Caller,
        kind: &str,
        name: &str,
    ) -> Result<Scope> {
        let name = title(name)?;
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let caller = self
            .current_with(&tx, caller_context)
            .await
            .map_err(identity)?;
        let new_id = uuid::Uuid::new_v4().to_string();
        tx.execute(
            "INSERT INTO access_scopes(id,kind,title) VALUES($1,$2,$3)",
            &[&new_id, &kind, &name],
        )
        .await
        .map_err(database)?;
        tx.execute(
            "INSERT INTO memberships(scope_id,principal_id,role) VALUES($1,$2,'owner')",
            &[&new_id, &caller.principal_id],
        )
        .await
        .map_err(database)?;
        if kind == "channel" {
            tx.execute("INSERT INTO conversations(id,kind,scope_id,scope_kind,title) VALUES($1,'channel',$1,'channel',$2)",
                &[&new_id, &name]).await.map_err(database)?;
        }
        crate::delivery::record(&tx, &new_id, "", "", "scope_changed", None).await?;
        self.finish(tx, caller_context).await?;
        Ok(Scope {
            id: new_id,
            kind: kind.into(),
            title: name.into(),
            role: "owner".into(),
        })
    }

    pub(crate) async fn new_topic(
        &self,
        caller_context: crate::Caller,
        space_id: &str,
        name: &str,
    ) -> Result<Conversation> {
        let name = title(name)?;
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let caller = self
            .current_with(&tx, caller_context)
            .await
            .map_err(identity)?;
        let parent = scope(&tx, &caller.principal_id, space_id).await?;
        if parent.kind != "space" {
            return Err(denied());
        }
        let new_id = uuid::Uuid::new_v4().to_string();
        tx.execute("INSERT INTO conversations(id,kind,scope_id,scope_kind,title) VALUES($1,'topic',$2,'space',$3)",
            &[&new_id, &space_id, &name]).await.map_err(database)?;
        crate::delivery::record(&tx, space_id, &new_id, "", "conversation_changed", None).await?;
        self.finish(tx, caller_context).await?;
        Ok(Conversation {
            id: new_id,
            kind: "topic".into(),
            scope_id: space_id.into(),
            title: name.into(),
            role: parent.role,
        })
    }

    pub(crate) async fn read_space(
        &self,
        caller_context: crate::Caller,
        scope_id: &str,
    ) -> Result<Scope> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let caller = self
            .current_with(&tx, caller_context)
            .await
            .map_err(identity)?;
        let result = scope(&tx, &caller.principal_id, scope_id).await?;
        if result.kind != "space" {
            return Err(denied());
        }
        self.finish(tx, caller_context).await?;
        Ok(result)
    }

    pub(crate) async fn read_conversation(
        &self,
        caller_context: crate::Caller,
        conversation_id: &str,
    ) -> Result<Conversation> {
        id(conversation_id)?;
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let caller = self
            .current_with(&tx, caller_context)
            .await
            .map_err(identity)?;
        let row = tx
            .query_opt(
                "SELECT id,kind,scope_id,title FROM conversations WHERE id=$1",
                &[&conversation_id],
            )
            .await
            .map_err(database)?
            .ok_or_else(denied)?;
        let parent = scope(&tx, &caller.principal_id, row.get::<_, &str>(2)).await?;
        self.finish(tx, caller_context).await?;
        Ok(Conversation {
            id: row.get(0),
            kind: row.get(1),
            scope_id: row.get(2),
            title: row.get(3),
            role: parent.role,
        })
    }

    pub(crate) async fn change_member(
        &self,
        caller_context: crate::Caller,
        scope_id: &str,
        target: &str,
        role: &str,
    ) -> Result<()> {
        id(target)?;
        if !["moderator", "member", "none"].contains(&role) {
            return Err(invalid("invalid membership role"));
        }
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let caller = self
            .current_with(&tx, caller_context)
            .await
            .map_err(identity)?;
        let parent = scope(&tx, &caller.principal_id, scope_id).await?;
        if !["owner", "moderator"].contains(&parent.role.as_str()) {
            return Err(denied());
        }
        let previous = tx
            .query_opt(
                "SELECT role FROM memberships WHERE scope_id=$1 AND principal_id=$2",
                &[&scope_id, &target],
            )
            .await
            .map_err(database)?
            .map(|row| row.get::<_, String>(0));
        if previous.as_deref() == Some("owner")
            || (parent.role == "moderator"
                && (role == "moderator" || previous.as_deref() == Some("moderator")))
        {
            return Err(denied());
        }
        if role == "none" {
            tx.execute(
                "DELETE FROM memberships WHERE scope_id=$1 AND principal_id=$2",
                &[&scope_id, &target],
            )
            .await
            .map_err(database)?;
        } else {
            if tx
                .query_opt(
                    "SELECT kind FROM principals WHERE id=$1 AND enabled AND kind IN ('human','bot') AND (kind='human' OR $2='member') FOR SHARE",
                    &[&target, &role],
                )
                .await
                .map_err(database)?
                .is_none()
            {
                return Err(invalid("target principal unavailable"));
            }
            tx.execute(
                "INSERT INTO memberships(scope_id,principal_id,role) VALUES($1,$2,$3)
                 ON CONFLICT(scope_id,principal_id) DO UPDATE SET role=excluded.role",
                &[&scope_id, &target, &role],
            )
            .await
            .map_err(database)?;
        }
        if previous.as_deref() != if role == "none" { None } else { Some(role) } {
            crate::delivery::record(
                &tx,
                scope_id,
                "",
                "",
                if role == "none" {
                    "access_lost"
                } else {
                    "scope_changed"
                },
                Some(target),
            )
            .await?;
        }
        self.finish(tx, caller_context).await?;
        if role == "none" {
            self.activity
                .lock()
                .await
                .retain(|(scope, principal, _), _| scope != scope_id || principal != target);
        }
        Ok(())
    }

    pub(crate) async fn spaces(
        &self,
        caller_context: crate::Caller,
        token: &str,
        limit: u32,
    ) -> Result<ScopePage> {
        let fetch = page_limit(limit, self.max_page_size)?;
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let caller = self
            .current_with(&tx, caller_context)
            .await
            .map_err(identity)?;
        let after = cursor::decode(
            &self.cursor_key,
            token,
            &caller.principal_id,
            "spaces",
            limit,
        )?;
        let rows = tx.query(
            "SELECT s.id,s.kind,s.title,m.role FROM access_scopes s JOIN memberships m ON m.scope_id=s.id
             WHERE s.kind='space' AND m.principal_id=$1 AND s.id>$2 ORDER BY s.id LIMIT $3",
            &[&caller.principal_id, &after, &fetch],
        ).await.map_err(database)?;
        let more = rows.len() > limit as usize;
        let items: Vec<_> = rows
            .into_iter()
            .take(limit as usize)
            .map(|row| Scope {
                id: row.get(0),
                kind: row.get(1),
                title: row.get(2),
                role: row.get(3),
            })
            .collect();
        let next_cursor = if more {
            cursor::encode(
                &self.cursor_key,
                &caller.principal_id,
                "spaces",
                &items.last().expect("nonempty page").id,
                limit,
            )?
        } else {
            String::new()
        };
        self.finish(tx, caller_context).await?;
        Ok(ScopePage { items, next_cursor })
    }

    pub(crate) async fn conversations(
        &self,
        caller_context: crate::Caller,
        query: ConversationQuery,
    ) -> Result<ConversationPage> {
        let fetch = page_limit(query.limit, self.max_page_size)?;
        if !["", "channel", "topic"].contains(&query.kind.as_str())
            || (!query.space_id.is_empty() && query.kind == "channel")
        {
            return Err(invalid("invalid conversation filter"));
        }
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let caller = self
            .current_with(&tx, caller_context)
            .await
            .map_err(identity)?;
        if !query.space_id.is_empty() {
            let parent = scope(&tx, &caller.principal_id, &query.space_id).await?;
            if parent.kind != "space" {
                return Err(denied());
            }
        }
        let filter = format!("conversations:{}:{}", query.kind, query.space_id);
        let after = cursor::decode(
            &self.cursor_key,
            &query.cursor,
            &caller.principal_id,
            &filter,
            query.limit,
        )?;
        let rows = tx.query(
            "SELECT c.id,c.kind,c.scope_id,c.title,m.role FROM conversations c JOIN memberships m ON m.scope_id=c.scope_id
             WHERE m.principal_id=$1 AND c.id>$2 AND ($3='' OR c.kind=$3) AND ($4='' OR c.scope_id=$4)
             ORDER BY c.id LIMIT $5",
            &[&caller.principal_id, &after, &query.kind, &query.space_id, &fetch],
        ).await.map_err(database)?;
        let more = rows.len() > query.limit as usize;
        let items: Vec<_> = rows
            .into_iter()
            .take(query.limit as usize)
            .map(conversation)
            .collect();
        let next_cursor = if more {
            cursor::encode(
                &self.cursor_key,
                &caller.principal_id,
                &filter,
                &items.last().expect("nonempty page").id,
                query.limit,
            )?
        } else {
            String::new()
        };
        self.finish(tx, caller_context).await?;
        Ok(ConversationPage { items, next_cursor })
    }
}
