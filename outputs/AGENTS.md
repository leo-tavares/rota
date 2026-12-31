# Rota development

Rota is a Windows 11 desktop HTTP client written in Rust. Use US English in the app and project docs. Keep interface labels concise.

| Task | Start in | Focused test |
| --- | --- | --- |
| Collections and inherited settings | `src/model.rs`, `src/collections.rs` | `cargo test --locked --test request` |
| Request input, variables and auth approvals | `src/request.rs`, `src/template.rs`, `src/editor.rs` | `cargo test --locked --test request` |
| HTTP, TLS, proxies and cancellation | `src/transport.rs` | `cargo test --locked --test transport` |
| Response formats, search and selection | `src/response.rs`, `src/viewer.rs` | `cargo test --locked --test response` |
| Workspace and portable exports | `src/workspace.rs`, `src/sharing.rs` | `cargo test --locked --test sharing` |
| Layout, styles and dialogs | `src/app.rs`, `src/theme.rs`, `src/dialogs.rs` | `cargo run --locked` |

Start with the files in the relevant row. Run `cargo fmt --all --check`, `cargo clippy --locked --all-targets -- -D warnings`, and `cargo test --locked` before landing a cross-module change.

Use the debug profile during development. See the [README](../README.md#restart-on-save) for automatic restarts. Use `cargo build --release --locked` only for final validation before publishing a release.

Run `cargo test --locked --lib transport::tls_tests` after changing proxy or TLS behavior.

- Preserve version 1 `relay-http` exports and the account-protected `relay-dpapi` workspace at `%LOCALAPPDATA%\RelayHTTP\workspace.json`. Keep network settings and origin approvals out of portable exports.
- Recheck the scheme, host and port for generated Basic or Bearer auth. Verify TLS independently for an HTTPS proxy and an HTTPS API. Require consent for proxy Basic Auth over HTTP. Leave redirects visible to the user.
- Cap received and decompressed body previews at 512 KiB. Keep the received bytes for Hex and Base64 and use the raw response as a fallback.
