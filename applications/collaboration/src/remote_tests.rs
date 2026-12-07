use super::*;
use commons_collaboration_api::{Enrollment, InviteGrant, InviteRequest, OpenTopic, SendMessage};
use std::sync::Arc;

fn config() -> Config {
    Config {
        group: "commons-members".into(),
        max_page_size: 100,
        max_message_bytes: 1024,
        max_event_batch: 100,
        retained_events: 1000,
        chat: ChatConfig {
            max_mentions: 20,
            max_summary_count: 100,
            max_activity_entries: 20,
            presence_ttl_seconds: 60,
            typing_ttl_seconds: 5,
            disable_activity: false,
        },
        remote: RemoteConfig {
            invite_ttl_seconds: 3600,
            session_ttl_seconds: 3600,
            max_invites: 100,
            max_sessions_per_principal: 2,
            max_invite_grants: 10,
        },
    }
}
fn enrollment(invite: &commons_collaboration_api::Invitation) -> Enrollment {
    Enrollment {
        node_id: invite.node_id.clone(),
        community_id: invite.community_id.clone(),
        secret: invite.secret.clone(),
        device_label: "Test laptop".into(),
    }
}
fn invitation(scopes: &[&str]) -> InviteRequest {
    InviteRequest {
        target_principal: String::new(),
        grants: scopes
            .iter()
            .map(|scope| InviteGrant {
                scope_id: (*scope).into(),
                role: "member".into(),
            })
            .collect(),
    }
}
fn pairing(principal: &str) -> InviteRequest {
    InviteRequest {
        target_principal: principal.into(),
        grants: vec![],
    }
}
fn message(channel: &str, text: &str) -> SendMessage {
    SendMessage {
        conversation_id: channel.into(),
        text: text.into(),
        request_key: uuid::Uuid::new_v4().to_string(),
        reply_to: String::new(),
    }
}
async fn sql(service: &Service, query: &str) {
    service
        .client
        .lock()
        .await
        .batch_execute(query)
        .await
        .unwrap();
}
async fn denied_call<T>(result: Result<T, AccessError>) {
    assert!(matches!(result, Err(AccessError::AccessDenied(_))));
}

