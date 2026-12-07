use crate::{Service, access};
use commons_collaboration_api::{
    AccessError, RemoteMember, RemoteMemberPage, SessionInfo, SessionPage,
};

fn identifier(value: &str) -> Result<String, AccessError> {
    uuid::Uuid::parse_str(value)
        .map(|id| id.to_string())
        .map_err(|_| access::invalid("invalid identifier"))
}

fn boundary(after: &str) -> Result<String, AccessError> {
    if after.is_empty() {
        Ok(String::new())
    } else {
        identifier(after)
    }
}

impl Service {
    pub(crate) async fn remote_members(
        &self,
        after: &str,
        limit: u32,
    ) -> Result<RemoteMemberPage, AccessError> {
        let after = boundary(after)?;
        let fetch = access::page_limit(limit, self.max_page_size)?;
        let client = self.client.lock().await;
        let rows = client.query(
            "SELECT p.id,COALESCE(s.display_name,'Member'),p.enabled FROM principals p LEFT JOIN user_settings s ON s.principal_id=p.id WHERE p.identity_mode='remote' AND p.id>$1 ORDER BY p.id LIMIT $2",
            &[&after, &fetch],
        ).await.map_err(access::database)?;
        let more = rows.len() > limit as usize;
        let items: Vec<_> = rows
            .into_iter()
            .take(limit as usize)
            .map(|row| RemoteMember {
                principal_id: row.get(0),
                display_name: row.get(1),
                enabled: row.get(2),
            })
            .collect();
        let next_after = if more {
            items
                .last()
                .expect("positive page limit")
                .principal_id
                .clone()
        } else {
            String::new()
        };
        Ok(RemoteMemberPage { items, next_after })
    }

    pub(crate) async fn device_sessions(
        &self,
        principal_id: &str,
        after: &str,
        limit: u32,
    ) -> Result<SessionPage, AccessError> {
        let principal_id = identifier(principal_id)?;
        let after = boundary(after)?;
        let fetch = access::page_limit(limit, self.max_page_size)?;
        let client = self.client.lock().await;
        if client
            .query_opt(
                "SELECT id FROM principals WHERE id=$1 AND identity_mode='remote'",
                &[&principal_id],
            )
            .await
            .map_err(access::database)?
            .is_none()
        {
            return Err(access::invalid("remote member not found"));
        }
        let rows = client.query(
            "SELECT s.id,s.device_label,(extract(epoch FROM s.expires_at)*1000)::bigint,s.revoked,s.expires_at<=statement_timestamp(),p.enabled FROM remote_sessions s JOIN principals p ON p.id=s.principal_id WHERE s.principal_id=$1 AND s.id>$2 ORDER BY s.id LIMIT $3",
            &[&principal_id, &after, &fetch],
        ).await.map_err(access::database)?;
        let more = rows.len() > limit as usize;
        let items: Vec<_> = rows
            .into_iter()
            .take(limit as usize)
            .map(|row| {
                let revoked: bool = row.get(3);
                let expired: bool = row.get(4);
                let enabled: bool = row.get(5);
                SessionInfo {
                    session_id: row.get(0),
                    device_label: row.get(1),
                    expires_at_ms: row.get::<_, i64>(2) as u64,
                    revoked,
                    expired,
                    active: enabled && !revoked && !expired,
                }
            })
            .collect();
        let next_after = if more {
            items
                .last()
                .expect("positive page limit")
                .session_id
                .clone()
        } else {
            String::new()
        };
        Ok(SessionPage { items, next_after })
    }
}
