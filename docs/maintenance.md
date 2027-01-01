# Maintain Rota

Read the [architecture rules](architecture-rules.md) for the responsibilities, boundaries, and extension points of each layer.

## Code map

| Task | Start here | Focused check |
| --- | --- | --- |
| Collection tree and inherited settings | `src/model/collections.rs`, `src/model/environments.rs`, `src/collections/` | `cargo test --locked --test request` |
| Request fields, variables, and auth | `src/request.rs` for preparation, `src/request/input.rs` for paste and validation, `src/request/auth.rs` for origin approvals, `src/template.rs` for expansion | `cargo test --locked --test request` |
| HTTP, TLS, and proxy | `src/request/proxy.rs` for settings, `src/transport/connection.rs` for CONNECT and TLS, `src/transport/body.rs` for framing and streaming | `cargo test --locked --test transport` and `cargo test --locked --lib transport::tls_tests` for proxy or TLS changes |
| Send, cancel, and display results | `src/app/requests.rs` coordinates jobs. `src/app/layout.rs` connects the editor and viewer. | `cargo test --locked --bin rota` and `cargo test --locked --test transport` |
| Response formats and search | `src/response.rs` dispatches formats, `src/response/entity.rs` handles decoding, and `src/viewer/` renders and searches previews | `cargo test --locked --test response` |
| Workspace and sharing | `src/workspace.rs` for local persistence, `src/sharing.rs` for import and export, `src/sharing/redaction.rs` for masking | `cargo test --locked --test sharing` |
| Layout, controls, and dialogs | `src/app/layout.rs`, `src/editor/`, `src/dialogs/`, and `src/theme.rs` | `cargo test --locked --bin rota` and `cargo run --locked` |

Follow the entry point into its submodule. Start with a symbol search using `rg -n` and read the matching functions and tests. Use `git diff --stat` before inspecting a large patch. For a noisy check, keep the first actionable diagnostic and the test summary. Add files to context when the call path or a failing check points to them.

## Model routing

| Work | Starting profile |
| --- | --- |
| Clear fixes, documentation, and focused tests | Luna, `high` |
| Debugging across related files or a moderate change within one subsystem | Terra, `high` |
| Changes spanning subsystems, stored data, or credential and TLS behavior | Sol, `xhigh` |
| A complex investigation still blocked after a focused Sol attempt | Astra, `medium` |

Use Luna at `low` for mechanical edits with a direct check. For cross-subsystem work with a clear implementation and verification path, start Sol at `high`. Reserve `xhigh` for unclear interactions or substantial compatibility risks. [Reasoning effort](https://learn.chatgpt.com/docs/models#choose-a-model)

In an interactive session, select the profile in the desktop model picker or use `/model` in the CLI.

Run the [AI benchmarks](../benchmarks/README.md) on demand to compare meaningful changes in the repo structure or Codex workflow. Use the focused Rust checks above for routine validation.
