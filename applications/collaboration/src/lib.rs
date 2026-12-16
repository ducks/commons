mod access;
mod chat;
pub use chat::ChatConfig;
mod cursor;
mod delivery;
mod forum;
pub mod gateway;
mod inventory;
mod messages;
mod remote;
#[cfg(test)]
mod remote_tests;
mod settings;
use commons_collaboration_api::{
    AccessError, ActivityPage, ChangePage, ChatSummaryPage, Conversation, ConversationPage,
    ConversationQuery, CurrentUser, ReadPosition, Scope, ScopePage, SendChatMessage,
};
use commons_collaboration_api::{
    ConversationPreferences, LocalTimestamp, NotificationDecision, NotificationSummary,
    PreferencesUpdate, Profile, ProfileUpdate, SettingsOptions, UserSettings,
};
use commons_collaboration_api::{
    EditMessage, ForumTopic, ForumTopicPage, ForumTopicQuery, MessageEnvelope, MessagePage,
    MessageQuery, MessageWindow, MessageWindowQuery, OpenTopic, OpenedTopic, SendBotMessage,
    SendMessage,
};
use nix::unistd::{Group, Uid, User, getgrouplist};
pub use remote::{RemoteClient, RemoteConfig};
use std::ffi::CString;
use tokio::sync::Mutex;
use tokio_postgres::{Client, NoTls, Transaction};
use zbus::{Connection, fdo, message::Header};

pub const SCHEMA_VERSION: i32 = 9;
pub type DatabaseTask = tokio::task::JoinHandle<Result<(), tokio_postgres::Error>>;

fn denied() -> fdo::Error {
    fdo::Error::AccessDenied("caller is not authorized".into())
}

fn internal(error: impl std::fmt::Display) -> fdo::Error {
    eprintln!("collaboration operation failed: {error}");
    fdo::Error::Failed("operation unavailable".into())
}

