use std::{
    io,
    pin::Pin,
    sync::OnceLock,
    task::{Context, Poll},
    time::{Duration, Instant},
};

use http_body_util::BodyExt;
use hyper::{
    HeaderMap, Method, Request, Response, Uri,
    body::{Body, Bytes, Frame, Incoming, SizeHint},
    client::conn::http1::{self, SendRequest},
    header::{self, HeaderValue},
};
use hyper_util::rt::TokioIo;
use tokio::{
    fs::File,
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::TcpStream,
    task::JoinHandle,
};
use tokio_native_tls::TlsConnector;

use crate::{
    model::ProxyScheme,
    request::{Payload, Prepared},
};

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

trait Socket: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Socket for T {}
type Connection = Box<dyn Socket>;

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

async fn connect(
    request: &Prepared,
    connector: Option<&TlsConnector>,
) -> Result<(Connection, bool), Error> {
    let secure = request.url.scheme() == "https";
    let Some(proxy) = &request.proxy else {
        let stream: Connection =
            Box::new(TcpStream::connect((request.host(), request.port())).await?);
        return if secure {
            Ok((tls(stream, request.host(), "API", connector).await?, false))
        } else {
            Ok((stream, false))
        };
    };

    proxy
        .check_auth()
        .map_err(|error| message(error.to_string()))?;
    let stream: Connection = Box::new(TcpStream::connect((proxy.host.as_str(), proxy.port)).await?);
    let stream = if proxy.scheme == ProxyScheme::Https {
        tls(stream, &proxy.host, "HTTPS proxy", connector).await?
    } else {
        stream
    };
    if !secure && request.method != Method::CONNECT {
        return Ok((stream, true));
    }

    let authority = request.authority();
    let mut tunnel = Request::builder()
        .method(Method::CONNECT)
        .uri(&authority)
        .header(header::HOST, &authority)
        .body(Upload::None)?;
    if let Some(authorization) = &proxy.authorization {
        tunnel
            .headers_mut()
            .insert(header::PROXY_AUTHORIZATION, authorization.clone());
    }
    let (mut sender, _driver) = handshake(stream).await?;
    let response = sender.send_request(tunnel).await?;
    if response.status() == hyper::StatusCode::PROXY_AUTHENTICATION_REQUIRED {
        return Err(message(
            "HTTP 407 · Proxy authentication required. Check your proxy username and password.",
        ));
    }
    if !response.status().is_success() {
        return Err(message(format!(
            "CONNECT tunnel failed (HTTP {}).",
            response.status().as_u16()
        )));
    }
    let stream: Connection = Box::new(TokioIo::new(hyper::upgrade::on(response).await?));
    if secure {
        Ok((tls(stream, request.host(), "API", connector).await?, false))
    } else {
        Ok((stream, false))
    }
}

async fn tls(
    stream: Connection,
    host: &str,
    endpoint: &str,
    connector: Option<&TlsConnector>,
) -> Result<Connection, Error> {
    static CONNECTOR: OnceLock<Result<TlsConnector, native_tls::Error>> = OnceLock::new();
    let connector = match connector {
        Some(connector) => connector,
        None => CONNECTOR
            .get_or_init(|| native_tls::TlsConnector::new().map(TlsConnector::from))
            .as_ref()
            .map_err(|error| message(format!("Could not initialize TLS: {error}")))?,
    };
    connector
        .connect(host, stream)
        .await
        .map(|socket| Box::new(socket) as Connection)
        .map_err(|error| {
            message(format!(
                "{endpoint} certificate or TLS handshake failed for {host}: {error}"
            ))
        })
}

async fn handshake(socket: Connection) -> Result<(SendRequest<Upload>, Driver), Error> {
    let (sender, connection) = http1::Builder::new()
        .title_case_headers(true)
        .handshake(TokioIo::new(socket))
        .await?;
    let task = tokio::spawn(async move {
        let _ = connection.with_upgrades().await;
    });
    Ok((sender, Driver(task)))
}

struct Driver(JoinHandle<()>);

impl Drop for Driver {
    fn drop(&mut self) {
        self.0.abort();
    }
}

