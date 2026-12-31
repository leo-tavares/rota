mod body;
mod connection;

use std::{
    io,
    time::{Duration, Instant},
};

use hyper::{
    Request, Uri,
    body::Body,
    header::{self, HeaderValue},
};
use tokio_native_tls::TlsConnector;

use crate::request::Prepared;

use body::{Upload, frame_upload, read_reply};
use connection::{connect, handshake};

pub const PREVIEW_LIMIT: usize = 512 * 1024;
const TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug)]
pub struct Reply {
    pub status: u16,
    pub reason: String,
    pub headers: Vec<(String, String)>,
    pub data: Vec<u8>,
    pub elapsed: Duration,
    pub truncated: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Message(String),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Http(#[from] hyper::Error),
    #[error(transparent)]
    Request(#[from] hyper::http::Error),
}

pub async fn send(request: Prepared) -> Result<Reply, Error> {
    send_with(request, None).await
}

async fn send_with(request: Prepared, connector: Option<&TlsConnector>) -> Result<Reply, Error> {
    let start = Instant::now();
    tokio::time::timeout(TIMEOUT, perform(request, start, connector))
        .await
        .map_err(|_| message("Request timed out after 30 seconds."))?
}

async fn perform(
    request: Prepared,
    start: Instant,
    connector: Option<&TlsConnector>,
) -> Result<Reply, Error> {
    let (stream, forward) = connect(&request, connector).await?;
    let uri = if forward {
        request.url.as_str()
    } else {
        &request.target
    };
    let uri: Uri = uri
        .parse()
        .map_err(|_| message("Invalid request target."))?;
    let mut outgoing = Request::builder()
        .method(request.method.clone())
        .uri(uri)
        .body(Upload::open(request.payload).await?)?;
    let size = outgoing.body().size_hint().exact().unwrap_or(0);
    *outgoing.headers_mut() = request.headers;
    let has_body = !matches!(outgoing.body(), Upload::None);
    frame_upload(outgoing.headers_mut(), &request.method, size, has_body)?;
    if forward && let Some(authorization) = request.proxy.and_then(|proxy| proxy.authorization) {
        outgoing
            .headers_mut()
            .insert(header::PROXY_AUTHORIZATION, authorization);
    }
    outgoing
        .headers_mut()
        .entry(header::ACCEPT_ENCODING)
        .or_insert(HeaderValue::from_static("identity"));
    let (mut sender, _driver) = handshake(stream).await?;
    let response = sender.send_request(outgoing).await?;
    read_reply(response, start).await
}

fn message(text: impl Into<String>) -> Error {
    Error::Message(text.into())
}

#[cfg(test)]
mod tls_tests;
