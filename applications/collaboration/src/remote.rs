use crate::{Actor, Caller, Principal, Service, access, denied, internal};
use commons_collaboration_api::{
    AccessError, ChangePage, DeviceSession, Enrollment, Invitation, InviteRequest, InviteStatus,
    MessageEnvelope, SendMessage,
};
use sha2::{Digest, Sha256};
use std::io::Read;
use tokio_postgres::GenericClient;
use zbus::fdo;

type Result<T> = std::result::Result<T, AccessError>;

#[derive(Clone, Debug, clap::Args)]
pub struct RemoteConfig {
    #[arg(long, default_value_t=86400, value_parser=clap::value_parser!(u32).range(1..=2592000))]
    pub invite_ttl_seconds: u32,
    #[arg(long, default_value_t=2592000, value_parser=clap::value_parser!(u32).range(1..=31536000))]
    pub session_ttl_seconds: u32,
    #[arg(long, default_value_t=1000, value_parser=clap::value_parser!(u32).range(1..=100000))]
    pub max_invites: u32,
    #[arg(long, default_value_t=10, value_parser=clap::value_parser!(u32).range(1..=1000))]
    pub max_sessions_per_principal: u32,
    #[arg(long, default_value_t=20, value_parser=clap::value_parser!(u32).range(0..=1000))]
    pub max_invite_grants: u32,
}
impl RemoteConfig {
    pub(crate) fn validate(&self) -> std::result::Result<(), &'static str> {
        if !(1..=2592000).contains(&self.invite_ttl_seconds)
            || !(1..=31536000).contains(&self.session_ttl_seconds)
            || !(1..=100000).contains(&self.max_invites)
            || !(1..=1000).contains(&self.max_sessions_per_principal)
            || self.max_invite_grants > 1000
        {
            return Err("invalid remote identity limits");
        }
        Ok(())
    }
}

fn secret() -> Result<String> {
    let mut bytes = [0_u8; 32];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .map_err(|_| AccessError::Unavailable("random source unavailable".into()))?;
    Ok(hex::encode(bytes))
}
fn digest(value: &str) -> Result<[u8; 32]> {
    if value.len() != 64
        || !value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(access::denied());
    }
    Ok(Sha256::digest(value.as_bytes()).into())
}
fn capacity() -> AccessError {
    AccessError::CapacityExceeded("remote identity capacity reached".into())
}

// The credential is reduced to a digest; this handle is not an authorization
// cache. Every operation revalidates its session and principal in the database.
pub struct RemoteClient<'a> {
    pub(super) service: &'a Service,
    pub(super) caller: Caller,
}
impl RemoteClient<'_> {
    pub async fn principal_id(&self) -> Result<String> {
        let client = self.service.client.lock().await;
        Ok(self
            .service
            .current_with(&*client, self.caller)
            .await
            .map_err(access::identity)?
            .principal_id)
    }
    pub async fn send(&self, message: SendMessage) -> Result<MessageEnvelope> {
        self.service.send(self.caller, message, None).await
    }
    pub async fn begin_sync(&self) -> Result<String> {
        self.service.sync_start(self.caller).await
    }
    pub async fn changes(&self, cursor: &str, limit: u32) -> Result<ChangePage> {
        self.service.changes(self.caller, cursor, limit).await
    }
    pub async fn revoke(&self) -> Result<()> {
        let Caller::Session(hash) = self.caller else {
            return Err(access::denied());
        };
        let mut client = self.service.client.lock().await;
        let tx = client.transaction().await.map_err(access::database)?;
        self.service
            .actor_with(&tx, self.caller)
            .await
            .map_err(access::identity)?;
        tx.execute(
            "UPDATE remote_sessions SET revoked=TRUE WHERE secret_hash=$1",
            &[&&hash[..]],
        )
        .await
        .map_err(access::database)?;
        tx.commit().await.map_err(access::database)?;
        self.service
            .activity
            .lock()
            .await
            .retain(|(_, _, device), _| device != &self.caller);
        Ok(())
    }
}

