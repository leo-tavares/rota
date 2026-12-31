# Maintain Rota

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

Use the [local router](#automatic-routing-from-the-terminal) to select the primary model automatically. In an interactive session, select the profile in the desktop model picker or use `/model` in the CLI. The primary agent selects the profile for each delegated task. When escalating, carry the objective, acceptance criteria, relevant paths, and the result or diagnostic that prompted the escalation.

Delegate proactively when a bounded task benefits from a lighter model, can run alongside other work, or needs an independent review for a concrete risk. Use the native explorer for a targeted read and the native worker for an isolated edit. Choose the lightest adequate profile for the assigned work and escalate when a failed check or unresolved risk warrants it. Keep one active subagent, one level of delegation, and one owner per file. Provide the question or change, relevant paths, expected verification, and a short return format. Use fresh context where supported. The main agent integrates results and owns the final checks.

The [trusted project settings](../.codex/config.toml) supply the default subagent profile and concurrent thread limit. Pass a different model and effort at launch when the task warrants it and the client supports it. When evaluating a delegated workflow, include usage from both the primary agent and the subagent. [Subagent configuration](https://learn.chatgpt.com/docs/agent-configuration/subagents)

### Automatic routing from the terminal

Run these commands from the repository root with Node.js and a signed-in Codex CLI.

```powershell
node tools/codex-route.mjs "Implemente um filtro na barra lateral"
node tools/codex-route.mjs --permission read-only "Investigue a origem desse erro de renderização"
node tools/codex-route.mjs --dry-run --permission danger-full-access "Corrija a validação do certificado TLS"
node tools/codex-route.mjs --permission danger-full-access "Implemente uma nova feature"
```

The router uses local rules for English and Portuguese task descriptions to select Luna, Terra, or Sol before opening a Codex session. A straightforward task uses one turn. When the first model reports a concrete technical blocker that deeper reasoning can address, the router resumes the same CLI session with the next model once. It displays the profile and reported token usage for each turn. [Codex non-interactive mode](https://learn.chatgpt.com/docs/non-interactive-mode)

`--permission` accepts `read-only`, `workspace-write` (the default), or `danger-full-access`. Full access removes sandbox isolation, and the router disables approval prompts for every run. Use it only when you intend Codex to act without those limits. The existing `--read-only` flag remains an alias for `--permission read-only`. `--dry-run` shows both the model and permission selection without running Codex. Runs save normal Codex CLI session history and coordinate model escalation with subagents disabled. Use `--codex <path-to-codex.exe>` for a custom CLI location.

Run the [AI benchmarks](../benchmarks/README.md) on demand to compare meaningful changes in the repo structure or Codex workflow. Use the focused Rust checks above for routine validation.
