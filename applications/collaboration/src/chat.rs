use crate::{
    Service,
    access::{self, database, denied, invalid},
    cursor, messages,
};
use commons_collaboration_api::{
    AccessError, ActivityPage, ChannelActivity, ChatSummary, ChatSummaryPage, Conversation,
};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, AccessError>;

#[derive(Debug, Clone, clap::Args)]
pub struct ChatConfig {
    #[arg(long, default_value_t=20, value_parser=clap::value_parser!(u32).range(0..=100))]
    pub max_mentions: u32,
    #[arg(long, default_value_t=1000, value_parser=clap::value_parser!(u32).range(1..=1000000))]
    pub max_summary_count: u32,
    #[arg(long, default_value_t=10000, value_parser=clap::value_parser!(u32).range(1..=100000))]
    pub max_activity_entries: u32,
    #[arg(long, default_value_t=60, value_parser=clap::value_parser!(u32).range(1..=3600))]
    pub presence_ttl_seconds: u32,
    #[arg(long, default_value_t=5, value_parser=clap::value_parser!(u32).range(1..=60))]
    pub typing_ttl_seconds: u32,
    #[arg(long)]
    pub disable_activity: bool,
}
impl ChatConfig {
    pub(crate) fn validate(&self) -> std::result::Result<(), &'static str> {
        if self.max_mentions > 100
            || !(1..=1_000_000).contains(&self.max_summary_count)
            || !(1..=100_000).contains(&self.max_activity_entries)
            || !(1..=3600).contains(&self.presence_ttl_seconds)
            || !(1..=60).contains(&self.typing_ttl_seconds)
            || self.typing_ttl_seconds > self.presence_ttl_seconds
        {
            return Err("invalid chat limits or typing TTL greater than presence TTL");
        }
        Ok(())
    }
}
pub(crate) struct Lease {
    until: Instant,
    typing_until: Option<Instant>,
}
pub(crate) type Activity = BTreeMap<(String, String, crate::Caller), Lease>;
pub(crate) enum Update {
    Presence(bool),
    Typing(bool),
}

