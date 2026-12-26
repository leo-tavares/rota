# Rota

Rota is a desktop HTTP client for developers. Use US English for the interface, code comments, documentation, and examples. Keep responses concise and provide more detail when asked.

## Running the app

Rota ships as a single Python script for Windows 11. Use Python 3.10 or later with Tkinter. Run `py rota.py` from the script’s directory. The app uses only the Python standard library.

The script and this guide live in `outputs/`. The sibling directory `work/` contains the test scripts.

## Code map

| Component | Responsibility |
| --- | --- |
| `Theme`, `configure_styles`, `configure_controls`, `configure_scrollbars` | Define colors, fonts, corner radii, and control states. Widgets in the same Tk window share visual assets. |
| `make_node`, `env_for`, `auth_for`, `Variables` | Manage the collection hierarchy, resolve inherited settings, and expand `{{variable}}` references. |
| `Workspace`, `validate`, `share_package`, `import_package` | Save local data, validate input, and import and export version 1 JSON packages. |
| `prepare`, `perform`, `Job`, `Reply` | Build requests, handle HTTP and HTTPS connections, cancel requests, and capture response bytes. |
| `ProxyWindow`, `configured_proxy`, `Proxy` | Edit and validate settings and determine whether to connect directly or through a proxy. |
| `body_view`, `BodyView`, `VIEW_MODES` | Detect response formats and prepare text, tables, trees, or images without creating windows. |
| `App.draw_response`, `response_table` | Render the selected view and handle copying. Keep all Tk calls on the UI thread. |

## Response previews

- Use `Content-Type` for automatic detection, including the `+json` and `+xml` suffixes. Keep the manual selector available for servers that send incorrect metadata.
- Preserve duplicate keys, escape sequences, and the original representation of numbers when formatting JSON. Show one record per row for JSON Lines (NDJSON). Display XML elements, attributes, and text in a tree.
- Use the standard library’s CSV reader for CSV and TSV. Treat the first row as a header only when the media type specifies `header=present`. Quoted fields can contain delimiters and line breaks.
- Text wraps long lines. Raw preserves the decoded text’s spacing. Display HTML, Markdown, YAML, and JavaScript as source code. Preview PNG files as images.
- Hex and Base64 show the bytes in `Reply.data` after HTTP framing is removed and before content decompression. Content views support gzip and deflate. Copying a table or tree returns the decoded source.
- Limit capture and decompression to 512 KiB each, tables to 500 rows and 64 columns, and hex previews to the first 16 KiB. Tell users when a preview is incomplete. If parsing fails, keep the source or captured bytes accessible.

## Storage and compatibility

Rota writes `%LOCALAPPDATA%\RelayHTTP\workspace.json` atomically and uses Windows DPAPI to protect it under the current user’s account. Retain the `relay-dpapi` and `relay-http` identifiers for compatibility with existing workspaces and collections.

When exporting a folder or request, preserve its inherited settings. Apply default redaction and manual edits to a copy. Assign new IDs on import and update references accordingly.

Recent responses live in memory. Switching views must preserve captured bytes, saved requests, and shared files.

The optional `auth_origins` and `proxy` settings belong to the local workspace. The first records approved origins for credentials. If `proxy` is absent, connect directly. Keep proxy credentials and certificate checks separate from API credentials and certificate checks, including during CONNECT. Require explicit consent for Basic Auth over an HTTP proxy. Imports must preserve local approvals and proxy settings.

## Testing on Windows

Run these commands from the repository root.

```powershell
py -B work/check_views.py
py -B work/check_request_tools.py
py -B work/check_auth_origins.py
py -B work/check_export_security.py
py -B work/check_scrollbars.py
py -B work/check_rota.py
py -B work/check_proxy_tls.py
```

The first five scripts check response formats, editing, search, variables, origin approvals, export previews, and scrolling offline. The last two use local servers to verify request handling, persistence, sharing, and TLS through a proxy. TLS tests use OpenSSL from Git for Windows.

Run `py -B work/check_dummyjson_example.py` to check the sample collection offline. Add `--live` to send requests to DummyJSON.

For UI changes, click **Send**, switch between **Body** and **Headers**, select a format manually, and check **Copy**. When adding a response format, include an invalid or truncated example.

## References

- [Postman response viewer](https://learning.postman.com/docs/use/send-requests/response-data/responses/)
- [RFC 4180 — CSV delimiters, quoting, and optional headers](https://www.rfc-editor.org/rfc/rfc4180)
- [RFC 6839 — Structured syntax suffixes](https://www.rfc-editor.org/rfc/rfc6839)
- [JSON Lines format](https://jsonlines.org/)
