//! The streams nodes dial back on: port tunnel connections (D-091) and
//! container shells (D-114). Each request is checked like every agent
//! request, then matched to its pending entry by node and single-use token.

use std::convert::Infallible;

use axum::body::Body;
use axum::extract::{Extension, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use futures::{StreamExt, TryStreamExt};
use tokio::sync::mpsc;

use super::AgentPeer;
use crate::state::AppState;

/// `POST /agent/v1/tunnel/{connection_id}`: the node's data stream. The
/// request body carries bytes from the node; the response body carries
/// bytes to it, for as long as the CLI side holds the connection.
pub(crate) async fn tunnel(
    State(state): State<AppState>,
    Extension(peer): Extension<AgentPeer>,
    Path(conn): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    // The same certificate checks as every agent request (revoked
    // certificates and nodes are refused).
    let from = match super::authenticated_server(&state, &peer).await {
        Ok(s) => Some(s.id),
        Err(r) => return *r,
    };

    let token = headers.get(forge_remote::tunnels::TOKEN_HEADER).and_then(|v| v.to_str().ok()).unwrap_or_default();

    let Some((tx, _tunnel)) = state.remote.tunnels.accept(&conn, from, token) else {
        return StatusCode::FORBIDDEN.into_response();
    };

    let (to_node, mut rx) = mpsc::channel::<Bytes>(forge_remote::tunnels::QUEUE);

    if tx
        .send(forge_remote::tunnels::NodeStream {
            from_node: body.into_data_stream().map_err(Into::into).boxed(),
            to_node,
        })
        .is_err()
    {
        return StatusCode::GONE.into_response();
    }

    let stream = futures::stream::poll_fn(move |cx| rx.poll_recv(cx).map(|o| o.map(Ok::<Bytes, Infallible>)));

    Response::new(Body::from_stream(stream))
}

/// `POST /agent/v1/exec/{session}`: the node's shell stream.
pub(crate) async fn exec(
    State(state): State<AppState>,
    Extension(peer): Extension<AgentPeer>,
    Path(session): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let from = match super::authenticated_server(&state, &peer).await {
        Ok(s) => Some(s.id),
        Err(r) => return *r,
    };

    let token =
        headers.get(forge_remote::container_exec::TOKEN_HEADER).and_then(|v| v.to_str().ok()).unwrap_or_default();

    let Some(tx) = state.remote.exec_streams.accept(&session, from, token) else {
        return StatusCode::FORBIDDEN.into_response();
    };

    let (to_node, mut rx) = mpsc::channel::<Bytes>(forge_remote::container_exec::QUEUE);

    if tx
        .send(forge_remote::container_exec::NodeStream {
            from_node: body.into_data_stream().map_err(Into::into).boxed(),
            to_node,
        })
        .is_err()
    {
        return StatusCode::GONE.into_response();
    }

    let stream = futures::stream::poll_fn(move |cx| rx.poll_recv(cx).map(|o| o.map(Ok::<Bytes, Infallible>)));

    Response::new(Body::from_stream(stream))
}
