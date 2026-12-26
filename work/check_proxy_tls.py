"""Verify proxy transport and consent using loopback servers."""
from contextlib import ExitStack
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import select
import socket
from socketserver import BaseRequestHandler, ThreadingTCPServer
import ssl
import subprocess
import sys
import tempfile
import threading
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "outputs"))
import rota


def server_certificate(directory, name, subject):
    cert, key = directory / f"{name}.pem", directory / f"{name}.key"
    openssl = Path("C:/Program Files/Git/ucrt64/bin/openssl.exe")
    subprocess.run([str(openssl), "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
                    "-keyout", str(key), "-out", str(cert), "-subj", f"/CN={name}",
                    "-config", "C:/Program Files/Git/usr/ssl/openssl.cnf",
                    "-addext", f"subjectAltName={subject}"], check=True, capture_output=True)
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(cert, key)
    return cert, context


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def reply(self, content):
        payload = json.dumps(content).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)


class Origin(Handler):
    def do_GET(self):
        self.reply(dict(host=self.headers.get("Host"), target=self.path,
                        authorization=self.headers.get("Authorization"),
                        proxy_authorization=self.headers.get("Proxy-Authorization")))


class LocalProxy(Handler):
    def do_GET(self):
        self.reply(dict(target=self.path, authorization=self.headers.get("Proxy-Authorization")))

    def do_CONNECT(self):
        self.server.tunnels.append((self.path, self.headers.get("Proxy-Authorization")))
        if self.server.stall:
            self.send_response(200)
            self.end_headers()
            self.connection.recv(1)
            self.server.stall.set()
            self.connection.recv(1)
            return
        with socket.create_connection(("127.0.0.1", self.server.origin_port), timeout=5) as origin:
            self.send_response(200)
            self.end_headers()
            peers = (self.connection, origin)
            while True:
                ready = [self.connection] if self.connection.pending() else select.select(peers, [], [], 5)[0]
                if not ready:
                    return
                for source in ready:
                    data = source.recv(65536)
                    if not data:
                        return
                    destination = origin if source is self.connection else self.connection
                    destination.sendall(data)


class LocalServer(ThreadingHTTPServer):
    def get_request(self):
        conn, address = super().get_request()
        try:
            conn.settimeout(5)
            return self.context.wrap_socket(conn, server_side=True), address
        except OSError:
            conn.close()
            raise

    def handle_error(self, *_):
        pass


class StalledHandshake(BaseRequestHandler):
    def handle(self):
        self.request.settimeout(5)
        self.request.recv(1)
        self.server.started.set()
        # Read the rest of the ClientHello and wait for the client to close the connection.
        while self.request.recv(65536):
            pass


def check_cancel(request, started):
    job, results = rota.Job(), []
    worker = threading.Thread(target=lambda: results.append(rota.perform(request, job)), daemon=True)
    worker.start()
    assert started.wait(3), "The TLS handshake did not start."
    job.cancel()
    worker.join(2)
    assert not worker.is_alive(), "The TLS handshake did not stop after cancellation."
    assert results[0].error == "Request canceled.", results[0]


def launch(scope, handler, context):
    server = LocalServer(("127.0.0.1", 0), handler)
    server.context = context
    scope.callback(server.server_close)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    scope.callback(server.shutdown)
    return server


def verify():
    with tempfile.TemporaryDirectory() as tmp, ExitStack() as scope:
        directory = Path(tmp)
        proxy_cert, proxy_tls = server_certificate(directory, "proxy", "IP:127.0.0.1")
        origin_cert, origin_tls = server_certificate(directory, "origin", "DNS:localhost")
        bundle = directory / "bundle.pem"
        bundle.write_bytes(proxy_cert.read_bytes() + origin_cert.read_bytes())
        origin = launch(scope, Origin, origin_tls)
        server = launch(scope, LocalProxy, proxy_tls)
        server.origin_port, server.tunnels, server.stall = origin.server_port, [], None
        auth = "Basic YTpi"
        proxy = rota.Proxy("127.0.0.1", server.server_port, auth, (), "https")
        request = rota.Prepared("GET", "https", "localhost", origin.server_port, "/api",
                                [("Authorization", "Bearer demo")], None, "", proxy)
        def send():
            return rota.perform(request, rota.Job())

        reply = send()
        assert "HTTPS proxy certificate" in reply.error and not server.tunnels
        with patch.dict(os.environ, {"SSL_CERT_FILE": str(proxy_cert)}):
            reply = send()
            assert "API certificate" in reply.error, reply
        assert server.tunnels[-1] == (f"localhost:{origin.server_port}", auth)
        with patch.dict(os.environ, {"SSL_CERT_FILE": str(bundle)}):
            reply = send()
            assert reply.status == 200, reply
            assert json.loads(reply.data) == dict(host=f"localhost:{origin.server_port}", target="/api",
                                                 authorization="Bearer demo", proxy_authorization=None)
            request.host = "name-mismatch.invalid"
            assert "API certificate" in send().error
            request.scheme, request.host, request.port = "http", "localhost", None
            reply = send()
            assert reply.status == 200, reply
            assert json.loads(reply.data) == dict(target="http://localhost/api", authorization=auth)
            request.scheme, request.port = "https", origin.server_port
            server.stall = threading.Event()
            check_cancel(request, server.stall)
        request.proxy = rota.Proxy("127.0.0.1", server.server_port, auth, ())
        reply = send()
        assert reply.error == rota.PLAIN_PROXY_MESSAGE and reply.status == 0
        stalled = scope.enter_context(ThreadingTCPServer(("127.0.0.1", 0), StalledHandshake))
        stalled.started = threading.Event()
        threading.Thread(target=stalled.serve_forever, daemon=True).start()
        scope.callback(stalled.shutdown)
        request.proxy = rota.Proxy("127.0.0.1", stalled.server_address[1], auth, (), "https")
        check_cancel(request, stalled.started)
    print("Passed independent TLS checks, header isolation, HTTP consent, and cancellation during both handshakes.")


if __name__ == "__main__":
    verify()
