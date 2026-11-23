use commons_collaboration_api::CurrentUser;
use nix::unistd::{Group, Uid, User, getgrouplist};
use std::ffi::CString;
use tokio::sync::Mutex;
use tokio_postgres::{Client, NoTls, Transaction};
use zbus::{Connection, fdo, message::Header};

pub const SCHEMA_VERSION: i32 = 1;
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

pub struct Service {
    client: Mutex<Client>,
    group: String,
}

impl Service {
    pub async fn connect(
        database: &str,
        group: String,
    ) -> Result<(Self, DatabaseTask), Box<dyn std::error::Error>> {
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
        match version {
            None => {
                tx.batch_execute(include_str!("../migrations/001-identities.sql"))
                    .await?;
                tx.execute(
                    "INSERT INTO commons_schema(version) VALUES ($1)",
                    &[&SCHEMA_VERSION],
                )
                .await?;
            }
            Some(row) if row.get::<_, i32>(0) == SCHEMA_VERSION => {}
            Some(_) => return Err("unsupported collaboration database schema".into()),
        }
        tx.commit().await?;
        Ok((
            Self {
                client: Mutex::new(client),
                group,
            },
            database_task,
        ))
    }

    async fn caller(connection: &Connection, header: &Header<'_>) -> fdo::Result<u32> {
        let sender = header.sender().ok_or_else(denied)?;
        zbus::fdo::DBusProxy::new(connection)
            .await?
            .get_connection_unix_user(sender.clone().into())
            .await
    }

    async fn administrator(connection: &Connection, header: &Header<'_>) -> fdo::Result<()> {
        if Self::caller(connection, header).await? != 0 {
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

    async fn current(&self, uid: u32) -> fdo::Result<CurrentUser> {
        let user = User::from_uid(Uid::from_raw(uid))
            .map_err(internal)?
            .ok_or_else(denied)?;
        self.eligible(&user)?;
        let client = self.client.lock().await;
        let row = client.query_opt(
            "SELECT id, account FROM principals WHERE linux_uid=$1 AND enabled AND kind='human'",
            &[&i64::from(uid)],
        ).await.map_err(internal)?.ok_or_else(denied)?;
        let account: String = row.get(1);
        if account != user.name {
            return Err(denied());
        }
        Ok(CurrentUser {
            principal_id: row.get(0),
            account,
            uid,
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
    async fn get_current_user(
        &self,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<CurrentUser> {
        self.current(Self::caller(connection, &header).await?).await
    }

    async fn ready(
        &self,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<u32> {
        let uid = Self::caller(connection, &header).await?;
        if uid != 0 {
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
        let user = self.account(account)?;
        let uid = i64::from(user.uid.as_raw());
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(internal)?;
        tx.execute("SELECT pg_advisory_xact_lock(2026112302)", &[])
            .await
            .map_err(internal)?;
        let rows = tx.query(
            "SELECT id, account, linux_uid, enabled FROM principals WHERE account=$1 OR linux_uid=$2",
            &[&account, &uid],
        ).await.map_err(internal)?;
        let id = if let Some(row) = rows.first() {
            if rows.len() != 1
                || row.get::<_, String>(1) != account
                || row.get::<_, i64>(2) != uid
                || !row.get::<_, bool>(3)
            {
                return Err(conflict());
            }
            row.get::<_, String>(0)
        } else {
            let id = uuid::Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO principals(id,kind,account,linux_uid) VALUES($1,'human',$2,$3)",
                &[&id, &account, &uid],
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

    async fn disable_user(
        &self,
        principal_id: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        Self::administrator(connection, &header).await?;
        let client = self.client.lock().await;
        if client
            .execute(
                "UPDATE principals SET enabled=FALSE WHERE id=$1",
                &[&principal_id],
            )
            .await
            .map_err(internal)?
            != 1
        {
            return Err(fdo::Error::InvalidArgs("unknown principal".into()));
        }
        Ok(())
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
                "SELECT linux_uid,enabled FROM principals WHERE id=$1 FOR UPDATE",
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
