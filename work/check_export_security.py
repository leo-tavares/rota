"""Verifica redação local, escolhas da prévia e o JSON escrito em disco."""
import copy
import json
from pathlib import Path
import sys
import tempfile
import tkinter as tk
from tkinter import ttk
from unittest.mock import patch
from urllib.parse import parse_qs, urlsplit

BASE = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(BASE / "outputs"))
import rota


def widget(parent, cls, text=None):
    pending = list(parent.winfo_children())
    while pending:
        item = pending.pop(0)
        if isinstance(item, cls) and (text is None or item.cget("text") == text):
            return item
        pending.extend(item.winfo_children())
    raise AssertionError((cls, text))


def core(state):
    request = rota.path_for(state, state["selected"])[-1]
    root, alternate = state["roots"][0], rota.uid()
    root["auth"] = {"mode": "bearer", "token": "{{ auth_value }}"}
    request["env"] = alternate
    state["environments"].append(dict(id=alternate, name="QA", variables=[
        dict(key="auth_value", value="{{ credential_alias }}", secret=False),
        dict(key="credential_alias", value="exemplo-auth", secret=False),
        dict(key="url_base", value="https://api.example.invalid?token=exemplo-env-url", secret=False),
        dict(key="field_name", value="X-Api-Key", secret=False),
        dict(key="token_from_json", value="exemplo-var", secret=False),
        dict(key="from_header", value="exemplo-variavel-cabecalho", secret=False),
    ]))
    request.update(
        url=" https://demo:exemplo-userinfo@api.example.invalid/items?access%5Ftoken=exemplo-url&limit=2#id_token=exemplo-fragmento",
        params=[rota.row("pwd", "exemplo-query"), rota.row("filter", "active")],
        headers=[rota.row("{{field_name}}", "exemplo-chave-dinamica"),
                 rota.row("Authorization", "Bearer {{from_header}}"),
                 rota.row("X-Auth", "exemplo-x-auth")],
        form=[rota.row("client_secret", "exemplo-form")],
        body_kind="json",
        body='{"safe":1,"safe":2,"private_key":"exemplo-chave-privada","items":[{"password":"exemplo-json","refreshToken":"{{token_from_json}}"}]}',
    )
    old = copy.deepcopy(state)
    omitted = set()
    exported = rota.share_package(state, path=(root,), omitted=omitted)
    created = rota.path_for(exported, request["id"])[-1]
    safe_json = json.dumps(exported, ensure_ascii=False)
    for original in ("exemplo-auth", "exemplo-var", "exemplo-userinfo", "exemplo-url", "exemplo-fragmento",
                     "exemplo-env-url", "exemplo-query", "exemplo-chave-dinamica", "exemplo-form",
                     "exemplo-json", "exemplo-variavel-cabecalho", "exemplo-chave-privada", "exemplo-x-auth"):
        assert original not in safe_json, original
    parts = urlsplit(created["url"])
    assert parts.username is None and parse_qs(parts.query, keep_blank_values=True) == {
        "access_token": [""], "limit": ["2"]}
    assert created["headers"][1]["value"] == "Bearer {{from_header}}"
    assert created["body"].count('"safe":') == 2
    assert json.loads(created["body"])["items"] == [{"password": "", "refreshToken": "{{token_from_json}}"}]
    assert len(omitted) >= 9 and "auth_origins" not in exported
    assert state == old
    full = rota.share_package(state, path=(root,), secrets=True)
    assert "exemplo-json" in json.dumps(full) and "exemplo-auth" in json.dumps(full)
    rota.import_package(rota.initial_state(), exported)
    return request


def interface(root, store, temp):
    request = core(store.state)
    request.update(body_kind="text", body="mensagem pública e valor-manual")
    app = rota.App(root, store)
    app.export(path=app.path)
    root.update()
    dialog = root.grab_current()
    preview = widget(dialog, tk.Text)
    contents = preview.get("1.0", "end-1c")
    assert "exemplo-url" not in contents
    assert "valor-manual" in contents
    switch = widget(dialog, ttk.Checkbutton, "Include passwords, tokens, and secret variables")
    switch.invoke()
    assert "exemplo-url" in preview.get("1.0", "end-1c")
    switch.invoke()
    assert "exemplo-url" not in preview.get("1.0", "end-1c")
    start = preview.search("valor-manual", "1.0")
    assert start
    preview.tag_add("sel", start, f"{start}+{len('valor-manual')}c")
    widget(dialog, ttk.Button, "Redact selection").invoke()
    sanitized = preview.get("1.0", "end-1c")
    assert "valor-manual" not in sanitized and "[redacted]" in sanitized
    if "--capture" in sys.argv:
        from preview import capture
        root.update()
        capture(dialog, BASE / "work" / "review-export-preview.png")
    output = temp / "preview-export.json"
    with patch.object(rota.filedialog, "asksaveasfilename", return_value=str(output)):
        widget(dialog, ttk.Button, "Save file…").invoke()
    assert rota.read_json(output) == json.loads(sanitized)
    assert request["body"] == "mensagem pública e valor-manual"
    request.update(body_kind="json", body='{"code":876543,"status":"ok"}')
    app.export(path=app.path)
    dialog = root.grab_current()
    preview = widget(dialog, tk.Text)
    start = preview.search("876543", "1.0")
    preview.tag_add("sel", start, f"{start}+6c")
    widget(dialog, ttk.Button, "Redact selection").invoke()
    exported = json.loads(preview.get("1.0", "end-1c"))
    assert json.loads(exported["roots"][0]["body"]) == {"code": None, "status": "ok"}
    assert request["body"] == '{"code":876543,"status":"ok"}'
    dialog.destroy()
    app.close()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=BASE / "work") as directory:
        temp = Path(directory)
        root = tk.Tk()
        store = rota.Workspace(temp)
        try:
            interface(root, store, temp)
        finally:
            if not store.lock.closed:
                store.close()
    print("OK redação de URL, cabeçalhos, parâmetros, formulário, corpo, ambiente e prévia")