#[tokio::test]
#[ignore = "requires the real PostgreSQL and Linux users in nix/remote-identity-test.nix"]
async fn account_inventory_postgres() {
    let database = std::env::var("COMMONS_TEST_DATABASE").expect("test database required");
    let mut limits = config();
    limits.max_page_size = 2;
    let (service, task) = Service::connect(&database, limits).await.unwrap();
    let local = service.bind_account("alice", "human").await.unwrap();
    assert!(
        service
            .remote_members("", 2)
            .await
            .unwrap()
            .items
            .is_empty()
    );
    let invite = service.create_invite(invitation(&[])).await.unwrap();
    let member = service.enroll(enrollment(&invite)).await.unwrap();
    let second_invite = service.create_invite(invitation(&[])).await.unwrap();
    let second = service.enroll(enrollment(&second_invite)).await.unwrap();
    let paired_invite = service
        .create_invite(pairing(&member.principal_id))
        .await
        .unwrap();
    let mut request = enrollment(&paired_invite);
    request.device_label = "Replacement laptop".into();
    let device = service.enroll(request).await.unwrap();

    let first = service.remote_members("", 1).await.unwrap();
    assert_eq!(first.items.len(), 1);
    assert_eq!(first.next_after, first.items[0].principal_id);
    let last = service
        .remote_members(&first.next_after.to_uppercase(), 1)
        .await
        .unwrap();
    assert_eq!(last.items.len(), 1);
    assert!(last.next_after.is_empty());
    let mut expected = vec![member.principal_id.clone(), second.principal_id.clone()];
    expected.sort();
    assert_eq!(
        vec![
            first.items[0].principal_id.clone(),
            last.items[0].principal_id.clone()
        ],
        expected
    );
    assert!(
        service
            .remote_members(&last.items[0].principal_id, 1)
            .await
            .unwrap()
            .items
            .is_empty()
    );
    for page in [&first, &last] {
        assert!(page.items[0].enabled);
        assert_eq!(page.items[0].display_name, "Member");
        assert_ne!(page.items[0].principal_id, local.principal_id);
    }
    let caller = service.remote(&member.secret).unwrap().caller;
    let current = service.own_settings(caller, None).await.unwrap();
    service
        .own_settings(
            caller,
            Some(settings::Update::Profile(
                commons_collaboration_api::ProfileUpdate {
                    expected_revision: current.revision,
                    display_name: "Inventory member".into(),
                    avatar: "diamond".into(),
                },
            )),
        )
        .await
        .unwrap();
    assert_eq!(
        service
            .remote_members("", 2)
            .await
            .unwrap()
            .items
            .iter()
            .find(|m| m.principal_id == member.principal_id)
            .unwrap()
            .display_name,
        "Inventory member"
    );
    for (after, limit) in [("", 0), ("", 3), ("not-a-uuid", 1)] {
        assert!(matches!(
            service.remote_members(after, limit).await,
            Err(AccessError::InvalidInput(_))
        ));
        assert!(matches!(
            service
                .device_sessions(&member.principal_id, after, limit)
                .await,
            Err(AccessError::InvalidInput(_))
        ));
    }
    for id in [
        &local.principal_id,
        "not-a-uuid",
        "00000000-0000-0000-0000-000000000000",
    ] {
        assert!(matches!(
            service.device_sessions(id, "", 1).await,
            Err(AccessError::InvalidInput(_))
        ));
    }

    let page = service
        .device_sessions(&member.principal_id, "", 1)
        .await
        .unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.next_after, page.items[0].session_id);
    let end = service
        .device_sessions(
            &member.principal_id.to_uppercase(),
            &page.next_after.to_uppercase(),
            1,
        )
        .await
        .unwrap();
    assert_eq!(end.items.len(), 1);
    assert!(end.next_after.is_empty());
    let mut expected = vec![member.session_id.clone(), device.session_id.clone()];
    expected.sort();
    assert_eq!(
        vec![
            page.items[0].session_id.clone(),
            end.items[0].session_id.clone()
        ],
        expected
    );
    for item in page.items.iter().chain(&end.items) {
        assert!(item.active && !item.expired && !item.revoked);
    }
    let encoded = serde_json::to_string(
        &service
            .device_sessions(&member.principal_id, "", 2)
            .await
            .unwrap(),
    )
    .unwrap();
    for forbidden in [&member.secret, &device.secret, "secret_hash", "secret"] {
        assert!(!encoded.contains(forbidden));
    }
    assert!(encoded.contains("Replacement laptop"));

    service.revoke_device(&device.session_id).await.unwrap();
    sql(&service, &format!("UPDATE remote_sessions SET expires_at=clock_timestamp()-interval '1 second' WHERE id='{}'", member.session_id)).await;
    let sessions = service
        .device_sessions(&member.principal_id, "", 2)
        .await
        .unwrap();
    let expired = sessions
        .items
        .iter()
        .find(|s| s.session_id == member.session_id)
        .unwrap();
    assert!(expired.expired && !expired.active && !expired.revoked);
    let revoked = sessions
        .items
        .iter()
        .find(|s| s.session_id == device.session_id)
        .unwrap();
    assert!(revoked.revoked && !revoked.active && !revoked.expired);

    // Use an inventoried principal ID to recover the same account, not create another.
    let listed = service.remote_members("", 2).await.unwrap();
    let recovered_id = &listed
        .items
        .iter()
        .find(|m| m.principal_id == member.principal_id)
        .unwrap()
        .principal_id;
    let recovery_invite = service.create_invite(pairing(recovered_id)).await.unwrap();
    let recovered = service.enroll(enrollment(&recovery_invite)).await.unwrap();
    assert_eq!(recovered.principal_id, member.principal_id);
    let sessions = service.device_sessions(recovered_id, "", 2).await.unwrap();
    assert!(
        sessions
            .items
            .iter()
            .any(|s| s.session_id == recovered.session_id && s.active)
    );
    service
        .disable_principal(&second.principal_id)
        .await
        .unwrap();
    assert!(
        !service
            .remote_members("", 2)
            .await
            .unwrap()
            .items
            .iter()
            .find(|m| m.principal_id == second.principal_id)
            .unwrap()
            .enabled
    );
    assert!(
        service
            .device_sessions(&second.principal_id, "", 2)
            .await
            .unwrap()
            .items
            .iter()
            .all(|s| !s.active && s.revoked)
    );
    task.abort();
}

