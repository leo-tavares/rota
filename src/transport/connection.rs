use std::sync::OnceLock;

use hyper::{
    Method, Request,
    client::conn::http1::{self, SendRequest},
    header,
};
use hyper_util::rt::TokioIo;
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpStream,
    task::JoinHandle,
};
use tokio_native_tls::TlsConnector;

use crate::{model::ProxyScheme, request::Prepared};

use super::{Error, body::Upload, message};

pub(super) trait Socket: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Socket for T {}
pub(super) type Connection = Box<dyn Socket>;

pub(super) async fn connect(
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

pub(super) async fn handshake(socket: Connection) -> Result<(SendRequest<Upload>, Driver), Error> {
    let (sender, connection) = http1::Builder::new()
        .title_case_headers(true)
        .handshake(TokioIo::new(socket))
        .await?;
    let task = tokio::spawn(async move {
        let _ = connection.with_upgrades().await;
    });
    Ok((sender, Driver(task)))
}

pub(super) struct Driver(JoinHandle<()>);

impl Drop for Driver {
    fn drop(&mut self) {
        self.0.abort();
    }
}