impl Service {
    pub fn remote(&self, token: &str) -> Result<RemoteClient<'_>> {
        Ok(RemoteClient {
            service: self,
            caller: Caller::Session(digest(token)?),
        })
    }

    pub(crate) async fn session_actor<C: GenericClient + Sync>(
        &self,
        client: &C,
        caller: Caller,
    ) -> fdo::Result<Actor> {
        let Caller::Session(hash) = caller else {
            return Err(denied());
        };
        let row = client.query_opt(
            "SELECT p.id FROM remote_sessions s JOIN principals p ON p.id=s.principal_id
             WHERE s.secret_hash=$1 AND NOT s.revoked AND p.enabled AND p.identity_mode='remote' AND p.kind='human'
             FOR SHARE OF p,s", &[&&hash[..]],
        ).await.map_err(internal)?.ok_or_else(denied)?;
        // clock_timestamp, in a new statement, includes time spent waiting on locks.
        if client.query_opt("SELECT 1 FROM remote_sessions WHERE secret_hash=$1 AND NOT revoked AND expires_at>clock_timestamp()", &[&&hash[..]])
            .await.map_err(internal)?.is_none() { return Err(denied()); }
        Ok(Actor {
            user: Principal {
                principal_id: row.get(0),
            },
            kind: "human".into(),
        })
    }

    pub(crate) async fn create_invite(&self, request: InviteRequest) -> Result<Invitation> {
        if request.grants.len() > self.remote_config.max_invite_grants as usize {
            return Err(access::invalid("too many invitation grants"));
        }
        if !request.target_principal.is_empty() && !request.grants.is_empty() {
            return Err(access::invalid("device pairing cannot change membership"));
        }
        let mut unique = std::collections::BTreeSet::new();
        for grant in &request.grants {
            access::id(&grant.scope_id)?;
            if !["member", "moderator"].contains(&grant.role.as_str())
                || !unique.insert(&grant.scope_id)
            {
                return Err(access::invalid("invalid or duplicate invitation grant"));
            }
        }
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(access::database)?;
        tx.execute("SELECT pg_advisory_xact_lock(2026112901)", &[])
            .await
            .map_err(access::database)?;
        tx.execute(
            "DELETE FROM remote_invites WHERE expires_at<=clock_timestamp()",
            &[],
        )
        .await
        .map_err(access::database)?;
        let count: i64 = tx
            .query_one("SELECT count(*) FROM remote_invites", &[])
            .await
            .map_err(access::database)?
            .get(0);
        if count >= i64::from(self.remote_config.max_invites) {
            return Err(capacity());
        }
        let target = if request.target_principal.is_empty() {
            None
        } else {
            access::id(&request.target_principal)?;
            tx.query_opt("SELECT id FROM principals WHERE id=$1 AND enabled AND identity_mode='remote' FOR SHARE", &[&request.target_principal])
                .await.map_err(access::database)?.ok_or_else(access::denied)?;
            Some(request.target_principal)
        };
        for grant in &request.grants {
            tx.query_opt(
                "SELECT id FROM access_scopes WHERE id=$1 FOR SHARE",
                &[&grant.scope_id],
            )
            .await
            .map_err(access::database)?
            .ok_or_else(access::denied)?;
        }
        let token = secret()?;
        let hash = digest(&token)?;
        let id = uuid::Uuid::new_v4().to_string();
        let expiry: i64 = tx.query_one(
            "INSERT INTO remote_invites(id,secret_hash,target_principal,expires_at) VALUES($1,$2,$3,clock_timestamp()+$4::bigint*interval '1 second') RETURNING (extract(epoch FROM expires_at)*1000)::bigint",
            &[&id, &&hash[..], &target, &i64::from(self.remote_config.invite_ttl_seconds)],
        ).await.map_err(access::database)?.get(0);
        for grant in request.grants {
            tx.execute(
                "INSERT INTO remote_invite_grants VALUES($1,$2,$3)",
                &[&id, &grant.scope_id, &grant.role],
            )
            .await
            .map_err(access::database)?;
        }
        let node = tx
            .query_one(
                "SELECT node_id::text,community_id::text FROM node_identity",
                &[],
            )
            .await
            .map_err(access::database)?;
        tx.commit().await.map_err(access::database)?;
        Ok(Invitation {
            id,
            secret: token,
            node_id: node.get(0),
            community_id: node.get(1),
            expires_at_ms: expiry as u64,
        })
    }

    pub async fn enroll(&self, request: Enrollment) -> Result<DeviceSession> {
        let hash = digest(&request.secret)?;
        let label = request.device_label.trim();
        if label.is_empty() || label.len() > 100 || label.chars().any(char::is_control) {
            return Err(access::invalid(
                "device label must contain 1-100 bytes without control characters",
            ));
        }
        let mut client = self.client.lock().await;
        let tx = client.transaction().await.map_err(access::database)?;
        tx.execute("SELECT pg_advisory_xact_lock(2026112901)", &[])
            .await
            .map_err(access::database)?;
        let node = tx
            .query_one(
                "SELECT node_id::text,community_id::text FROM node_identity",
                &[],
            )
            .await
            .map_err(access::database)?;
        if node.get::<_, String>(0) != request.node_id
            || node.get::<_, String>(1) != request.community_id
        {
            return Err(access::denied());
        }
        let invite = tx.query_opt("SELECT id,target_principal FROM remote_invites WHERE secret_hash=$1 AND NOT revoked AND consumed_principal IS NULL FOR UPDATE", &[&&hash[..]])
            .await.map_err(access::database)?.ok_or_else(access::denied)?;
        let invite_id: String = invite.get(0);
        let principal = match invite.get::<_, Option<String>>(1) {
            Some(id) => {
                tx.query_opt("SELECT id FROM principals WHERE id=$1 AND enabled AND identity_mode='remote' FOR UPDATE", &[&id])
                    .await.map_err(access::database)?.ok_or_else(access::denied)?;
                id
            }
            None => {
                let id = uuid::Uuid::new_v4().to_string();
                tx.execute(
                    "INSERT INTO principals(id,kind,identity_mode) VALUES($1,'human','remote')",
                    &[&id],
                )
                .await
                .map_err(access::database)?;
                id
            }
        };
        // Bound retained session rows, not just the active subset.
        tx.execute(
            "DELETE FROM remote_sessions WHERE principal_id=$1 AND (revoked OR expires_at<=clock_timestamp())",
            &[&principal],
        )
        .await
        .map_err(access::database)?;
        let count: i64 = tx
            .query_one(
                "SELECT count(*) FROM remote_sessions WHERE principal_id=$1",
                &[&principal],
            )
            .await
            .map_err(access::database)?
            .get(0);
        if count >= i64::from(self.remote_config.max_sessions_per_principal) {
            return Err(capacity());
        }
        let grants = tx.query("SELECT scope_id,role FROM remote_invite_grants WHERE invite_id=$1 ORDER BY scope_id", &[&invite_id]).await.map_err(access::database)?;
        for grant in grants {
            let scope: String = grant.get(0);
            let role: String = grant.get(1);
            tx.query_opt(
                "SELECT id FROM access_scopes WHERE id=$1 FOR UPDATE",
                &[&scope],
            )
            .await
            .map_err(access::database)?
            .ok_or_else(access::denied)?;
            tx.execute(
                "INSERT INTO memberships(scope_id,principal_id,role) VALUES($1,$2,$3)",
                &[&scope, &principal, &role],
            )
            .await
            .map_err(access::database)?;
        }
        let session_id = uuid::Uuid::new_v4().to_string();
        // Expiry is checked after all grant/principal lock waits, atomically with consumption.
        if tx.execute("UPDATE remote_invites SET consumed_principal=$2,consumed_session=$3 WHERE id=$1 AND expires_at>clock_timestamp()", &[&invite_id,&principal,&session_id])
            .await.map_err(access::database)?!=1 { return Err(access::denied()); }
        let token = secret()?;
        let hash = digest(&token)?;
        let expiry: i64 = tx.query_one(
            "INSERT INTO remote_sessions(id,principal_id,secret_hash,device_label,expires_at) VALUES($1,$2,$3,$4,clock_timestamp()+$5::bigint*interval '1 second') RETURNING (extract(epoch FROM expires_at)*1000)::bigint",
            &[&session_id,&principal,&&hash[..],&label,&i64::from(self.remote_config.session_ttl_seconds)],
        ).await.map_err(access::database)?.get(0);
        tx.commit().await.map_err(access::database)?;
        Ok(DeviceSession {
            principal_id: principal,
            session_id,
            secret: token,
            expires_at_ms: expiry as u64,
        })
    }

    pub(crate) async fn invitation_status(&self, id: &str) -> Result<InviteStatus> {
        access::id(id)?;
        let client = self.client.lock().await;
        let row = client.query_opt("SELECT COALESCE(target_principal,''),COALESCE(consumed_principal,''),COALESCE(consumed_session,''),revoked,(extract(epoch FROM expires_at)*1000)::bigint FROM remote_invites WHERE id=$1", &[&id])
            .await.map_err(access::database)?.ok_or_else(access::denied)?;
        Ok(InviteStatus {
            id: id.into(),
            target_principal: row.get(0),
            consumed_principal: row.get(1),
            consumed_session: row.get(2),
            revoked: row.get(3),
            expires_at_ms: row.get::<_, i64>(4) as u64,
        })
    }
    pub(crate) async fn revoke_invitation(&self, id: &str) -> Result<()> {
        access::id(id)?;
        let client = self.client.lock().await;
        if client
            .execute("UPDATE remote_invites SET revoked=TRUE WHERE id=$1", &[&id])
            .await
            .map_err(access::database)?
            != 1
        {
            return Err(access::denied());
        }
        Ok(())
    }
    pub(crate) async fn revoke_device(&self, id: &str) -> Result<()> {
        access::id(id)?;
        let client = self.client.lock().await;
        let row = client
            .query_opt(
                "UPDATE remote_sessions SET revoked=TRUE WHERE id=$1 RETURNING secret_hash",
                &[&id],
            )
            .await
            .map_err(access::database)?
            .ok_or_else(access::denied)?;
        let hash: Vec<u8> = row.get(0);
        self.activity.lock().await.retain(
            |(_, _, caller), _| !matches!(caller,Caller::Session(value) if value.as_slice()==hash),
        );
        Ok(())
    }
}