#[tokio::test]
#[ignore = "requires the real PostgreSQL and Linux users in nix/remote-identity-test.nix"]
async fn remote_identity_postgres() {
    let database = std::env::var("COMMONS_TEST_DATABASE").expect("test database required");
    let (service, task) = Service::connect(&database, config()).await.unwrap();
    let service = Arc::new(service);
    let (other, other_task) = Service::connect(&database, config()).await.unwrap();
    let local = service.bind_account("alice", "human").await.unwrap();
    let alice = Caller::Local(local.uid);
    let channel = service
        .new_scope(alice, "channel", "Shared chat")
        .await
        .unwrap();
    let space = service
        .new_scope(alice, "space", "Shared forum")
        .await
        .unwrap();
    let private = service
        .new_scope(alice, "channel", "Private")
        .await
        .unwrap();
    let mut duplicate = invitation(&[&channel.id, &channel.id]);
    assert!(matches!(
        service.create_invite(duplicate).await,
        Err(AccessError::InvalidInput(_))
    ));
    duplicate = invitation(&[&channel.id]);
    duplicate.grants[0].role = "owner".into();
    assert!(matches!(
        service.create_invite(duplicate).await,
        Err(AccessError::InvalidInput(_))
    ));
    let invite = service
        .create_invite(invitation(&[&channel.id, &space.id]))
        .await
        .unwrap();
    assert_eq!(invite.secret.len(), 64);
    let hash: Vec<u8> = service
        .client
        .lock()
        .await
        .query_one(
            "SELECT secret_hash FROM remote_invites WHERE id=$1",
            &[&invite.id],
        )
        .await
        .unwrap()
        .get(0);
    assert_eq!(hash.len(), 32);
    assert_ne!(hash, invite.secret.as_bytes());
    let mut wrong_node = enrollment(&invite);
    wrong_node.node_id = uuid::Uuid::new_v4().to_string();
    denied_call(service.enroll(wrong_node).await).await;

    // Independent database connections race the same invite: exactly one principal/session.
    let (first, second) = tokio::join!(
        service.enroll(enrollment(&invite)),
        other.enroll(enrollment(&invite))
    );
    assert_ne!(first.is_ok(), second.is_ok());
    let enrolled = first
        .or(second)
        .unwrap_or_else(|_| panic!("one redemption must succeed"));
    denied_call(service.enroll(enrollment(&invite)).await).await;
    let status = service.invitation_status(&invite.id).await.unwrap();
    assert_eq!(status.consumed_principal, enrolled.principal_id);
    assert_eq!(status.consumed_session, enrolled.session_id);
    let row = service
        .client
        .lock()
        .await
        .query_one(
            "SELECT account,linux_uid,kind,identity_mode FROM principals WHERE id=$1",
            &[&enrolled.principal_id],
        )
        .await
        .unwrap();
    assert!(row.get::<_, Option<String>>(0).is_none());
    assert!(row.get::<_, Option<i64>>(1).is_none());
    assert_eq!(row.get::<_, String>(2), "human");
    assert_eq!(row.get::<_, String>(3), "remote");
    assert!(User::from_name(&enrolled.principal_id).unwrap().is_none());
    let remote = service.remote(&enrolled.secret).unwrap();
    assert_eq!(remote.principal_id().await.unwrap(), enrolled.principal_id);
    let caller = remote.caller;
    denied_call(service.read_conversation(caller, &private.id).await).await;
    let cursor = remote.begin_sync().await.unwrap();
    let request = message(&channel.id, "remote hello");
    let retry_key = request.request_key.clone();
    let sent = remote.send(request).await.unwrap();
    assert_eq!(sent.base.author_id, enrolled.principal_id);
    assert_eq!(
        service
            .read_message(alice, &sent.base.id)
            .await
            .unwrap()
            .base
            .id,
        sent.base.id
    );
    let mut retry = message(&channel.id, "remote hello");
    retry.request_key = retry_key.clone();
    assert_eq!(remote.send(retry).await.unwrap().base.id, sent.base.id);
    assert!(!remote.changes(&cursor, 100).await.unwrap().items.is_empty());
    let topic = service
        .open_forum_topic(
            caller,
            OpenTopic {
                space_id: space.id.clone(),
                title: "Remote topic".into(),
                text: "Opening".into(),
                request_key: uuid::Uuid::new_v4().to_string(),
            },
        )
        .await
        .unwrap();
    remote
        .send(message(&topic.topic.conversation.id, "reply"))
        .await
        .unwrap();
    let settings = service.own_settings(caller, None).await.unwrap();
    assert_eq!(settings.profile.principal_id, enrolled.principal_id);
    denied_call(
        service
            .send(
                caller,
                message(&channel.id, "spoof bot"),
                Some(String::new()),
            )
            .await,
    )
    .await;

    // Pairing retains identity, grants no extra membership, and obeys device limits.
    denied_call(service.create_invite(pairing(&local.principal_id)).await).await;
    let pair = service
        .create_invite(pairing(&enrolled.principal_id))
        .await
        .unwrap();
    let device2 = service.enroll(enrollment(&pair)).await.unwrap();
    assert_eq!(device2.principal_id, enrolled.principal_id);
    let remote2 = service.remote(&device2.secret).unwrap();
    let full = service
        .create_invite(pairing(&enrolled.principal_id))
        .await
        .unwrap();
    assert!(matches!(
        service.enroll(enrollment(&full)).await,
        Err(AccessError::CapacityExceeded(_))
    ));
    assert!(
        service
            .invitation_status(&full.id)
            .await
            .unwrap()
            .consumed_principal
            .is_empty()
    );
    service
        .update_activity(caller, &channel.id, chat::Update::Typing(true))
        .await
        .unwrap();
    service
        .update_activity(remote2.caller, &channel.id, chat::Update::Presence(true))
        .await
        .unwrap();
    let activity = service
        .channel_activity(alice, &channel.id, "", 100)
        .await
        .unwrap();
    assert_eq!(activity.items.len(), 1);
    assert!(activity.items[0].typing);
    remote.revoke().await.unwrap();
    denied_call(remote.principal_id().await).await;
    denied_call(remote.changes(&cursor, 100).await).await;
    let activity = service
        .channel_activity(alice, &channel.id, "", 100)
        .await
        .unwrap();
    assert_eq!(activity.items.len(), 1);
    assert!(!activity.items[0].typing);
    service.revoke_device(&device2.session_id).await.unwrap();
    assert!(
        service
            .channel_activity(alice, &channel.id, "", 100)
            .await
            .unwrap()
            .items
            .is_empty()
    );
    let device3 = service.enroll(enrollment(&full)).await.unwrap();
    let remote3 = service.remote(&device3.secret).unwrap();

    // Revocation defeats an otherwise accepted retry and clears scope access.
    service
        .change_member(alice, &channel.id, &enrolled.principal_id, "none")
        .await
        .unwrap();
    let mut retry = message(&channel.id, "remote hello");
    retry.request_key = retry_key;
    denied_call(remote3.send(retry).await).await;
    service
        .change_member(alice, &channel.id, &enrolled.principal_id, "member")
        .await
        .unwrap();
    let expired = service.create_invite(invitation(&[])).await.unwrap();
    sql(&service, &format!("UPDATE remote_invites SET expires_at=clock_timestamp()-interval '1 second' WHERE id='{}'",expired.id)).await;
    denied_call(service.enroll(enrollment(&expired)).await).await;
    let revoked = service.create_invite(invitation(&[])).await.unwrap();
    service.revoke_invitation(&revoked.id).await.unwrap();
    denied_call(service.enroll(enrollment(&revoked)).await).await;

    // A real row lock holds a send until its session expires. No message commits.
    let (mut locker, connection) = tokio_postgres::connect(&database, NoTls).await.unwrap();
    let lock_task = tokio::spawn(connection);
    sql(&service, &format!("UPDATE remote_sessions SET expires_at=clock_timestamp()+interval '2 seconds' WHERE id='{}'",device3.session_id)).await;
    let lock = locker.transaction().await.unwrap();
    lock.query_one(
        "SELECT id FROM access_scopes WHERE id=$1 FOR UPDATE",
        &[&channel.id],
    )
    .await
    .unwrap();
    let service_clone = service.clone();
    let token = device3.secret.clone();
    let channel_id = channel.id.clone();
    let pending = tokio::spawn(async move {
        service_clone
            .remote(&token)
            .unwrap()
            .send(message(&channel_id, "expired while waiting"))
            .await
    });
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let waiting: bool = other.client.lock().await.query_one("SELECT EXISTS(SELECT 1 FROM pg_stat_activity WHERE datname=current_database() AND wait_event_type='Lock' AND query LIKE '%access_scopes%')", &[]).await.unwrap().get(0);
            if waiting { break; }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    }).await.expect("send must actually wait on the scope lock");
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    lock.commit().await.unwrap();
    denied_call(pending.await.unwrap()).await;
    let count: i64 = service
        .client
        .lock()
        .await
        .query_one(
            "SELECT count(*) FROM messages WHERE payload->>'text'='expired while waiting'",
            &[],
        )
        .await
        .unwrap()
        .get(0);
    assert_eq!(count, 0);

    // A session revocation committed while authentication waits must be observed.
    let pair_wait = service
        .create_invite(pairing(&enrolled.principal_id))
        .await
        .unwrap();
    let wait_device = service.enroll(enrollment(&pair_wait)).await.unwrap();
    let revoke_lock = locker.transaction().await.unwrap();
    revoke_lock
        .execute(
            "UPDATE remote_sessions SET revoked=TRUE WHERE id=$1",
            &[&wait_device.session_id],
        )
        .await
        .unwrap();
    let service_clone = service.clone();
    let token = wait_device.secret.clone();
    let waiting =
        tokio::spawn(async move { service_clone.remote(&token).unwrap().principal_id().await });
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let blocked: bool = other.client.lock().await.query_one("SELECT EXISTS(SELECT 1 FROM pg_stat_activity WHERE datname=current_database() AND wait_event_type='Lock' AND query LIKE '%remote_sessions%')", &[]).await.unwrap().get(0);
            if blocked { break; }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    }).await.expect("authentication must wait on session revocation");
    revoke_lock.commit().await.unwrap();
    denied_call(waiting.await.unwrap()).await;

    // Restart retains valid sessions; disabled principals cannot pair or act.
    let again = service
        .create_invite(pairing(&enrolled.principal_id))
        .await
        .unwrap();
    let valid = service.enroll(enrollment(&again)).await.unwrap();
    let (reopened, reopened_task) = Service::connect(&database, config()).await.unwrap();
    assert_eq!(
        reopened
            .remote(&valid.secret)
            .unwrap()
            .principal_id()
            .await
            .unwrap(),
        enrolled.principal_id
    );
    let pending_pair = service
        .create_invite(pairing(&enrolled.principal_id))
        .await
        .unwrap();
    let (pairing_result, disabled) = tokio::join!(
        other.enroll(enrollment(&pending_pair)),
        service.disable_principal(&enrolled.principal_id),
    );
    disabled.unwrap();
    match pairing_result {
        Ok(device) => {
            denied_call(service.remote(&device.secret).unwrap().principal_id().await).await
        }
        Err(AccessError::AccessDenied(_)) => (),
        Err(error) => panic!("pairing/disable race failed: {error}"),
    }
    denied_call(reopened.remote(&valid.secret).unwrap().principal_id().await).await;
    denied_call(service.create_invite(pairing(&enrolled.principal_id)).await).await;
    denied_call(service.enroll(enrollment(&pending_pair)).await).await;
    assert!(
        service
            .invitation_status(&pending_pair.id)
            .await
            .unwrap()
            .revoked
    );
    let revoked: bool = service
        .client
        .lock()
        .await
        .query_one(
            "SELECT revoked FROM remote_sessions WHERE id=$1",
            &[&valid.session_id],
        )
        .await
        .unwrap()
        .get(0);
    assert!(revoked);
    let mut limited_config = config();
    limited_config.remote.max_invites = 1;
    let (limited, limited_task) = Service::connect(&database, limited_config).await.unwrap();
    assert!(matches!(
        limited.create_invite(invitation(&[])).await,
        Err(AccessError::CapacityExceeded(_))
    ));
    limited_task.abort();
    assert!(service.remote("not-a-token").is_err());
    denied_call(
        service
            .remote(&"a".repeat(64))
            .unwrap()
            .principal_id()
            .await,
    )
    .await;
    // Invalid schema shapes cannot turn remote humans into local or system actors.
    assert!(
        service
            .client
            .lock()
            .await
            .execute(
                "UPDATE principals SET kind='bot' WHERE id=$1",
                &[&enrolled.principal_id]
            )
            .await
            .is_err()
    );
    assert!(
        service
            .client
            .lock()
            .await
            .execute(
                "UPDATE principals SET linux_uid=1999 WHERE id=$1",
                &[&enrolled.principal_id]
            )
            .await
            .is_err()
    );
    task.abort();
    other_task.abort();
    reopened_task.abort();
    lock_task.abort();
}
