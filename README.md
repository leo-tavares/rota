# Rota

We built Rota to make API testing simpler. It’s a lightweight tool that focuses on what matters most.

Rota is a desktop HTTP client for Windows 11, built with Python and Tkinter.

*Put your APIs to the test.*

![Rota sends a GET request for 20 products and scrolls through the JSON response.](outputs/media/rota-controles.gif)

## Key features

- **Send and cancel HTTP and HTTPS requests.** Choose a standard or custom method, add query parameters and headers, and send JSON, plain text, form data, or a file. Press `Ctrl+Enter` to send.
- **Paste multiple parameters or headers.** Paste `limit=20&skip=40` in **Params** or one `Name: value` pair per line in **Headers**. **Bulk paste** creates editable rows and preserves duplicate keys.
- **Organize and duplicate requests.** Group requests in collections and folders, filter by name, and move or rename items. Choose **Options → Duplicate** to try a change on a copy in the same folder.
- **Reuse environments and credentials.** Reference `{{variables}}` in URLs, headers, request bodies, and auth settings. Requests can inherit settings from a parent folder or collection. Rota asks you to approve each origin before sending credentials configured in **Auth**.
- **Fix request errors.** If a variable is missing, Rota identifies the environment and offers **Edit variable**. For invalid JSON, Rota opens **Body** and moves the cursor to the error.
- **Inspect responses.** Check the status, elapsed time, size, and headers. Preview up to 512 KiB of the response body as formatted JSON, a CSV, TSV, or NDJSON table, an XML tree, a PNG image, text, raw data, hex, or Base64.
- **Search responses.** Press `Ctrl+F` to find text, keys, or values, including in tables and trees. Use `Enter` and `Shift+Enter` to move between matches and `Esc` to close the search bar.
- **Save response values to an environment.** Right-click selected text or a table cell and choose **Save to environment**. Check the destination and mark sensitive values as secret.
- **Share requests as JSON.** Import and export requests, folders, collections, and environments. Review the export preview and redact additional values before saving.
- **Use an HTTP or HTTPS proxy.** Configure optional Basic Auth, bypass rules, and CONNECT tunnels for HTTPS APIs.
- **Save your work locally.** Rota automatically saves changes and encrypts your workspace using your Windows account.

## Run Rota

You’ll need Python 3.10 or later with Tkinter. From the repository root, run

```powershell
py outputs/rota.py
```

You can also download [rota.py](outputs/rota.py) on its own and run `py rota.py` from the folder where you saved it. Rota uses only the Python standard library.

## Try it with DummyJSON

Import the sample collection and send **List products** to see your first response. The 15 requests cover product queries and updates, HTTP headers, sign-in, authenticated profiles, session refresh, and common errors. [Get the collection and follow the walkthrough](outputs/examples/dummyjson/README.md)

## Configure a proxy

Click the proxy button in the top bar. Select **Use proxy**, choose the protocol, and enter the server and port. If the proxy requires credentials, select **Use Basic Auth**. Click **Save** to apply the settings to future requests in this workspace.

Under **Bypass proxy for**, enter hostnames or IP addresses separated by commas. For example, `localhost, 127.0.0.1, *.example.com` routes local requests and requests to subdomains of `example.com` directly. Add `example.com` to include the domain itself.

With an **HTTPS proxy**, Rota verifies the proxy certificate before sending credentials. For an HTTPS API, it also verifies the API certificate inside the CONNECT tunnel. With an **HTTP proxy**, Basic Auth credentials travel unencrypted to the proxy, even when the API uses HTTPS. Rota requires your explicit approval for this, including when you open older proxy settings.

## Approve destinations and share credentials

Before you send credentials from **Auth** for the first time, check the origin shown in Rota. You can approve it, send the request without those credentials, or cancel. Rota checks the scheme, host, and port after resolving environment variables. Approvals stay in your local workspace.

Review the JSON preview before exporting. By default, Rota clears values in recognized sensitive fields and omits JSON bodies it can’t parse. To hide a value in free text or a custom field, select it in the preview and click **Redact selection**. Edits apply only to the exported copy.

## Local data and development

Rota stores your workspace and network preferences in `%LOCALAPPDATA%\RelayHTTP\`. It keeps this folder name for compatibility with Relay and can import collections exported from earlier versions.

See the [developer guide](outputs/AGENTS.md) for test commands and a map of the codebase.
