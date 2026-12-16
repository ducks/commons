use crate::{Caller, Service, access, chat, forum, settings};
use axum::{
    Router,
    body::to_bytes,
    extract::{Request, State},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use commons_collaboration_api::{network::*, *};
use hyper_util::{
    rt::{TokioIo, TokioTimer},
    service::TowerToHyperService,
};
use std::{
    net::SocketAddr,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    net::TcpListener,
    sync::{Mutex, Semaphore},
    task::JoinSet,
};

#[derive(Clone, Debug, clap::Args)]
pub struct GatewayConfig {
    #[arg(long)]
    pub http_listen: Option<SocketAddr>,
    #[arg(long, default_value_t=1048576, value_parser=clap::value_parser!(u32).range(1024..=67108864))]
    pub http_max_request_bytes: u32,
    #[arg(long, default_value_t=8388608, value_parser=clap::value_parser!(u32).range(65536..=67108864))]
    pub http_max_response_bytes: u32,
    #[arg(long, default_value_t=100, value_parser=clap::value_parser!(u32).range(1..=1000))]
    pub http_max_page_size: u32,
    #[arg(long, default_value_t=10, value_parser=clap::value_parser!(u32).range(1..=120))]
    pub http_timeout_seconds: u32,
    #[arg(long, default_value_t=128, value_parser=clap::value_parser!(u32).range(1..=4096))]
    pub http_max_connections: u32,
    #[arg(long, default_value_t=32, value_parser=clap::value_parser!(u32).range(1..=1024))]
    pub http_max_concurrent_requests: u32,
    #[arg(long, default_value_t=6000, value_parser=clap::value_parser!(u32).range(1..=1000000))]
    pub http_requests_per_minute: u32,
    #[arg(long, default_value_t=60, value_parser=clap::value_parser!(u32).range(1..=10000))]
    pub http_enrollments_per_minute: u32,
}
impl GatewayConfig {
    pub fn validate(&self, service: &Service) -> Result<(), &'static str> {
        if self
            .http_listen
            .is_some_and(|addr| !addr.ip().is_loopback() || addr.port() == 0)
        {
            return Err("HTTP listener must use a nonzero loopback port behind TLS");
        }
        if !(1024..=67108864).contains(&self.http_max_request_bytes)
            || !(65536..=67108864).contains(&self.http_max_response_bytes)
            || !(1..=1000).contains(&self.http_max_page_size)
            || !(1..=120).contains(&self.http_timeout_seconds)
            || !(1..=4096).contains(&self.http_max_connections)
            || !(1..=1024).contains(&self.http_max_concurrent_requests)
            || !(1..=1000000).contains(&self.http_requests_per_minute)
            || !(1..=10000).contains(&self.http_enrollments_per_minute)
            || (self.http_max_response_bytes as usize) < service.max_message_bytes * 12 + 16384
        {
            return Err(
                "invalid HTTP limits; response budget must fit an escaped message plus metadata",
            );
        }
        Ok(())
    }
}
struct Window {
    since: Instant,
    requests: u32,
    enrollments: u32,
}
struct Gateway {
    service: Service,
    config: GatewayConfig,
    requests: Semaphore,
    rate: Mutex<Window>,
}
impl Gateway {
    fn limits(&self) -> Limits {
        let available = self.config.http_max_response_bytes - 4096;
        let page = self
            .config
            .http_max_page_size
            .min(self.service.max_page_size)
            .min(available / 8192);
        Limits {
            max_request_bytes: self.config.http_max_request_bytes,
            max_response_bytes: self.config.http_max_response_bytes,
            max_page_size: page,
            // payload_json is itself JSON inside an envelope; budget both escaping layers.
            max_message_page_size: page
                .min(available / (self.service.max_message_bytes as u32 * 12 + 8192)),
            max_event_batch: page.min(self.service.max_event_batch),
            max_message_bytes: self.service.max_message_bytes as u32,
            request_timeout_seconds: self.config.http_timeout_seconds,
            max_connections: self.config.http_max_connections,
            max_concurrent_requests: self.config.http_max_concurrent_requests,
            requests_per_minute: self.config.http_requests_per_minute,
            enrollments_per_minute: self.config.http_enrollments_per_minute,
        }
    }
    fn json(&self, value: impl serde::Serialize) -> Response {
        match serde_json::to_vec(&value) {
            Ok(bytes) if bytes.len() <= self.config.http_max_response_bytes as usize => {
                ([(header::CONTENT_TYPE, "application/json")], bytes).into_response()
            }
            Ok(_) => failure(
                StatusCode::PAYLOAD_TOO_LARGE,
                ErrorCode::ResponseTooLarge,
                "response exceeds configured limit",
            ),
            Err(_) => unavailable(),
        }
    }
}
fn failure(status: StatusCode, code: ErrorCode, message: &str) -> Response {
    (
        status,
        axum::Json(ErrorResponse {
            code,
            message: message.into(),
        }),
    )
        .into_response()
}
fn unavailable() -> Response {
    failure(
        StatusCode::SERVICE_UNAVAILABLE,
        ErrorCode::Unavailable,
        "service unavailable",
    )
}
fn unauthorized() -> Response {
    let mut response = failure(
        StatusCode::UNAUTHORIZED,
        ErrorCode::Unauthenticated,
        "valid device session required",
    );
    response.headers_mut().insert(
        header::WWW_AUTHENTICATE,
        "Bearer realm=\"commons\"".parse().expect("static header"),
    );
    response
}
fn domain_error(error: AccessError) -> Response {
    let (status, code, message) = match error {
        AccessError::AccessDenied(_) => (
            StatusCode::FORBIDDEN,
            ErrorCode::AccessDenied,
            "resource unavailable",
        ),
        AccessError::InvalidInput(_) => (
            StatusCode::BAD_REQUEST,
            ErrorCode::InvalidInput,
            "invalid operation input",
        ),
        AccessError::InvalidCursor(_) => (
            StatusCode::BAD_REQUEST,
            ErrorCode::InvalidCursor,
            "invalid cursor",
        ),
        AccessError::Conflict(_) => (
            StatusCode::CONFLICT,
            ErrorCode::Conflict,
            "revision or request conflict",
        ),
        AccessError::TopicClosed(_) => {
            (StatusCode::CONFLICT, ErrorCode::TopicClosed, "topic closed")
        }
        AccessError::ResyncRequired(_) => (
            StatusCode::CONFLICT,
            ErrorCode::ResyncRequired,
            "rebuild current authorized state",
        ),
        AccessError::CapacityExceeded(_) => (
            StatusCode::CONFLICT,
            ErrorCode::CapacityExceeded,
            "configured capacity reached",
        ),
        _ => return unavailable(),
    };
    failure(status, code, message)
}
async fn boundary(State(state): State<Arc<Gateway>>, request: Request, next: Next) -> Response {
    let mut response = bounded(&state, request, next).await;
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        "no-store".parse().expect("static header"),
    );
    response.headers_mut().insert(
        "x-content-type-options",
        "nosniff".parse().expect("static header"),
    );
    response
}
async fn bounded(state: &Gateway, request: Request, next: Next) -> Response {
    let mut window = state.rate.lock().await;
    if window.since.elapsed() >= Duration::from_secs(60) {
        *window = Window {
            since: Instant::now(),
            requests: 0,
            enrollments: 0,
        };
    }
    let enroll = request.uri().path() == "/v1/enroll";
    if window.requests >= state.config.http_requests_per_minute
        || (enroll && window.enrollments >= state.config.http_enrollments_per_minute)
    {
        let mut response = failure(
            StatusCode::TOO_MANY_REQUESTS,
            ErrorCode::RateLimited,
            "node request rate exceeded",
        );
        response
            .headers_mut()
            .insert(header::RETRY_AFTER, "60".parse().expect("static header"));
        return response;
    }
    window.requests += 1;
    window.enrollments += u32::from(enroll);
    drop(window);
    if request.headers().contains_key(header::ORIGIN)
        || request.headers().contains_key(header::COOKIE)
    {
        return failure(
            StatusCode::FORBIDDEN,
            ErrorCode::AccessDenied,
            "native bearer clients only",
        );
    }
    if request.uri().query().is_some() {
        return failure(
            StatusCode::BAD_REQUEST,
            ErrorCode::InvalidInput,
            "query parameters are not supported",
        );
    }
    let Ok(_permit) = state.requests.try_acquire() else {
        return unavailable();
    };
    match tokio::time::timeout(
        Duration::from_secs(u64::from(state.config.http_timeout_seconds)),
        next.run(request),
    )
    .await
    {
        Ok(response) => response,
        Err(_) => failure(
            StatusCode::GATEWAY_TIMEOUT,
            ErrorCode::Timeout,
            "request timed out; mutation outcome may be uncertain",
        ),
    }
}
async fn discover(State(state): State<Arc<Gateway>>) -> Response {
    let client = state.service.client.lock().await;
    let Ok(row) = client
        .query_one(
            "SELECT node_id::text,community_id::text FROM node_identity",
            &[],
        )
        .await
    else {
        return unavailable();
    };
    let mut capabilities = vec![
        "chat",
        "forum",
        "profiles",
        "settings",
        "durable_changes",
        "message_windows",
        "timezones",
    ];
    if !state.service.chat_config.disable_activity {
        capabilities.push("presence");
    }
    state.json(NodeDiscovery {
        node_id: row.get(0),
        community_id: row.get(1),
        protocol_version: PROTOCOL_VERSION,
        capabilities: capabilities.into_iter().map(String::from).collect(),
        limits: state.limits(),
    })
}
async fn decode<T: serde::de::DeserializeOwned>(
    state: &Gateway,
    request: Request,
) -> Result<T, Response> {
    let content_type = request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok());
    if !content_type.is_some_and(|value| {
        value
            .split(';')
            .next()
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("application/json"))
    }) || request.headers().contains_key(header::CONTENT_ENCODING)
    {
        return Err(failure(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            ErrorCode::UnsupportedMediaType,
            "uncompressed application/json required",
        ));
    }
    let body = to_bytes(
        request.into_body(),
        state.config.http_max_request_bytes as usize,
    )
    .await
    .map_err(|_| {
        failure(
            StatusCode::PAYLOAD_TOO_LARGE,
            ErrorCode::PayloadTooLarge,
            "request exceeds configured limit",
        )
    })?;
    serde_json::from_slice(&body).map_err(|_| {
        failure(
            StatusCode::BAD_REQUEST,
            ErrorCode::InvalidInput,
            "invalid JSON request",
        )
    })
}
async fn authenticate(
    state: &Gateway,
    headers: &axum::http::HeaderMap,
) -> Result<Caller, Response> {
    let mut values = headers.get_all(header::AUTHORIZATION).iter();
    let header = values
        .next()
        .and_then(|value| value.to_str().ok())
        .ok_or_else(unauthorized)?;
    if values.next().is_some() {
        return Err(unauthorized());
    }
    let (scheme, token) = header.split_once(' ').ok_or_else(unauthorized)?;
    if !scheme.eq_ignore_ascii_case("Bearer") {
        return Err(unauthorized());
    }
    let remote = state.service.remote(token).map_err(|_| unauthorized())?;
    match remote.principal_id().await {
        Ok(_) => Ok(remote.caller),
        Err(AccessError::AccessDenied(_)) => Err(unauthorized()),
        Err(_) => Err(unavailable()),
    }
}
async fn enroll(State(state): State<Arc<Gateway>>, request: Request) -> Response {
    let request = match decode::<Enrollment>(&state, request).await {
        Ok(request) => request,
        Err(response) => return response,
    };
    match state.service.enroll(request).await {
        Ok(session) => state.json(session),
        Err(AccessError::AccessDenied(_)) => unauthorized(),
        Err(error) => domain_error(error),
    }
}
async fn operation(State(state): State<Arc<Gateway>>, request: Request) -> Response {
    let caller = match authenticate(&state, request.headers()).await {
        Ok(caller) => caller,
        Err(response) => return response,
    };
    let request = match decode::<Operation>(&state, request).await {
        Ok(request) => request,
        Err(response) => return response,
    };
    match state.dispatch(caller, request).await {
        Ok(response) => state.json(response),
        Err(error) => {
            if matches!(error, AccessError::AccessDenied(_)) {
                let client = state.service.client.lock().await;
                match state.service.actor_with(&*client, caller).await {
                    Err(zbus::fdo::Error::AccessDenied(_)) => return unauthorized(),
                    Err(_) => return unavailable(),
                    Ok(_) => (),
                }
            }
            domain_error(error)
        }
    }
}
async fn revoke(State(state): State<Arc<Gateway>>, request: Request) -> Response {
    let caller = match authenticate(&state, request.headers()).await {
        Ok(caller) => caller,
        Err(response) => return response,
    };
    let remote = crate::remote::RemoteClient {
        service: &state.service,
        caller,
    };
    match remote.revoke().await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(AccessError::AccessDenied(_)) => unauthorized(),
        Err(error) => domain_error(error),
    }
}
fn router(state: Arc<Gateway>) -> Router {
    Router::new()
        .route("/v1/node", get(discover))
        .route("/v1/enroll", post(enroll))
        .route("/v1/operations", post(operation))
        .route("/v1/session", delete(revoke))
        .fallback(|| async {
            failure(
                StatusCode::NOT_FOUND,
                ErrorCode::NotFound,
                "unknown endpoint",
            )
        })
        .method_not_allowed_fallback(|| async {
            failure(
                StatusCode::METHOD_NOT_ALLOWED,
                ErrorCode::MethodNotAllowed,
                "method not allowed",
            )
        })
        .layer(middleware::from_fn_with_state(state.clone(), boundary))
        .with_state(state)
}