impl Service {
    pub(crate) async fn summaries(
        &self,
        caller_context: crate::Caller,
        token: &str,
        limit: u32,
    ) -> Result<ChatSummaryPage> {
        let fetch = access::page_limit(limit, self.max_page_size)?;
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let actor = self
            .actor_with(&tx, caller_context)
            .await
            .map_err(access::identity)?;
        let principal = &actor.user.principal_id;
        let after = cursor::decode(&self.cursor_key, token, principal, "chat", limit)?;
        let rows=tx.query("SELECT c.id FROM conversations c JOIN memberships m ON m.scope_id=c.scope_id WHERE c.kind='channel' AND m.principal_id=$1 AND c.id>$2 ORDER BY c.id LIMIT $3", &[&principal,&after,&fetch]).await.map_err(database)?;
        let more = rows.len() > limit as usize;
        let mut items = Vec::new();
        let mut last = String::new();
        let cap = i64::from(self.chat_config.max_summary_count);
        for row in rows.iter().take(limit as usize) {
            let channel: &str = row.get(0);
            last = channel.into();
            let scope = match access::scope(&tx, principal, channel).await {
                Ok(scope) => scope,
                Err(AccessError::AccessDenied(_)) => continue,
                Err(error) => return Err(error),
            };
            let row=tx.query_one("SELECT next_position-1,COALESCE((SELECT position FROM read_positions WHERE principal_id=$2 AND conversation_id=$1),0) FROM conversations WHERE id=$1", &[&channel,&principal]).await.map_err(database)?;
            let head: i64 = row.get(0);
            let read: i64 = row.get(1);
            let (unread, mentions) =
                messages::unread_counts(&tx, principal, channel, read, cap).await?;
            items.push(ChatSummary {
                channel: Conversation {
                    id: channel.into(),
                    kind: "channel".into(),
                    scope_id: scope.id,
                    title: scope.title,
                    role: scope.role,
                },
                last_position: head as u64,
                read_position: read as u64,
                unread_count: unread.min(cap) as u32,
                unread_capped: unread > cap,
                mention_count: mentions.min(cap) as u32,
                mentions_capped: mentions > cap,
            });
        }
        let next_cursor = if more {
            cursor::encode(&self.cursor_key, principal, "chat", &last, limit)?
        } else {
            String::new()
        };
        self.finish(tx, caller_context).await?;
        Ok(ChatSummaryPage { items, next_cursor })
    }
    pub(crate) async fn mentions(
        &self,
        caller_context: crate::Caller,
        message: &str,
    ) -> Result<Vec<String>> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let actor = self
            .actor_with(&tx, caller_context)
            .await
            .map_err(access::identity)?;
        let (message, _) =
            messages::authorized_message(&tx, &actor.user.principal_id, message).await?;
        let result = if message.base.hidden {
            Vec::new()
        } else {
            tx.query("SELECT principal_id FROM message_mentions WHERE message_id=$1 ORDER BY principal_id LIMIT 100", &[&message.base.id]).await.map_err(database)?.iter().map(|row|row.get(0)).collect()
        };
        self.finish(tx, caller_context).await?;
        Ok(result)
    }
    pub(crate) async fn update_activity(
        &self,
        caller_context: crate::Caller,
        channel: &str,
        update: Update,
    ) -> Result<()> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let actor = self
            .actor_with(&tx, caller_context)
            .await
            .map_err(access::identity)?;
        let scope = messages::authorize(&tx, &actor.user.principal_id, channel).await?;
        if scope.kind != "channel" {
            return Err(invalid("activity requires a channel"));
        }
        if self.chat_config.disable_activity {
            return Err(AccessError::Unavailable("channel activity disabled".into()));
        }
        self.finish(tx, caller_context).await?;
        let mut activity = self.activity.lock().await;
        let now = Instant::now();
        activity.retain(|_, lease| lease.until > now);
        let key = (channel.to_string(), actor.user.principal_id, caller_context);
        match update {
            Update::Presence(false) => {
                activity.remove(&key);
            }
            Update::Typing(false) => {
                if let Some(lease) = activity.get_mut(&key) {
                    lease.typing_until = None;
                }
            }
            Update::Presence(true) | Update::Typing(true) => {
                if !activity.contains_key(&key)
                    && activity.len() >= self.chat_config.max_activity_entries as usize
                {
                    return Err(AccessError::CapacityExceeded(
                        "activity capacity reached; retry after leases expire".into(),
                    ));
                }
                let lease = activity.entry(key).or_insert(Lease {
                    until: now,
                    typing_until: None,
                });
                lease.until =
                    now + Duration::from_secs(u64::from(self.chat_config.presence_ttl_seconds));
                if matches!(update, Update::Typing(true)) {
                    lease.typing_until = Some(
                        now + Duration::from_secs(u64::from(self.chat_config.typing_ttl_seconds)),
                    );
                }
            }
        }
        Ok(())
    }
    pub(crate) async fn channel_activity(
        &self,
        caller_context: crate::Caller,
        channel: &str,
        token: &str,
        limit: u32,
    ) -> Result<ActivityPage> {
        access::page_limit(limit, self.max_page_size)?;
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let actor = self
            .actor_with(&tx, caller_context)
            .await
            .map_err(access::identity)?;
        let scope = messages::authorize(&tx, &actor.user.principal_id, channel).await?;
        if scope.kind != "channel" {
            return Err(invalid("activity requires a channel"));
        }
        if self.chat_config.disable_activity {
            return Err(AccessError::Unavailable("channel activity disabled".into()));
        }
        let filter = format!("activity:{channel}");
        let after = cursor::decode(
            &self.cursor_key,
            token,
            &actor.user.principal_id,
            &filter,
            limit,
        )?;
        let mut activity = self.activity.lock().await;
        activity.retain(|_, lease| lease.until > Instant::now());
        let mut aggregated: BTreeMap<String, ChannelActivity> = BTreeMap::new();
        let mut stale = Vec::new();
        for ((cid, principal, device), lease) in activity
            .iter()
            .filter(|((cid, principal, _), _)| cid == channel && principal > &after)
        {
            if tx
                .query_opt(
                    "SELECT 1 FROM memberships WHERE scope_id=$1 AND principal_id=$2",
                    &[&channel, &principal],
                )
                .await
                .map_err(database)?
                .is_none()
            {
                stale.push((cid.clone(), principal.clone(), *device));
                continue;
            }
            let current = match self.actor_with(&tx, *device).await {
                Ok(current) if current.user.principal_id == *principal => current,
                Ok(_) => {
                    stale.push((cid.clone(), principal.clone(), *device));
                    continue;
                }
                Err(zbus::fdo::Error::AccessDenied(_)) => {
                    stale.push((cid.clone(), principal.clone(), *device));
                    continue;
                }
                Err(error) => return Err(access::identity(error)),
            };
            let now = Instant::now();
            if lease.until <= now {
                continue;
            }
            let entry = aggregated
                .entry(principal.clone())
                .or_insert(ChannelActivity {
                    principal_id: principal.clone(),
                    kind: current.kind.clone(),
                    typing: false,
                    expires_in_ms: 0,
                });
            entry.typing |= lease.typing_until.is_some_and(|until| until > now);
            entry.expires_in_ms = entry
                .expires_in_ms
                .max(lease.until.saturating_duration_since(now).as_millis() as u64);
        }
        for key in stale {
            activity.remove(&key);
        }
        let mut items: Vec<_> = aggregated.into_values().collect();
        let more = items.len() > limit as usize;
        items.truncate(limit as usize);
        let next_cursor = if more {
            cursor::encode(
                &self.cursor_key,
                &actor.user.principal_id,
                &filter,
                &items.last().ok_or_else(denied)?.principal_id,
                limit,
            )?
        } else {
            String::new()
        };
        self.finish(tx, caller_context).await?;
        Ok(ActivityPage { items, next_cursor })
    }
}