fn frame_upload(
    headers: &mut HeaderMap,
    method: &Method,
    size: u64,
    has_body: bool,
) -> Result<(), Error> {
    let expected = size.to_string();
    let mut lengths = headers.get_all(header::CONTENT_LENGTH).iter();
    match lengths.next() {
        Some(length) if length.as_bytes() != expected.as_bytes() || lengths.next().is_some() => {
            Err(message("Content-Length must match the request body size."))
        }
        None if has_body || matches!(*method, Method::POST | Method::PUT | Method::PATCH) => {
            headers.insert(
                header::CONTENT_LENGTH,
                HeaderValue::from_str(&expected).unwrap(),
            );
            Ok(())
        }
        _ => Ok(()),
    }
}

async fn read_reply(mut response: Response<Incoming>, start: Instant) -> Result<Reply, Error> {
    let status = response.status();
    let reason = response
        .extensions()
        .get::<hyper::ext::ReasonPhrase>()
        .map(|phrase| {
            phrase
                .as_bytes()
                .iter()
                .map(|&byte| char::from(byte))
                .collect()
        })
        .unwrap_or_else(|| status.canonical_reason().unwrap_or_default().into());
    let mut data = Vec::new();
    let body = response.body_mut();
    while let Some(frame) = body.frame().await {
        if let Ok(chunk) = frame?.into_data() {
            let remaining = PREVIEW_LIMIT + 1 - data.len();
            data.extend_from_slice(&chunk[..chunk.len().min(remaining)]);
            if data.len() > PREVIEW_LIMIT {
                break;
            }
        }
    }
    let truncated = data.len() > PREVIEW_LIMIT;
    data.truncate(PREVIEW_LIMIT);
    let headers = response
        .headers()
        .iter()
        .map(|(name, value)| {
            (
                name.to_string(),
                value
                    .as_bytes()
                    .iter()
                    .map(|&byte| char::from(byte))
                    .collect(),
            )
        })
        .collect();
    Ok(Reply {
        status: status.as_u16(),
        reason,
        headers,
        data,
        elapsed: start.elapsed(),
        truncated,
    })
}

enum Upload {
    None,
    Bytes(Bytes),
    File { file: File, remaining: u64 },
}

impl Upload {
    async fn open(payload: Payload) -> Result<Self, Error> {
        Ok(match payload {
            Payload::None => Self::None,
            Payload::Bytes(content) => Self::Bytes(content.into()),
            Payload::File(path) => {
                let file = File::open(path).await?;
                let metadata = file.metadata().await?;
                if !metadata.is_file() {
                    return Err(message("Select a local file for the request body."));
                }
                Self::File {
                    file,
                    remaining: metadata.len(),
                }
            }
        })
    }
}

impl Body for Upload {
    type Data = Bytes;
    type Error = io::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        match &mut *self {
            Self::None => Poll::Ready(None),
            Self::Bytes(bytes) => {
                Poll::Ready((!bytes.is_empty()).then(|| Ok(Frame::data(std::mem::take(bytes)))))
            }
            Self::File { remaining: 0, .. } => Poll::Ready(None),
            Self::File { file, remaining } => {
                let mut chunk = [0; 32768];
                let size = (*remaining).min(chunk.len() as u64) as usize;
                let mut read = ReadBuf::new(&mut chunk[..size]);
                match Pin::new(file).poll_read(cx, &mut read) {
                    Poll::Pending => Poll::Pending,
                    Poll::Ready(Err(error)) => Poll::Ready(Some(Err(error))),
                    Poll::Ready(Ok(())) if read.filled().is_empty() => {
                        Poll::Ready(Some(Err(io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "The upload file changed while it was being sent.",
                        ))))
                    }
                    Poll::Ready(Ok(())) => {
                        *remaining -= read.filled().len() as u64;
                        Poll::Ready(Some(Ok(Frame::data(Bytes::copy_from_slice(read.filled())))))
                    }
                }
            }
        }
    }

    fn is_end_stream(&self) -> bool {
        self.size_hint().exact() == Some(0)
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact(match self {
            Self::None => 0,
            Self::Bytes(bytes) => bytes.len() as u64,
            Self::File { remaining, .. } => *remaining,
        })
    }
}

fn message(text: impl Into<String>) -> Error {
    Error::Message(text.into())
}

#[cfg(test)]
mod tls_tests;
