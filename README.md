# Rota

We built Rota to make API testing simpler. It’s a lightweight tool that focuses on what matters most.

Rota is a native desktop HTTP client for Windows 11, built in Rust.

![Rota's classic layout with a dark sidebar and phone icon. A GET request to a local DummyJSON demo shows the JSON body and response headers.](docs/rota-classic-demo.gif)

## Key features

- **Send and cancel HTTP and HTTPS requests.** Choose a standard or custom method, add query parameters and headers, and send JSON, plain text, form data, or a file. Press `Ctrl+Enter` to send.
- **Paste multiple parameters or headers.** Paste `limit=20&skip=40` in **Params** or one `Name: value` pair per line in **Headers**. **Bulk paste** creates editable rows and preserves duplicate keys.
- **Organize and duplicate requests.** Group requests in collections and folders, filter by name, and move or rename items. Right-click a request and choose **Duplicate** to make a copy in the same folder.
- **Reuse environments and credentials.** Reference `{{variables}}` in URLs, headers, request bodies, and auth settings. Requests can inherit settings from a parent folder or collection. Rota asks you to approve each origin before sending credentials configured in **Auth**.
- **Fix request errors.** If a variable is missing, Rota identifies the environment and offers **Edit variable**. For invalid JSON, Rota opens **Body** and moves the cursor to the error.
- **Inspect responses.** Check the status, elapsed time, size, and headers. Preview up to 512 KiB of the response body as formatted JSON, a CSV, TSV, or NDJSON table, an XML tree, a PNG image, text, raw data, hex, or Base64.
- **Search responses.** Press `Ctrl+F` to find text, keys, or values, including in tables and trees. Use `Enter` and `Shift+Enter` to move between matches and `Esc` to close the search bar.
- **Save response values to an environment.** Right-click selected text or a table cell and choose **Save to environment**. Check the destination and mark sensitive values as secret.
- **Share requests as JSON.** Import and export requests, folders, collections, and environments. Review the export preview and redact additional values before saving.
- **Use an HTTP or HTTPS proxy.** Configure optional Basic Auth, bypass rules, and CONNECT tunnels for HTTPS APIs.
- **Save your work locally.** Rota automatically saves changes and encrypts your workspace using your Windows account.

## Develop Rota

Install [stable Rust](https://www.rust-lang.org/tools/install) with the Windows C++ build tools. From the repository root, use the incremental debug build to open the app.

```powershell
cargo run --locked
```

Use `cargo check --locked --all-targets` for fast checks without linking the app.

### Restart on save

Install [Watchexec](https://watchexec.github.io/downloads/) and run this from the repository root.

```powershell
watchexec --restart --shell=none --watch src --watch-non-recursive . --exts rs,toml,lock -- cargo run --locked
```

Watchexec rebuilds the debug binary and restarts Rota after changes to Rust source or Cargo files. Restarting clears unsaved UI state.

### Build for release

Build `target/release/rota.exe` for final validation immediately before publishing a release.

```powershell
cargo build --release --locked
```

## Try it with DummyJSON

Import the sample collection and send **List products** to see your first response. The 15 requests cover product queries and updates, HTTP headers, sign-in, authenticated profiles, session refresh, and common errors. [Get the collection and follow the walkthrough](examples/dummyjson/README.md)

## Configure a proxy

Click **Proxy** in the top bar. Select **Use a proxy**, choose the protocol, and enter the host and port. If the proxy requires credentials, select **Use Basic Auth for the proxy**. Click **Save** to apply the settings to future requests in this workspace.

In **Bypass**, enter hostnames or IP addresses separated by commas. For example, `localhost, 127.0.0.1, *.example.com` routes local requests and requests to subdomains of `example.com` directly. Add `example.com` to include the domain itself.

With an **HTTPS proxy**, Rota verifies the proxy certificate before sending credentials. For an HTTPS API, it also verifies the API certificate inside the CONNECT tunnel. With an **HTTP proxy**, Basic Auth credentials travel unencrypted to the proxy, even when the API uses HTTPS. Rota requires your explicit approval for this, including when you open older proxy settings.

## Approve destinations and share credentials

Before you send credentials from **Auth** for the first time, check the origin shown in Rota. You can approve it, send the request without those credentials, or cancel. Rota checks the scheme, host, and port after resolving environment variables. Approvals stay in your local workspace.

Review the JSON preview before exporting. By default, Rota clears values in recognized sensitive fields and omits JSON bodies it can’t parse. To hide a value in free text or a custom field, select it in the preview and click **Redact selection**. Edits apply only to the exported copy.

## Local data and development

Rota opens existing Relay and Rota workspaces in `%LOCALAPPDATA%\RelayHTTP\`. It also imports version 1 JSON exports from earlier releases. Close any older Rota window before opening the same workspace.

See the [maintenance guide](docs/maintenance.md) for the code map and test commands. Use the [local Codex router](docs/maintenance.md#automatic-routing-from-the-terminal) for automatic model selection and the [AI benchmarks](benchmarks/README.md) for occasional comparisons of token use and task results.
