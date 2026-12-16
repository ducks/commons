use crate::{
    Service,
    access::{self, database, denied, invalid},
    messages,
};
use commons_collaboration_api::*;
use tokio_postgres::Transaction;

type Result<T> = std::result::Result<T, AccessError>;
const AVATARS: [&str; 4] = ["circle", "square", "triangle", "diamond"];
const THEMES: [&str; 3] = ["system", "light", "dark"];
const LEVELS: [&str; 3] = ["all", "mentions", "none"];
pub(crate) enum Update {
    Profile(ProfileUpdate),
    Preferences(PreferencesUpdate),
}
fn conflict(revision: u64) -> AccessError {
    AccessError::Conflict(format!("current settings revision is {revision}"))
}
async fn load(tx: &Transaction<'_>, principal: &str, kind: &str) -> Result<UserSettings> {
    let name = if kind == "bot" { "Bot" } else { "Member" };
    tx.execute(
        "INSERT INTO user_settings(principal_id,display_name) VALUES($1,$2) ON CONFLICT DO NOTHING",
        &[&principal, &name],
    )
    .await
    .map_err(database)?;
    let row=tx.query_one("SELECT revision,display_name,avatar,timezone,theme,notification_level FROM user_settings WHERE principal_id=$1 FOR UPDATE", &[&principal]).await.map_err(database)?;
    Ok(UserSettings {
        profile: Profile {
            principal_id: principal.into(),
            kind: kind.into(),
            display_name: row.get(1),
            avatar: row.get(2),
        },
        revision: row.get::<_, i64>(0) as u64,
        timezone: row.get(3),
        theme: row.get(4),
        notification_level: row.get(5),
    })
}
async fn changed(tx: &Transaction<'_>, principal: &str) -> Result<()> {
    tx.execute(
        "SELECT commons_emit(NULL,'','','settings_changed',$1)",
        &[&principal],
    )
    .await
    .map_err(database)?;
    Ok(())
}
async fn mute(
    tx: &Transaction<'_>,
    principal: &str,
    conversation: &str,
) -> Result<ConversationPreferences> {
    tx.execute("INSERT INTO conversation_preferences(principal_id,conversation_id) VALUES($1,$2) ON CONFLICT DO NOTHING", &[&principal,&conversation]).await.map_err(database)?;
    let row=tx.query_one("SELECT revision,muted FROM conversation_preferences WHERE principal_id=$1 AND conversation_id=$2 FOR UPDATE", &[&principal,&conversation]).await.map_err(database)?;
    Ok(ConversationPreferences {
        conversation_id: conversation.into(),
        revision: row.get::<_, i64>(0) as u64,
        muted: row.get(1),
    })
}

