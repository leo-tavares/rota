# Rota

Rota is a Windows 11 desktop HTTP client written in Rust with egui. Use US English in the app and project docs. Keep labels and responses concise.

## Development

- Read the relevant section of the [architecture rules](docs/architecture-rules.md) before editing. Trace the actual execution path and fix the behavior in its owning layer.
- Start with the entry point and focused check in the [maintenance guide](docs/maintenance.md#code-map). Search for the relevant symbol and read the surrounding code. Keep tool output to the lines needed to act or diagnose a failure.
- Use the debug profile during development. See [restart on save](README.md#restart-on-save). Reserve release builds for final release validation.
- Run `cargo fmt --all --check`, `cargo clippy --locked --all-targets -- -D warnings`, and `cargo test --locked` before landing a cross-module change. Run `cargo test --locked --lib transport::tls_tests` after changing proxy or TLS behavior.

## Compatibility

- Preserve v1 `relay-http` exports and the account-protected `relay-dpapi` workspace at `%LOCALAPPDATA%\RelayHTTP\workspace.json`. Keep network settings and origin approvals out of portable exports.
- Recheck scheme, host, and port for generated Basic or Bearer auth. Verify HTTPS proxy and API certificates independently. Require consent for proxy Basic Auth over HTTP. Return redirects to the user.
- Cap received and decompressed previews at 512 KiB. Keep received bytes for Hex and Base64 and use the raw response as a fallback.
