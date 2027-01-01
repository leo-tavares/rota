# Rota architecture rules

The Windows desktop binary starts in [main.rs](../src/main.rs). It owns the egui interface and calls the [library](../src/lib.rs) for the project model, HTTP, response processing, and storage. The library must stay independent of the desktop binary and egui.

Follow the [code map](maintenance.md#code-map) to find the entry point and the focused check for a change.

## Before changing code

- Trace the request or interaction from its entry point through the module that owns the behavior. Identify the relevant symbols, callers, and existing tests before editing. Confirm a proposed file by reading its implementation.
- For a bug, tie the proposed fix to code, a diagnostic, or a reproduction. If the cause remains uncertain, say what the evidence establishes and what is still unknown. Do not invent APIs, call paths, environment constraints, or test results.
- Fix the behavior in its owning layer and run it through the normal entry points. Do not add a parallel path, duplicate authoritative state, hide an error, or special-case a fixture to make a check pass.
- Report the focused checks that ran and their results. Identify checks the environment blocked. A blocked check does not authorize weakening a contract or replacing an assertion with a looser one.

## Interface and application coordination

The interface owns widgets, presentation state, accessibility, and user actions. `App` owns coordination across views, the current selection, request jobs and their results, and the timing of workspace saves.

- Route sending and cancellation through `App::start` and `App::cancel`. Preserve the request ID when handling a result. Use the existing editor commands and dialog actions where they fit.
- Notify the app of edits to persisted state through its existing change flow. Keep transient state at its existing owner. For example, the collection filter lives in `App::filter` and is rendered by the collections view.
- Do not send HTTP, construct auth headers, decode response bodies, implement tree rules, or write workspace files from a widget. Use the model, request, response, and storage entry points.

Start in [App](../src/app/mod.rs), its [request coordination](../src/app/requests.rs), or the [collections view](../src/collections/mod.rs). See the [interface checks](../src/app/tests.rs).

## Project model

`model` owns workspace state, collections and folders, request settings, environments, and inheritance.

- Use `State` operations for tree changes and the existing environment and auth source lookups for inheritance. Validate full state and portable fragments through their respective validation paths.
- Do not bypass tree validation to handle an edge case in the UI or importer. Keep network I/O, UI state, and file I/O outside the model.

See [State](../src/model.rs), the [collection tree](../src/model/collections.rs), [environment and auth inheritance](../src/model/environments.rs), and the [request and model tests](../tests/request.rs).

## Request preparation

`request::prepare` turns model state into `Prepared`. It resolves input and variables, validates the request, and applies proxy and credential policy. The app handles preparation errors and asks for user decisions.

- Use the existing preparation and approval flow. Generated Basic and Bearer credentials require the existing origin checks and approval. Preserve the checks for scheme, host, and port against the URL and for any supplied `Host` or `CONNECT` target.
- Keep proxy settings validation and HTTP proxy Basic Auth consent in their existing paths. Preserve input order and duplicate fields where the preparation path supports them.
- Do not construct a separate prepared request or attach generated credentials in the editor or transport to get around validation or missing approval. Do not silently substitute unresolved variables.

See [request preparation](../src/request.rs), [auth](../src/request/auth.rs), [proxy settings](../src/request/proxy.rs), and the [request tests](../tests/request.rs).

## HTTP transport

`transport::send` executes a `Prepared` request and returns a `Reply` containing received bytes and metadata. Its submodules handle connections, TLS, proxy tunnels, and HTTP body I/O.

- Keep connection handling and body framing in the transport. Verify the HTTPS proxy and HTTPS API independently when both use TLS. Return redirect responses to the caller.
- Keep the received preview bounded at 512 KiB, preserve truncation information, and retain cancellation through the existing request job. Do not add automatic redirect following or a second HTTP client path that circumvents preparation and transmission rules.

See [send](../src/transport.rs), [connections](../src/transport/connection.rs), [body I/O](../src/transport/body.rs), [transport tests](../tests/transport.rs), and the [proxy and API TLS test](../src/transport/tls_tests.rs).

## Response processing and display

`response::view` turns a `Reply` into a displayable `View`. The viewer renders it and owns search, selection, and clipboard interactions.

- Keep content decoding, format detection, parsing, and format fallback in `response`. Cap the decompressed preview at 512 KiB independently of the received preview. Preserve the received bytes for Hex and Base64 and the existing raw response fallback.
- Do not add a decoder in the viewer or overwrite the received bytes with formatted text. Add new formats through `response::view` and reuse an existing `Preview` variant when it fits.

See [response views](../src/response.rs), [content decoding](../src/response/entity.rs), the [viewer](../src/viewer/mod.rs), and the [response tests](../tests/response.rs).

## Local workspace

`workspace` owns how local state is opened and saved. `App` coordinates when to save. Workspace loading uses model validation and reuses the configured proxy validator.

- Preserve read compatibility with existing version 1 data, the workspace location, the lock, and account-protected `relay-dpapi` writes on Windows. Keep workspace writes atomic.
- Do not add a second state file, fall back to plaintext writes on Windows, or replace unreadable data with a fresh workspace to suppress a loading error.

See [workspace storage](../src/workspace.rs) and the [workspace checks in the sharing suite](../tests/sharing.rs).

## Portable import and export

`sharing` owns version 1 `relay-http` packages, validation and merging, and redaction. It uses the workspace parsing helper. The app opens the export preview and the export dialog uses the shared atomic writer.

- Preserve package validation, imported ID remapping, and the export preview and redaction flow. Keep proxy settings and origin approvals local, including when merging an import.
- Do not serialize the full workspace into an export, bypass redaction from the UI, or overwrite local network policy with portable data.

See [package handling](../src/sharing.rs), [redaction](../src/sharing/redaction.rs), and the [sharing tests](../tests/sharing.rs).

## Evolving the architecture

- Refactor within a layer when it simplifies the requested change and preserves its contracts. Introduce an interface or move a responsibility when the requirement makes the need concrete.
- When moving a responsibility, identify the new owner and dependency direction, migrate the affected callers, verify the program path, and update this document in the same change. Keep one authoritative implementation for the behavior.
- A change to public behavior, storage compatibility, or security policy must be explicit in the task scope. Verify its effects on callers and existing data. Keep deliberate fallbacks in the owning module with observable behavior.