fn conflict() -> fdo::Error {
    fdo::Error::Failed(
        "identity conflict; disable and explicitly rebind the existing principal".into(),
    )
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Caller {
    Local(u32),
    Session([u8; 32]),
}

struct Principal {
    principal_id: String,
}

struct Actor {
    user: Principal,
    kind: String,
}

pub struct Config {
    pub group: String,
    pub max_page_size: u32,
    pub max_message_bytes: usize,
    pub max_event_batch: u32,
    pub retained_events: u32,
    pub chat: ChatConfig,
    pub remote: RemoteConfig,
}

#[derive(Clone)]
pub struct Service {
    client: std::sync::Arc<Mutex<Client>>,
    group: String,
    cursor_key: [u8; 32],
    max_page_size: u32,
    max_message_bytes: usize,
    delivery_key: Vec<u8>,
    chat_config: ChatConfig,
    activity: std::sync::Arc<Mutex<chat::Activity>>,
    max_event_batch: u32,
    remote_config: RemoteConfig,
}

impl Service {
    pub async fn connect(
        database: &str,
        config: Config,
    ) -> Result<(Self, DatabaseTask), Box<dyn std::error::Error>> {
        let Config {
            group,
            max_page_size,
            max_message_bytes,
            max_event_batch,
            retained_events,
            chat: chat_config,
            remote: remote_config,
        } = config;
        if !(1..=1000).contains(&max_page_size) {
            return Err("max page size must be between 1 and 1000".into());
        }
        if !(1..=1_048_576).contains(&max_message_bytes) {
            return Err("invalid message byte limit".into());
        }
        if !(1..=1000).contains(&max_event_batch) || !(1..=1_000_000).contains(&retained_events) {
            return Err("invalid event batch or retention limit".into());
        }
        chat_config.validate()?;
        remote_config.validate()?;
        let (mut client, connection) = tokio_postgres::connect(database, NoTls).await?;
        let database_task = tokio::spawn(connection);
        let tx = client.transaction().await?;
        tx.execute("SELECT pg_advisory_xact_lock(2026112301)", &[])
            .await?;
        tx.batch_execute(
            "CREATE TABLE IF NOT EXISTS commons_schema (
                singleton BOOLEAN PRIMARY KEY DEFAULT TRUE CHECK (singleton),
                version INTEGER NOT NULL
            )",
        )
        .await?;
        let version = tx
            .query_opt("SELECT version FROM commons_schema", &[])
            .await?;
        let previous = match version {
            None => {
                tx.batch_execute(include_str!("../migrations/001-identities.sql"))
                    .await?;
                tx.execute("INSERT INTO commons_schema(version) VALUES ($1)", &[&1_i32])
                    .await?;
                1
            }
            Some(row) if (1..=SCHEMA_VERSION).contains(&row.get::<_, i32>(0)) => row.get(0),
            Some(_) => return Err("unsupported collaboration database schema".into()),
        };
        if previous == 1 {
            tx.batch_execute(include_str!("../migrations/002-conversations.sql"))
                .await?;
        }
        if previous <= 2 {
            tx.batch_execute(include_str!("../migrations/003-messages.sql"))
                .await?;
        }
        if previous <= 3 {
            tx.batch_execute(include_str!("../migrations/004-delivery.sql"))
                .await?;
            let mut key = Vec::from(*uuid::Uuid::new_v4().as_bytes());
            key.extend_from_slice(uuid::Uuid::new_v4().as_bytes());
            tx.execute(
                "INSERT INTO delivery_config(cursor_key,retention) VALUES($1,$2)",
                &[&key, &i64::from(retained_events)],
            )
            .await?;
        }
        if previous <= 4 {
            tx.batch_execute(include_str!("../migrations/005-chat.sql"))
                .await?;
        }
        if previous <= 5 {
            tx.batch_execute(include_str!("../migrations/006-forum.sql"))
                .await?;
        }
        if previous <= 6 {
            tx.batch_execute(include_str!("../migrations/007-settings.sql"))
                .await?;
        }
        if previous <= 7 {
            tx.batch_execute(include_str!("../migrations/008-node.sql"))
                .await?;
            tx.execute(
                "INSERT INTO node_identity(node_id,community_id) VALUES($1::text::uuid,$2::text::uuid)",
                &[&uuid::Uuid::new_v4().to_string(), &uuid::Uuid::new_v4().to_string()],
            )
            .await?;
        }
        if previous <= 8 {
            tx.batch_execute(include_str!("../migrations/009-remote.sql"))
                .await?;
        }
        // Never silently regenerate an identity lost from an existing installation.
        tx.query_one("SELECT node_id FROM node_identity WHERE singleton", &[])
            .await?;
        tx.execute("UPDATE commons_schema SET version=$1", &[&SCHEMA_VERSION])
            .await?;
        tx.execute(
            "UPDATE delivery_config SET retention=$1",
            &[&i64::from(retained_events)],
        )
        .await?;
        tx.execute(
            "UPDATE delivery_streams SET floor=GREATEST(floor,sequence-$1)",
            &[&i64::from(retained_events)],
        )
        .await?;
        tx.execute("DELETE FROM delivery_events e USING delivery_streams s WHERE e.principal_id=s.principal_id AND e.sequence<=s.floor", &[]).await?;
        let delivery_key = tx
            .query_one("SELECT cursor_key FROM delivery_config", &[])
            .await?
            .get(0);
        tx.commit().await?;
        // Enumerating pg_timezone_names reads the zone catalog. Do it before
        // accepting requests, not while holding the client for an interactive search.
        client
            .batch_execute(
                "CREATE TEMP TABLE commons_timezone_names AS SELECT name FROM pg_timezone_names",
            )
            .await?;
        let mut cursor_key = [0; 32];
        cursor_key[..16].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
        cursor_key[16..].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
        Ok((
            Self {
                client: std::sync::Arc::new(Mutex::new(client)),
                group,
                cursor_key,
                max_page_size,
                max_message_bytes,
                delivery_key,
                chat_config,
                activity: Default::default(),
                max_event_batch,
                remote_config,
            },
            database_task,
        ))
    }

    async fn caller(connection: &Connection, header: &Header<'_>) -> fdo::Result<Caller> {
        let sender = header.sender().ok_or_else(denied)?;
        zbus::fdo::DBusProxy::new(connection)
            .await?
            .get_connection_unix_user(sender.clone().into())
            .await
            .map(Caller::Local)
    }

    async fn administrator(connection: &Connection, header: &Header<'_>) -> fdo::Result<()> {
        if Self::caller(connection, header).await? != Caller::Local(0) {
            return Err(denied());
        }
        Ok(())
    }

    fn eligible(&self, user: &User) -> fdo::Result<()> {
        if user.uid.is_root() {
            return Err(denied());
        }
        let group = Group::from_name(&self.group)
            .map_err(internal)?
            .ok_or_else(denied)?;
        let name = CString::new(user.name.as_str()).map_err(internal)?;
        if !getgrouplist(&name, user.gid)
            .map_err(internal)?
            .contains(&group.gid)
        {
            return Err(denied());
        }
        Ok(())
    }

    fn account(&self, name: &str) -> fdo::Result<User> {
        let user = User::from_name(name)
            .map_err(internal)?
            .ok_or_else(|| fdo::Error::InvalidArgs("unknown Linux account".into()))?;
        self.eligible(&user)?;
        Ok(user)
    }

    async fn current(&self, caller: Caller) -> fdo::Result<CurrentUser> {
        let Caller::Local(uid) = caller else {
            return Err(denied());
        };
        let client = self.client.lock().await;
        let principal = self.current_with(&*client, caller).await?;
        let user = User::from_uid(Uid::from_raw(uid))
            .map_err(internal)?
            .ok_or_else(denied)?;
        Ok(CurrentUser {
            principal_id: principal.principal_id,
            account: user.name,
            uid,
        })
    }

    async fn current_with<C: tokio_postgres::GenericClient + Sync>(
        &self,
        client: &C,
        caller: Caller,
    ) -> fdo::Result<Principal> {
        let actor = self.actor_with(client, caller).await?;
        if actor.kind != "human" {
            return Err(denied());
        }
        Ok(actor.user)
    }

    async fn actor_with<C: tokio_postgres::GenericClient + Sync>(
        &self,
        client: &C,
        caller: Caller,
    ) -> fdo::Result<Actor> {
        let Caller::Local(uid) = caller else {
            return self.session_actor(client, caller).await;
        };
        let user = User::from_uid(Uid::from_raw(uid))
            .map_err(internal)?
            .ok_or_else(denied)?;
        self.eligible(&user)?;
        let row = client.query_opt(
            "SELECT id, account, kind FROM principals WHERE linux_uid=$1 AND enabled AND identity_mode='local' AND kind IN ('human','bot') FOR SHARE",
            &[&i64::from(uid)],
        ).await.map_err(internal)?.ok_or_else(denied)?;
        if row.get::<_, String>(1) != user.name {
            return Err(denied());
        }
        Ok(Actor {
            kind: row.get(2),
            user: Principal {
                principal_id: row.get(0),
            },
        })
    }

    async fn finish(&self, tx: Transaction<'_>, caller: Caller) -> Result<(), AccessError> {
        // Recheck absolute session expiry after any operation's lock waits.
        self.actor_with(&tx, caller)
            .await
            .map_err(access::identity)?;
        tx.commit().await.map_err(access::database)
    }

    async fn disable_principal(&self, principal_id: &str) -> fdo::Result<()> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(internal)?;
        // Enrollment locks invitations before principals; serialize lifecycle changes
        // with enrollment to avoid reversing that order during device pairing.
        tx.execute("SELECT pg_advisory_xact_lock(2026112901)", &[])
            .await
            .map_err(internal)?;
        if tx
            .execute(
                "UPDATE principals SET enabled=FALSE WHERE id=$1 AND kind<>'system'",
                &[&principal_id],
            )
            .await
            .map_err(internal)?
            != 1
        {
            return Err(fdo::Error::InvalidArgs("unknown principal".into()));
        }
        tx.execute(
            "UPDATE remote_sessions SET revoked=TRUE WHERE principal_id=$1",
            &[&principal_id],
        )
        .await
        .map_err(internal)?;
        tx.execute(
            "UPDATE remote_invites SET revoked=TRUE WHERE target_principal=$1",
            &[&principal_id],
        )
        .await
        .map_err(internal)?;
        tx.commit().await.map_err(internal)?;
        self.activity
            .lock()
            .await
            .retain(|(_, principal, _), _| principal != principal_id);
        Ok(())
    }

    async fn bind_account(&self, account: &str, kind: &str) -> fdo::Result<CurrentUser> {
        let user = self.account(account)?;
        let uid = i64::from(user.uid.as_raw());
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(internal)?;
        tx.execute("SELECT pg_advisory_xact_lock(2026112302)", &[])
            .await
            .map_err(internal)?;
        let rows = tx.query(
            "SELECT id, account, linux_uid, enabled, kind FROM principals WHERE account=$1 OR linux_uid=$2",
            &[&account, &uid],
        ).await.map_err(internal)?;
        let id = if let Some(row) = rows.first() {
            if rows.len() != 1
                || row.get::<_, String>(1) != account
                || row.get::<_, i64>(2) != uid
                || !row.get::<_, bool>(3)
                || row.get::<_, String>(4) != kind
            {
                return Err(conflict());
            }
            row.get::<_, String>(0)
        } else {
            let id = uuid::Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO principals(id,kind,account,linux_uid) VALUES($1,$4,$2,$3)",
                &[&id, &account, &uid, &kind],
            )
            .await
            .map_err(internal)?;
            id
        };
        Self::reserve(&tx, &user, &id).await?;
        tx.commit().await.map_err(internal)?;
        Ok(CurrentUser {
            principal_id: id,
            account: user.name,
            uid: user.uid.as_raw(),
        })
    }
    async fn reserve(tx: &Transaction<'_>, user: &User, principal: &str) -> fdo::Result<()> {
        let uid = i64::from(user.uid.as_raw());
        let conflicts = tx
            .query(
                "SELECT principal_id FROM identity_reservations
             WHERE (uid=$1 OR account=$2) AND principal_id<>$3",
                &[&uid, &user.name, &principal],
            )
            .await
            .map_err(internal)?;
        if !conflicts.is_empty() {
            return Err(conflict());
        }
        tx.execute(
            "INSERT INTO identity_reservations(uid,account,principal_id) VALUES($1,$2,$3)
             ON CONFLICT(uid,account) DO NOTHING",
            &[&uid, &user.name, &principal],
        )
        .await
        .map_err(internal)?;
        Ok(())
    }
}