pub async fn serve(
    listener: TcpListener,
    service: Service,
    config: GatewayConfig,
) -> std::io::Result<()> {
    config.validate(&service).map_err(std::io::Error::other)?;
    if !listener.local_addr()?.ip().is_loopback() {
        return Err(std::io::Error::other("HTTP listener must be loopback"));
    }
    let connections = Arc::new(Semaphore::new(config.http_max_connections as usize));
    let deadline = Duration::from_secs(u64::from(config.http_timeout_seconds));
    let state = Arc::new(Gateway {
        service,
        requests: Semaphore::new(config.http_max_concurrent_requests as usize),
        config,
        rate: Mutex::new(Window {
            since: Instant::now(),
            requests: 0,
            enrollments: 0,
        }),
    });
    let router = router(state);
    let mut tasks = JoinSet::new();
    loop {
        while let Some(result) = tasks.try_join_next() {
            if result.is_err() {
                eprintln!("HTTP connection task failed");
            }
        }
        let permit = connections
            .clone()
            .acquire_owned()
            .await
            .map_err(std::io::Error::other)?;
        let (stream, _) = listener.accept().await?;
        let router = router.clone();
        tasks.spawn(async move {
            let _permit = permit;
            let mut builder = hyper::server::conn::http1::Builder::new();
            let connection = builder
                .timer(TokioTimer::new())
                .header_read_timeout(deadline)
                .max_headers(32)
                .max_buf_size(16384)
                .keep_alive(false)
                .serve_connection(TokioIo::new(stream), TowerToHyperService::new(router));
            // Bound slow response readers too, after the handler has returned its body.
            let result = tokio::time::timeout(deadline + Duration::from_secs(5), connection).await;
            // Malformed, timed-out and closed client connections are expected and
            // must not log headers, URIs or credentials. Internal handler errors are static.
            if matches!(result, Ok(Err(error)) if error.is_user()) {
                eprintln!("HTTP handler failed");
            }
        });
    }
}

