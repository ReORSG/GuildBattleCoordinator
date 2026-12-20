use crate::{
    coordinator::Coordinator,
    protocol::game::privateapi::RetryUnassignedGuildBattleAssignmentRequest,
    rpc::{self, Failure},
    transport::{Error, Peer, PeerCertificate, Role},
};
use axum::{
    Extension, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, Version},
    response::{IntoResponse, Response},
    routing::post,
};
use std::{collections::BTreeSet, net::SocketAddr, sync::Arc};
use tokio::sync::Mutex;

use super::config::EndpointSource;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Listener {
    listen: SocketAddr,
    certificate: String,
    private_key: String,
    client_ca: String,
    peers: Vec<PeerCertificate>,
}

#[derive(Clone)]
pub(super) struct Operations {
    pub coordinator: Arc<Mutex<Coordinator>>,
    pub endpoints: Arc<EndpointSource>,
}

pub(super) async fn serve(listener: Listener, state: Operations) -> Result<(), Error> {
    if listener
        .peers
        .iter()
        .any(|peer| peer.role != Role::Operator)
    {
        return Err("Coordinator operations require an Operator certificate allowlist".into());
    }
    let tls = crate::transport::tls_config(
        &listener.certificate,
        &listener.private_key,
        Some(&listener.client_ca),
    )
    .await?;
    let router = Router::new()
        .route(
            "/v1/operations/coordinator/RetryUnassignedGuildBattleAssignment",
            post(retry),
        )
        .fallback(|| async { Failure::NOT_FOUND })
        .layer(DefaultBodyLimit::max(rpc::MAX_BODY))
        .layer(axum::middleware::from_fn(boundary))
        .with_state(state);
    crate::transport::serve_internal(listener.listen, router, tls, listener.peers).await
}

async fn boundary(request: axum::extract::Request, next: axum::middleware::Next) -> Response {
    if request.version() != Version::HTTP_2 {
        return Failure::BAD_REQUEST.into_response();
    }
    let response = next.run(request).await;
    if response.status().is_client_error()
        && response
            .headers()
            .get(axum::http::header::CONTENT_TYPE)
            .is_none_or(|value| value.as_bytes() != b"application/x-protobuf")
    {
        let allow = response.headers().get(axum::http::header::ALLOW).cloned();
        let mut error = Failure(response.status(), 0).into_response();
        if let Some(allow) = allow {
            error.headers_mut().insert(axum::http::header::ALLOW, allow);
        }
        return error;
    }
    response
}

async fn retry(
    State(state): State<Operations>,
    Extension(peer): Extension<Peer>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, Failure> {
    if peer.role != Role::Operator {
        return Err(Failure::FORBIDDEN);
    }
    let request: RetryUnassignedGuildBattleAssignmentRequest = rpc::decode(&headers, body)?;
    if request.guild_battle_id.contains(&0) {
        return Err(Failure::BAD_REQUEST);
    }
    let ids: BTreeSet<_> = request.guild_battle_id.into_iter().collect();
    let endpoints = state
        .endpoints
        .discover()
        .await
        .map_err(|_| Failure::UNAVAILABLE)?;
    let now = super::config::unix_micros(time::OffsetDateTime::now_utc())
        .map_err(|_| Failure::UNAVAILABLE)?;
    let response = state
        .coordinator
        .lock()
        .await
        .retry_unassigned(&ids, &endpoints, now)
        .await?;
    Ok(rpc::response(response))
}
