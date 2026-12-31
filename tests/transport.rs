use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{Shutdown, TcpListener, TcpStream},
    sync::mpsc,
    thread,
    time::Duration,
};

use rota::{
    model::{BodyKind, Pair, ProxySettings, State},
    request::prepare,
    transport::{PREVIEW_LIMIT, send},
};

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap()
}

fn server(handler: impl FnOnce(TcpStream) + Send + 'static) -> (u16, thread::JoinHandle<()>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let thread = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        stream
            .set_write_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        handler(stream);
    });
    (port, thread)
}

fn incoming(stream: &mut impl Read) -> (String, Vec<String>, Vec<u8>) {
    let mut input = BufReader::new(stream);
    let mut request = String::new();
    input.read_line(&mut request).unwrap();
    let mut headers = Vec::new();
    let mut length = 0;
    loop {
        let mut header = String::new();
        if input.read_line(&mut header).unwrap() == 0 || header == "\r\n" {
            break;
        }
        let header = header.trim_end().to_ascii_lowercase();
        if let Some(value) = header.strip_prefix("content-length: ") {
            length = value.parse().unwrap();
        }
        headers.push(header);
    }
    let mut body = vec![0; length];
    input.read_exact(&mut body).unwrap();
    (request.trim_end().into(), headers, body)
}

#[test]
fn sends_custom_methods_duplicate_fields_and_file_bodies() {
    let bytes = b"\x00test payload\xff";
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(bytes).unwrap();
    let (port, server) = server(move |mut stream| {
        let (request, headers, body) = incoming(&mut stream);
        assert_eq!(request, "M-SEARCH /caf%C3%A9?q=a+b&q=%C3%A1 HTTP/1.1");
        assert_eq!(
            headers
                .iter()
                .filter(|field| field.starts_with("x-tag: "))
                .collect::<Vec<_>>(),
            &["x-tag: one", "x-tag: two"]
        );
        assert_eq!(body, bytes);
        stream.write_all(b"HTTP/1.1 201 Created\r\nX-Multi: one\r\nX-Multi: two\r\nContent-Length: 2\r\n\r\nok").unwrap();
    });
    let mut state = State::initial();
    let selected = state.selected.clone();
    let request = state.node_mut(&selected).unwrap().request_mut().unwrap();
    request.url = format!("http://127.0.0.1:{port}/café");
    request.method = "M-SEARCH".into();
    request.headers = vec![Pair::new("X-Tag", "one"), Pair::new("X-Tag", "two")];
    request.params = vec![Pair::new("q", "a b"), Pair::new("q", "á")];
    request.body_kind = BodyKind::File;
    request.file = file.path().to_str().unwrap().into();
    let reply = runtime()
        .block_on(send(prepare(&state, &selected, true).unwrap()))
        .unwrap();
    server.join().unwrap();
    assert_eq!(reply.status, 201);
    assert_eq!(reply.data, b"ok");
    assert_eq!(
        reply
            .headers
            .iter()
            .filter(|(key, _)| key == "x-multi")
            .count(),
        2
    );
}

#[test]
fn returns_redirects_and_caps_body_without_filling_memory() {
    let (port, server) = server(|mut stream| {
        let (_, _, _) = incoming(&mut stream);
        write!(
            stream,
            "HTTP/1.1 302 Found\r\nLocation: /no-follow\r\nContent-Length: {}\r\n\r\n",
            PREVIEW_LIMIT + 50
        )
        .unwrap();
        let _ = stream.write_all(&vec![b'a'; PREVIEW_LIMIT + 50]);
    });
    let mut state = State::initial();
    let selected = state.selected.clone();
    state
        .node_mut(&selected)
        .unwrap()
        .request_mut()
        .unwrap()
        .url = format!("http://127.0.0.1:{port}/");
    let reply = runtime()
        .block_on(send(prepare(&state, &selected, true).unwrap()))
        .unwrap();
    server.join().unwrap();
    assert_eq!(reply.status, 302);
    assert!(reply.truncated);
    assert_eq!(reply.data.len(), PREVIEW_LIMIT);
}

#[test]
fn plain_proxy_uses_absolute_target_and_passes_only_explicit_proxy_credentials() {
    let (port, server) = server(|mut stream| {
        let (request, headers, body) = incoming(&mut stream);
        assert_eq!(request, "POST http://api.invalid/private HTTP/1.1");
        assert!(headers.contains(&"authorization: bearer api-token".to_string()));
        assert!(headers.contains(&"proxy-authorization: basic dxnlcjpwyxnz".to_string()));
        assert_eq!(body, b"q=a+b");
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
            .unwrap();
    });
    let mut state = State::initial();
    let selected = state.selected.clone();
    let request = state.node_mut(&selected).unwrap().request_mut().unwrap();
    request.url = "http://api.invalid/private".into();
    request.method = "POST".into();
    request.headers = vec![Pair::new("Authorization", "Bearer api-token")];
    request.body_kind = BodyKind::Form;
    request.form = vec![Pair::new("q", "a b")];
    state.proxy = Some(ProxySettings {
        enabled: true,
        host: "127.0.0.1".into(),
        port: port.to_string(),
        authenticate: true,
        username: "user".into(),
        password: "pass".into(),
        ..Default::default()
    });
    assert!(prepare(&state, &selected, true).is_err());
    state.proxy.as_mut().unwrap().allow_plain_auth = true;
    let reply = runtime()
        .block_on(send(prepare(&state, &selected, true).unwrap()))
        .unwrap();
    assert_eq!(reply.status, 200);
    server.join().unwrap();
}

#[test]
fn connect_uses_authority_form_and_stops_after_response_headers() {
    let (port, server) = server(|mut stream| {
        let (request, headers, _) = incoming(&mut stream);
        assert_eq!(request, "CONNECT target.test:443 HTTP/1.1");
        assert!(headers.contains(&"host: target.test:443".into()));
        stream
            .write_all(b"HTTP/1.1 200 Tunnel established\r\n\r\n")
            .unwrap();
        stream.shutdown(Shutdown::Write).unwrap();
    });
    let mut state = State::initial();
    let selected = state.selected.clone();
    let request = state.node_mut(&selected).unwrap().request_mut().unwrap();
    request.url = format!("http://127.0.0.1:{port}");
    request.method = "CONNECT".into();
    request.target = "target.test:443".into();
    let reply = runtime()
        .block_on(send(prepare(&state, &selected, true).unwrap()))
        .unwrap();
    assert_eq!(reply.status, 200);
    assert_eq!(reply.reason, "Tunnel established");
    assert!(reply.data.is_empty());
    server.join().unwrap();
}

#[test]
fn aborting_a_request_closes_the_socket() {
    let (started, wait) = mpsc::channel();
    let (port, server) = server(move |mut stream| {
        let _ = incoming(&mut stream);
        started.send(()).unwrap();
        let closed = stream.read(&mut [0; 1]);
        assert!(
            matches!(closed, Ok(0))
                || closed.is_err_and(|e| e.kind() == std::io::ErrorKind::ConnectionReset)
        );
    });
    let mut state = State::initial();
    let selected = state.selected.clone();
    state
        .node_mut(&selected)
        .unwrap()
        .request_mut()
        .unwrap()
        .url = format!("http://127.0.0.1:{port}");
    let runtime = runtime();
    let pending = runtime.spawn(send(prepare(&state, &selected, true).unwrap()));
    wait.recv_timeout(Duration::from_secs(5)).unwrap();
    pending.abort();
    assert!(runtime.block_on(pending).unwrap_err().is_cancelled());
    server.join().unwrap();
}