impl Gateway {
    async fn dispatch(
        &self,
        caller: Caller,
        request: Operation,
    ) -> Result<OperationResponse, AccessError> {
        use Operation as O;
        use OperationResponse as R;
        let service = &self.service;
        let limits = self.limits();
        let (limit, cap) = match &request {
            O::Messages { limit, .. } => (Some(*limit), limits.max_message_page_size),
            O::Changes { limit, .. } => (Some(*limit), limits.max_event_batch),
            O::Chats { limit, .. }
            | O::Spaces { limit, .. }
            | O::Topics { limit, .. }
            | O::Activity { limit, .. } => (Some(*limit), limits.max_page_size),
            _ => (None, 0),
        };
        if limit.is_some_and(|limit| limit == 0 || limit > cap) {
            return Err(access::invalid("page exceeds network limits"));
        }
        Ok(match request {
            O::Whoami {} => {
                let principal = {
                    let client = service.client.lock().await;
                    service
                        .current_with(&*client, caller)
                        .await
                        .map_err(access::identity)?
                        .principal_id
                };
                R::Whoami(service.public_profile(caller, &principal).await?)
            }
            O::Settings {} => R::Settings(service.own_settings(caller, None).await?),
            O::Options {} => R::Options(service.settings_options(caller).await?),
            O::Timezones { search } => R::Timezones(service.timezones(caller, &search).await?),
            O::Profile { id } => R::Profile(service.public_profile(caller, &id).await?),
            O::SaveProfile {
                revision,
                name,
                avatar,
            } => R::SaveProfile(
                service
                    .own_settings(
                        caller,
                        Some(settings::Update::Profile(ProfileUpdate {
                            expected_revision: revision,
                            display_name: name,
                            avatar,
                        })),
                    )
                    .await?,
            ),
            O::SavePreferences {
                revision,
                timezone,
                theme,
                level,
            } => R::SavePreferences(
                service
                    .own_settings(
                        caller,
                        Some(settings::Update::Preferences(PreferencesUpdate {
                            expected_revision: revision,
                            timezone,
                            theme,
                            notification_level: level,
                        })),
                    )
                    .await?,
            ),
            O::Chats { cursor, limit } => {
                R::Chats(service.summaries(caller, &cursor, limit).await?)
            }
            O::Spaces { cursor, limit } => R::Spaces(service.spaces(caller, &cursor, limit).await?),
            O::Topics {
                space,
                state,
                cursor,
                limit,
            } => R::Topics(
                service
                    .forum_topics(
                        caller,
                        ForumTopicQuery {
                            space_id: space,
                            state,
                            cursor,
                            limit,
                        },
                    )
                    .await?,
            ),
            O::Conversation { id } => {
                R::Conversation(service.read_conversation(caller, &id).await?)
            }
            O::Topic { id } => R::Topic(service.forum_topic(caller, &id).await?),
            O::MessageWindow {
                id,
                direction,
                anchor,
            } => R::MessageWindow(
                service
                    .message_window(
                        caller,
                        MessageWindowQuery {
                            conversation_id: id,
                            direction,
                            anchor,
                        },
                        limits.max_message_page_size,
                    )
                    .await?,
            ),
            O::Messages { id, cursor, limit } => R::Messages(
                service
                    .message_page(
                        caller,
                        MessageQuery {
                            conversation_id: id,
                            cursor,
                            limit,
                        },
                        false,
                    )
                    .await?,
            ),
            O::Message { id } => R::Message(service.read_message(caller, &id).await?),
            O::Send {
                id,
                key,
                text,
                reply,
                chat,
                mentions,
            } => {
                if !chat && !mentions.is_empty() {
                    return Err(access::invalid("mentions require chat"));
                }
                R::Send(
                    service
                        .send_with_mentions(
                            caller,
                            SendMessage {
                                conversation_id: id,
                                request_key: key,
                                text,
                                reply_to: reply,
                            },
                            None,
                            chat.then_some(mentions),
                        )
                        .await?,
                )
            }
            O::OpenTopic {
                space,
                title,
                text,
                key,
            } => R::OpenTopic(
                service
                    .open_forum_topic(
                        caller,
                        OpenTopic {
                            space_id: space,
                            title,
                            text,
                            request_key: key,
                        },
                    )
                    .await?,
            ),
            O::Edit { id, revision, text } => R::Edit(
                service
                    .change_message(
                        caller,
                        EditMessage {
                            message_id: id,
                            expected_revision: revision,
                            text,
                        },
                        false,
                    )
                    .await?,
            ),
            O::Hide { id, revision } => R::Hide(
                service
                    .change_message(
                        caller,
                        EditMessage {
                            message_id: id,
                            expected_revision: revision,
                            text: String::new(),
                        },
                        true,
                    )
                    .await?,
            ),
            O::Close {
                id,
                revision,
                closed,
            } => R::Close(
                service
                    .change_topic(caller, &id, revision, forum::TopicChange::State(closed))
                    .await?,
            ),
            O::RenameTopic {
                id,
                revision,
                title,
            } => R::RenameTopic(
                service
                    .change_topic(caller, &id, revision, forum::TopicChange::Title(title))
                    .await?,
            ),
            O::ReadPosition { id } => R::ReadPosition(service.read_state(caller, &id, None).await?),
            O::Read { id, position } => {
                R::Read(service.read_state(caller, &id, Some(position)).await?)
            }
            O::Mute {
                id,
                revision,
                muted,
            } => R::Mute(
                service
                    .conversation_preferences(caller, &id, Some((revision, muted)))
                    .await?,
            ),
            O::ConversationPreferences { id } => R::ConversationPreferences(
                service.conversation_preferences(caller, &id, None).await?,
            ),
            O::Notifications { id } => {
                R::Notifications(service.notification_summary(caller, &id).await?)
            }
            O::ShouldNotify { id } => {
                R::ShouldNotify(service.notification_decision(caller, &id).await?)
            }
            O::Activity { id, cursor, limit } => R::Activity(
                service
                    .channel_activity(caller, &id, &cursor, limit)
                    .await?,
            ),
            O::Presence { id, present } => R::Presence(
                service
                    .update_activity(caller, &id, chat::Update::Presence(present))
                    .await?,
            ),
            O::Typing { id, typing } => R::Typing(
                service
                    .update_activity(caller, &id, chat::Update::Typing(typing))
                    .await?,
            ),
            O::Begin {} => R::Begin(service.sync_start(caller).await?),
            O::Changes { cursor, limit } => {
                R::Changes(service.changes(caller, &cursor, limit).await?)
            }
            O::CreateChannel { title } => {
                R::CreateChannel(service.new_scope(caller, "channel", &title).await?)
            }
            O::CreateSpace { title } => {
                R::CreateSpace(service.new_scope(caller, "space", &title).await?)
            }
            O::SetMember { scope, id, role } => {
                R::SetMember(service.change_member(caller, &scope, &id, &role).await?)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn checked_openapi_matches_wire_types() {
        let checked: serde_json::Value = serde_json::from_str(include_str!("../api/openapi.json"))
            .expect("checked OpenAPI JSON");
        assert_eq!(
            checked,
            commons_collaboration_api::network::openapi(),
            "run make openapi after changing the contract"
        );
        fn references(value: &serde_json::Value, root: &serde_json::Value) {
            match value {
                serde_json::Value::Object(object) => {
                    if let Some(reference) = object.get("$ref").and_then(|value| value.as_str()) {
                        assert!(
                            root.pointer(
                                reference.strip_prefix('#').expect("local schema reference")
                            )
                            .is_some(),
                            "unresolved schema reference"
                        );
                    }
                    for child in object.values() {
                        references(child, root);
                    }
                }
                serde_json::Value::Array(array) => {
                    for child in array {
                        references(child, root);
                    }
                }
                _ => (),
            }
        }
        references(&checked, &checked);
    }
}