#[zbus::interface(name = "org.commons.Collaboration1")]
impl Service {
    async fn get_own_settings(
        &self,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<UserSettings, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.own_settings(uid, None).await
    }
    async fn update_own_profile(
        &self,
        request: ProfileUpdate,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<UserSettings, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.own_settings(uid, Some(settings::Update::Profile(request)))
            .await
    }
    async fn update_own_preferences(
        &self,
        request: PreferencesUpdate,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<UserSettings, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.own_settings(uid, Some(settings::Update::Preferences(request)))
            .await
    }
    async fn get_profile(
        &self,
        principal_id: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<Profile, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.public_profile(uid, principal_id).await
    }
    async fn find_timezones(
        &self,
        search: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<Vec<String>, AccessError> {
        let caller = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.timezones(caller, search).await
    }
    async fn get_settings_options(
        &self,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<SettingsOptions, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.settings_options(uid).await
    }
    async fn get_conversation_preferences(
        &self,
        conversation_id: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<ConversationPreferences, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.conversation_preferences(uid, conversation_id, None)
            .await
    }
    async fn set_conversation_muted(
        &self,
        conversation_id: &str,
        expected_revision: u64,
        muted: bool,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<ConversationPreferences, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.conversation_preferences(uid, conversation_id, Some((expected_revision, muted)))
            .await
    }
    async fn get_notification_summary(
        &self,
        conversation_id: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<NotificationSummary, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.notification_summary(uid, conversation_id).await
    }
    async fn should_notify(
        &self,
        message_id: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<NotificationDecision, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.notification_decision(uid, message_id).await
    }
    async fn format_timestamp(
        &self,
        timestamp_ms: u64,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<LocalTimestamp, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.local_timestamp(uid, timestamp_ms).await
    }
    async fn open_topic(
        &self,
        request: OpenTopic,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<OpenedTopic, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.open_forum_topic(uid, request).await
    }
    async fn get_topic(
        &self,
        id: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<ForumTopic, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.forum_topic(uid, id).await
    }
    async fn list_topics(
        &self,
        query: ForumTopicQuery,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<ForumTopicPage, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.forum_topics(uid, query).await
    }
    async fn set_topic_closed(
        &self,
        id: &str,
        expected_revision: u64,
        closed: bool,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<ForumTopic, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.change_topic(
            uid,
            id,
            expected_revision,
            forum::TopicChange::State(closed),
        )
        .await
    }
    async fn rename_topic(
        &self,
        id: &str,
        expected_revision: u64,
        title: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<ForumTopic, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.change_topic(
            uid,
            id,
            expected_revision,
            forum::TopicChange::Title(title.into()),
        )
        .await
    }
    async fn send_chat_message(
        &self,
        request: SendChatMessage,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<MessageEnvelope, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        if !request.as_bot && !request.invocation_id.is_empty() {
            return Err(access::invalid("invocation requires a bot"));
        }
        self.send_with_mentions(
            uid,
            request.message,
            if request.as_bot {
                Some(request.invocation_id)
            } else {
                None
            },
            Some(request.mentions),
        )
        .await
    }
    async fn list_chat_summaries(
        &self,
        cursor: &str,
        limit: u32,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<ChatSummaryPage, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.summaries(uid, cursor, limit).await
    }
    async fn get_message_mentions(
        &self,
        id: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<Vec<String>, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.mentions(uid, id).await
    }
    async fn set_presence(
        &self,
        channel_id: &str,
        present: bool,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.update_activity(uid, channel_id, chat::Update::Presence(present))
            .await
    }
    async fn set_typing(
        &self,
        channel_id: &str,
        typing: bool,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.update_activity(uid, channel_id, chat::Update::Typing(typing))
            .await
    }
    async fn get_channel_activity(
        &self,
        channel_id: &str,
        cursor: &str,
        limit: u32,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<ActivityPage, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.channel_activity(uid, channel_id, cursor, limit).await
    }
    #[zbus(signal)]
    pub async fn changes_available(
        emitter: &zbus::object_server::SignalEmitter<'_>,
    ) -> zbus::Result<()>;
    async fn begin_sync(
        &self,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<String, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.sync_start(uid).await
    }
    async fn fetch_changes(
        &self,
        cursor: &str,
        limit: u32,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<ChangePage, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.changes(uid, cursor, limit).await
    }
    async fn get_read_position(
        &self,
        conversation_id: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<ReadPosition, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.read_state(uid, conversation_id, None).await
    }
    async fn mark_read(
        &self,
        conversation_id: &str,
        position: u64,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<ReadPosition, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.read_state(uid, conversation_id, Some(position)).await
    }
    async fn bind_bot(
        &self,
        account: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<CurrentUser> {
        Self::administrator(connection, &header).await?;
        self.bind_account(account, "bot").await
    }
    async fn send_user_message(
        &self,
        request: SendMessage,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<MessageEnvelope, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.send(uid, request, None).await
    }
    async fn send_bot_message(
        &self,
        request: SendBotMessage,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<MessageEnvelope, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.send(uid, request.message, Some(request.invocation_id))
            .await
    }
    async fn get_message(
        &self,
        id: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<MessageEnvelope, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.read_message(uid, id).await
    }
    async fn get_message_window(
        &self,
        query: MessageWindowQuery,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<MessageWindow, AccessError> {
        let caller = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.message_window(caller, query, 20).await
    }
    async fn list_messages(
        &self,
        query: MessageQuery,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<MessagePage, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.message_page(uid, query, false).await
    }
    async fn edit_message(
        &self,
        request: EditMessage,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<MessageEnvelope, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.change_message(uid, request, false).await
    }
    async fn hide_message(
        &self,
        id: &str,
        expected_revision: u64,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<MessageEnvelope, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.change_message(
            uid,
            EditMessage {
                message_id: id.into(),
                expected_revision,
                text: String::new(),
            },
            true,
        )
        .await
    }
    async fn message_history(
        &self,
        id: &str,
        cursor: &str,
        limit: u32,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<MessagePage, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.message_page(
            uid,
            MessageQuery {
                conversation_id: id.into(),
                cursor: cursor.into(),
                limit,
            },
            true,
        )
        .await
    }
    async fn create_space(
        &self,
        title: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<Scope, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.new_scope(uid, "space", title).await
    }

    async fn create_channel(
        &self,
        title: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<Conversation, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        let scope = self.new_scope(uid, "channel", title).await?;
        Ok(Conversation {
            id: scope.id.clone(),
            kind: "channel".into(),
            scope_id: scope.id,
            title: scope.title,
            role: scope.role,
        })
    }

    async fn create_topic(
        &self,
        space_id: &str,
        title: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<Conversation, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.new_topic(uid, space_id, title).await
    }

    async fn get_space(
        &self,
        id: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<Scope, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.read_space(uid, id).await
    }

    async fn get_conversation(
        &self,
        id: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<Conversation, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.read_conversation(uid, id).await
    }

    async fn list_spaces(
        &self,
        cursor: &str,
        limit: u32,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<ScopePage, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.spaces(uid, cursor, limit).await
    }

    async fn list_conversations(
        &self,
        query: ConversationQuery,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<ConversationPage, AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.conversations(uid, query).await
    }

    async fn set_member(
        &self,
        scope_id: &str,
        principal_id: &str,
        role: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), AccessError> {
        let uid = Self::caller(connection, &header)
            .await
            .map_err(access::identity)?;
        self.change_member(uid, scope_id, principal_id, role).await
    }

    async fn get_current_user(
        &self,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<CurrentUser> {
        self.current(Self::caller(connection, &header).await?).await
    }

    async fn list_remote_members(
        &self,
        after: &str,
        limit: u32,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<commons_collaboration_api::RemoteMemberPage, AccessError> {
        Self::administrator(connection, &header)
            .await
            .map_err(access::identity)?;
        self.remote_members(after, limit).await
    }

    async fn list_device_sessions(
        &self,
        principal_id: &str,
        after: &str,
        limit: u32,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<commons_collaboration_api::SessionPage, AccessError> {
        Self::administrator(connection, &header)
            .await
            .map_err(access::identity)?;
        self.device_sessions(principal_id, after, limit).await
    }

    async fn issue_invite(
        &self,
        request: commons_collaboration_api::InviteRequest,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<commons_collaboration_api::Invitation, AccessError> {
        Self::administrator(connection, &header)
            .await
            .map_err(access::identity)?;
        self.create_invite(request).await
    }
    async fn get_invite_status(
        &self,
        id: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<commons_collaboration_api::InviteStatus, AccessError> {
        Self::administrator(connection, &header)
            .await
            .map_err(access::identity)?;
        self.invitation_status(id).await
    }
    async fn revoke_invite(
        &self,
        id: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), AccessError> {
        Self::administrator(connection, &header)
            .await
            .map_err(access::identity)?;
        self.revoke_invitation(id).await
    }
    async fn revoke_session(
        &self,
        id: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), AccessError> {
        Self::administrator(connection, &header)
            .await
            .map_err(access::identity)?;
        self.revoke_device(id).await
    }

    async fn get_node_identity(
        &self,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<commons_collaboration_api::NodeIdentity> {
        let uid = Self::caller(connection, &header).await?;
        if uid != Caller::Local(0) {
            self.current(uid).await?;
        }
        let client = self.client.lock().await;
        let row = client
            .query_one(
                "SELECT node_id::text,community_id::text FROM node_identity WHERE singleton",
                &[],
            )
            .await
            .map_err(internal)?;
        Ok(commons_collaboration_api::NodeIdentity {
            node_id: row.get(0),
            community_id: row.get(1),
        })
    }

    async fn ready(
        &self,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<u32> {
        let uid = Self::caller(connection, &header).await?;
        if uid != Caller::Local(0) {
            self.current(uid).await?;
        }
        let client = self.client.lock().await;
        let row = client
            .query_one("SELECT version FROM commons_schema WHERE singleton", &[])
            .await
            .map_err(internal)?;
        if row.get::<_, i32>(0) != SCHEMA_VERSION {
            return Err(fdo::Error::Failed("unsupported database schema".into()));
        }
        Ok(SCHEMA_VERSION as u32)
    }

    async fn bind_user(
        &self,
        account: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<CurrentUser> {
        Self::administrator(connection, &header).await?;
        self.bind_account(account, "human").await
    }

    async fn disable_user(
        &self,
        principal_id: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        Self::administrator(connection, &header).await?;
        self.disable_principal(principal_id).await
    }

    async fn rebind_user(
        &self,
        principal_id: &str,
        account: &str,
        expected_old_uid: u32,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<CurrentUser> {
        Self::administrator(connection, &header).await?;
        let user = self.account(account)?;
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(internal)?;
        tx.execute("SELECT pg_advisory_xact_lock(2026112302)", &[])
            .await
            .map_err(internal)?;
        let row = tx
            .query_opt(
                "SELECT linux_uid,enabled FROM principals WHERE id=$1 AND identity_mode='local' AND kind IN ('human','bot') FOR UPDATE",
                &[&principal_id],
            )
            .await
            .map_err(internal)?
            .ok_or_else(conflict)?;
        if row.get::<_, bool>(1) || row.get::<_, i64>(0) != i64::from(expected_old_uid) {
            return Err(conflict());
        }
        Self::reserve(&tx, &user, principal_id).await?;
        tx.execute(
            "UPDATE principals SET account=$1,linux_uid=$2,enabled=TRUE WHERE id=$3",
            &[&user.name, &i64::from(user.uid.as_raw()), &principal_id],
        )
        .await
        .map_err(internal)?;
        tx.commit().await.map_err(internal)?;
        Ok(CurrentUser {
            principal_id: principal_id.into(),
            account: user.name,
            uid: user.uid.as_raw(),
        })
    }
}
