use base64::{Engine, engine::general_purpose::STANDARD};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt, copy_bidirectional},
    net::{TcpListener, TcpStream},
    task::JoinHandle,
};
use tokio_native_tls::TlsAcceptor;

use super::*;
use crate::{
    model::{Pair, ProxyScheme, ProxySettings, State},
    request::prepare,
};

const API_CA: &[u8] = include_bytes!("../../tests/fixtures/api-root.pem");
const PROXY_CA: &[u8] = include_bytes!("../../tests/fixtures/proxy-root.pem");
const API_IDENTITY: &str = include_str!("../../tests/fixtures/api-identity.b64");
const PROXY_IDENTITY: &str = include_str!("../../tests/fixtures/proxy-identity.b64");

#[test]
fn https_proxy_and_api_certificates_are_checked_independently() {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let (api, api_task) = origin().await;
            let (proxy, proxy_task) = proxy(api).await;
            let mut state = State::initial();
            let selected = state.selected.clone();
            let request = state.node_mut(&selected).unwrap().request_mut().unwrap();
            request.url = format!("https://localhost:{api}/products");
            request
                .headers
                .push(Pair::new("Authorization", "Bearer api-value"));
            state.proxy = Some(ProxySettings {
                enabled: true,
                scheme: ProxyScheme::Https,
                host: "localhost".into(),
                port: proxy.to_string(),
                authenticate: true,
                username: "proxy-user".into(),
                password: "proxy-password".into(),
                ..Default::default()
            });
            let send =
                |connector| send_with(prepare(&state, &selected, true).unwrap(), Some(connector));

            let api_only = trust(&[API_CA]);
            let error = send(&api_only).await.unwrap_err().to_string();
            assert!(error.contains("HTTPS proxy certificate"), "{error}");
            let proxy_only = trust(&[PROXY_CA]);
            let error = send(&proxy_only).await.unwrap_err().to_string();
            assert!(error.contains("API certificate"), "{error}");
            let both = trust(&[PROXY_CA, API_CA]);
            let result = send(&both).await.unwrap();
            assert_eq!(result.status, 200);
            assert_eq!(result.data, b"ok");

            proxy_task.abort();
            api_task.abort();
        });
}

fn trust(certificates: &[&[u8]]) -> TlsConnector {
    let mut builder = native_tls::TlsConnector::builder();
    for certificate in certificates {
        builder.add_root_certificate(native_tls::Certificate::from_pem(certificate).unwrap());
    }
    TlsConnector::from(builder.build().unwrap())
}

fn acceptor(encoded: &str) -> TlsAcceptor {
    let identity = STANDARD.decode(encoded.trim()).unwrap();
    let identity = native_tls::Identity::from_pkcs12(&identity, "rota-test").unwrap();
    TlsAcceptor::from(native_tls::TlsAcceptor::new(identity).unwrap())
}

async fn origin() -> (u16, JoinHandle<()>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let acceptor = acceptor(API_IDENTITY);
    let task = tokio::spawn(async move {
        loop {
            let (socket, _) = listener.accept().await.unwrap();
            if let Ok(mut stream) = acceptor.accept(socket).await {
                let Ok(request) = read_head(&mut stream).await else {
                    continue;
                };
                assert!(
                    request.starts_with("get /products http/1.1\r\n"),
                    "{request}"
                );
                assert!(
                    request.contains("\r\nauthorization: bearer api-value\r\n"),
                    "{request}"
                );
                assert!(!request.contains("proxy-authorization:"), "{request}");
                stream
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
                    .await
                    .unwrap();
                break;
            }
        }
    });
    (port, task)
}

async fn proxy(api: u16) -> (u16, JoinHandle<()>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let acceptor = acceptor(PROXY_IDENTITY);
    let task = tokio::spawn(async move {
        loop {
            let (socket, _) = listener.accept().await.unwrap();
            let Ok(mut stream) = acceptor.accept(socket).await else {
                continue;
            };
            let Ok(request) = read_head(&mut stream).await else {
                continue;
            };
            assert!(
                request.starts_with(&format!("connect localhost:{api} http/1.1\r\n")),
                "{request}"
            );
            assert!(!request.contains("\r\nauthorization:"), "{request}");
            let auth = STANDARD
                .encode("proxy-user:proxy-password")
                .to_ascii_lowercase();
            assert!(
                request.contains(&format!("\r\nproxy-authorization: basic {auth}\r\n")),
                "{request}"
            );
            let mut upstream = TcpStream::connect(("127.0.0.1", api)).await.unwrap();
            stream
                .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
                .await
                .unwrap();
            let _ = copy_bidirectional(&mut stream, &mut upstream).await;
        }
    });
    (port, task)
}

async fn read_head(stream: &mut (impl AsyncRead + Unpin)) -> io::Result<String> {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        head.push(stream.read_u8().await?);
    }
    Ok(String::from_utf8_lossy(&head).to_ascii_lowercase())
}