impl Service {
    pub(crate) async fn own_settings(
        &self,
        caller_context: crate::Caller,
        update: Option<Update>,
    ) -> Result<UserSettings> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let actor = self
            .actor_with(&tx, caller_context)
            .await
            .map_err(access::identity)?;
        let principal = &actor.user.principal_id;
        let current = load(&tx, principal, &actor.kind).await?;
        let mut modified = false;
        match update {
            Some(Update::Profile(request)) => {
                let name = request.display_name.trim();
                if name.is_empty()
                    || name.len() > 80
                    || name.chars().any(char::is_control)
                    || !AVATARS.contains(&request.avatar.as_str())
                {
                    return Err(invalid("invalid display name or built-in avatar"));
                }
                if request.expected_revision != current.revision {
                    return Err(conflict(current.revision));
                }
                if name != current.profile.display_name || request.avatar != current.profile.avatar
                {
                    tx.execute("UPDATE user_settings SET display_name=$2,avatar=$3,revision=revision+1 WHERE principal_id=$1", &[&principal,&name,&request.avatar]).await.map_err(database)?;
                    modified = true;
                }
            }
            Some(Update::Preferences(request)) => {
                if request.timezone.len() > 100
                    || !THEMES.contains(&request.theme.as_str())
                    || !LEVELS.contains(&request.notification_level.as_str())
                {
                    return Err(invalid("invalid preferences"));
                }
                if !tx
                    .query_one(
                        "SELECT EXISTS(SELECT 1 FROM pg_temp.commons_timezone_names WHERE name=$1)",
                        &[&request.timezone],
                    )
                    .await
                    .map_err(database)?
                    .get::<_, bool>(0)
                {
                    return Err(invalid("unknown named timezone"));
                }
                if request.expected_revision != current.revision {
                    return Err(conflict(current.revision));
                }
                if request.timezone != current.timezone
                    || request.theme != current.theme
                    || request.notification_level != current.notification_level
                {
                    tx.execute("UPDATE user_settings SET timezone=$2,theme=$3,notification_level=$4,revision=revision+1 WHERE principal_id=$1", &[&principal,&request.timezone,&request.theme,&request.notification_level]).await.map_err(database)?;
                    modified = true;
                }
            }
            None => {}
        }
        let result = if modified {
            changed(&tx, principal).await?;
            load(&tx, principal, &actor.kind).await?
        } else {
            current
        };
        self.finish(tx, caller_context).await?;
        Ok(result)
    }
    pub(crate) async fn public_profile(
        &self,
        caller_context: crate::Caller,
        target: &str,
    ) -> Result<Profile> {
        access::id(target)?;
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let actor = self
            .actor_with(&tx, caller_context)
            .await
            .map_err(access::identity)?;
        let principal = &actor.user.principal_id;
        if target != principal {
            let scope_id: String = tx.query_opt(
                "SELECT a.scope_id FROM memberships a WHERE a.principal_id=$1 AND (EXISTS(SELECT 1 FROM memberships b WHERE b.scope_id=a.scope_id AND b.principal_id=$2) OR EXISTS(SELECT 1 FROM messages m JOIN conversations c ON c.id=m.conversation_id WHERE c.scope_id=a.scope_id AND m.author_id=$2)) ORDER BY a.scope_id LIMIT 1",
                &[&principal, &target],
            ).await.map_err(database)?.ok_or_else(denied)?.get(0);
            access::scope(&tx, principal, &scope_id).await?;
            // Recheck the relationship after any scope-lock wait.
            let related: bool = tx.query_one(
                "SELECT EXISTS(SELECT 1 FROM memberships WHERE scope_id=$1 AND principal_id=$2) OR EXISTS(SELECT 1 FROM messages m JOIN conversations c ON c.id=m.conversation_id WHERE c.scope_id=$1 AND m.author_id=$2)",
                &[&scope_id, &target],
            ).await.map_err(database)?.get(0);
            if !related {
                return Err(denied());
            }
        }
        let row=tx.query_opt("SELECT p.kind,COALESCE(s.display_name,CASE p.kind WHEN 'system' THEN 'System' WHEN 'bot' THEN 'Bot' ELSE 'Member' END),COALESCE(s.avatar,'circle') FROM principals p LEFT JOIN user_settings s ON s.principal_id=p.id WHERE p.id=$1", &[&target]).await.map_err(database)?.ok_or_else(denied)?;
        let result = Profile {
            principal_id: target.into(),
            kind: row.get(0),
            display_name: row.get(1),
            avatar: row.get(2),
        };
        self.finish(tx, caller_context).await?;
        Ok(result)
    }
    pub(crate) async fn timezones(
        &self,
        caller_context: crate::Caller,
        search: &str,
    ) -> Result<Vec<String>> {
        if search.len() > 100 || search.chars().any(char::is_control) {
            return Err(invalid(
                "timezone search must be at most 100 bytes without control characters",
            ));
        }
        let client = self.client.lock().await;
        self.actor_with(&*client, caller_context)
            .await
            .map_err(access::identity)?;
        let rows = client.query(
            "SELECT name FROM pg_temp.commons_timezone_names WHERE strpos(lower(name), lower($1)) > 0 ORDER BY name COLLATE \"C\" LIMIT 50",
            &[&search],
        ).await.map_err(database)?;
        Ok(rows.into_iter().map(|row| row.get(0)).collect())
    }
    pub(crate) async fn settings_options(
        &self,
        caller_context: crate::Caller,
    ) -> Result<SettingsOptions> {
        let client = self.client.lock().await;
        self.actor_with(&*client, caller_context)
            .await
            .map_err(access::identity)?;
        Ok(SettingsOptions {
            avatars: AVATARS.map(String::from).to_vec(),
            themes: THEMES.map(String::from).to_vec(),
            notification_levels: LEVELS.map(String::from).to_vec(),
        })
    }
    pub(crate) async fn conversation_preferences(
        &self,
        caller_context: crate::Caller,
        conversation: &str,
        update: Option<(u64, bool)>,
    ) -> Result<ConversationPreferences> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let actor = self
            .actor_with(&tx, caller_context)
            .await
            .map_err(access::identity)?;
        let principal = &actor.user.principal_id;
        messages::authorize(&tx, principal, conversation).await?;
        let mut current = mute(&tx, principal, conversation).await?;
        if let Some((revision, muted)) = update {
            if revision != current.revision {
                return Err(conflict(current.revision));
            }
            if muted != current.muted {
                tx.execute("UPDATE conversation_preferences SET muted=$3,revision=revision+1 WHERE principal_id=$1 AND conversation_id=$2", &[&principal,&conversation,&muted]).await.map_err(database)?;
                changed(&tx, principal).await?;
                current.muted = muted;
                current.revision += 1;
            }
        }
        self.finish(tx, caller_context).await?;
        Ok(current)
    }
    pub(crate) async fn notification_summary(
        &self,
        caller_context: crate::Caller,
        conversation: &str,
    ) -> Result<NotificationSummary> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let actor = self
            .actor_with(&tx, caller_context)
            .await
            .map_err(access::identity)?;
        let principal = &actor.user.principal_id;
        messages::authorize(&tx, principal, conversation).await?;
        let settings = load(&tx, principal, &actor.kind).await?;
        let preferences = mute(&tx, principal, conversation).await?;
        let read = tx
            .query_opt(
                "SELECT position FROM read_positions WHERE principal_id=$1 AND conversation_id=$2",
                &[&principal, &conversation],
            )
            .await
            .map_err(database)?
            .map_or(0, |row| row.get::<_, i64>(0));
        let cap = i64::from(self.chat_config.max_summary_count);
        let (unread, mentions) =
            messages::unread_counts(&tx, principal, conversation, read, cap).await?;
        let attention = if preferences.muted || settings.notification_level == "none" {
            0
        } else if settings.notification_level == "mentions" {
            mentions
        } else {
            unread
        };
        let result = NotificationSummary {
            conversation_id: conversation.into(),
            notification_level: settings.notification_level,
            muted: preferences.muted,
            unread_count: unread.min(cap) as u32,
            unread_capped: unread > cap,
            mention_count: mentions.min(cap) as u32,
            mentions_capped: mentions > cap,
            attention_count: attention.min(cap) as u32,
            attention_capped: attention > cap,
        };
        self.finish(tx, caller_context).await?;
        Ok(result)
    }
    pub(crate) async fn notification_decision(
        &self,
        caller_context: crate::Caller,
        message_id: &str,
    ) -> Result<NotificationDecision> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let actor = self
            .actor_with(&tx, caller_context)
            .await
            .map_err(access::identity)?;
        let principal = &actor.user.principal_id;
        let (message, _) = messages::authorized_message(&tx, principal, message_id).await?;
        let settings = load(&tx, principal, &actor.kind).await?;
        let preferences = mute(&tx, principal, &message.base.conversation_id).await?;
        let read = tx
            .query_opt(
                "SELECT position FROM read_positions WHERE principal_id=$1 AND conversation_id=$2",
                &[&principal, &message.base.conversation_id],
            )
            .await
            .map_err(database)?
            .map_or(0, |row| row.get::<_, i64>(0));
        let mentioned=tx.query_one("SELECT EXISTS(SELECT 1 FROM message_mentions WHERE message_id=$1 AND principal_id=$2)", &[&message_id,&principal]).await.map_err(database)?.get::<_,bool>(0);
        let reason = if message.base.hidden {
            "hidden"
        } else if message.base.author_id == *principal {
            "own_message"
        } else if message.kind == "system" {
            "system"
        } else if !matches!(message.clone().decode(), Message::User(_) | Message::Bot(_)) {
            "unsupported"
        } else if message.base.position <= read as u64 {
            "already_read"
        } else if preferences.muted {
            "muted"
        } else if settings.notification_level == "none" {
            "disabled"
        } else if settings.notification_level == "mentions" && !mentioned {
            "not_mentioned"
        } else {
            "eligible"
        };
        self.finish(tx, caller_context).await?;
        Ok(NotificationDecision {
            message_id: message_id.into(),
            notify: reason == "eligible",
            reason: reason.into(),
        })
    }
    pub(crate) async fn local_timestamp(
        &self,
        caller_context: crate::Caller,
        timestamp_ms: u64,
    ) -> Result<LocalTimestamp> {
        if timestamp_ms > 253402300799999 {
            return Err(invalid("timestamp outside supported range"));
        }
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(database)?;
        let actor = self
            .actor_with(&tx, caller_context)
            .await
            .map_err(access::identity)?;
        let settings = load(&tx, &actor.user.principal_id, &actor.kind).await?;
        let row=tx.query_one("SELECT to_char(to_timestamp($1::bigint/1000.0) AT TIME ZONE $2,'YYYY-MM-DD HH24:MI:SS'),extract(epoch FROM ((to_timestamp($1::bigint/1000.0) AT TIME ZONE $2)-(to_timestamp($1::bigint/1000.0) AT TIME ZONE 'UTC')))::integer", &[&(timestamp_ms as i64),&settings.timezone]).await.map_err(database)?;
        let result = LocalTimestamp {
            local_time: row.get(0),
            timezone: settings.timezone,
            utc_offset_seconds: row.get(1),
        };
        self.finish(tx, caller_context).await?;
        Ok(result)
    }
}
