"""Check origin approvals without contacting external services."""
import json
import sys
import tempfile
import tkinter as tk
from pathlib import Path
from tkinter import ttk
from unittest.mock import patch

BASE = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(BASE / "outputs"))
import rota as r


def pending(state, path):
    try:
        r.prepare(state, path)
    except r.AuthOriginRequired as error:
        return error
    raise AssertionError("This origin requires explicit approval.")


def check_policy():
    state = r.initial_state()
    collection, request = r.path_for(state, state["selected"])
    path = (collection, request)
    environment = state["environments"][0]
    environment["variables"] = [dict(key="base_url", value="https://api.example.test", secret=False),
                                dict(key="sample", value="fictional-credential", secret=True)]
    collection["auth"] = dict(mode="bearer", token="{{sample}}")
    request["url"] = "{{base_url}}/orders"
    approval = pending(state, path)
    assert approval.origin == "https://api.example.test:443"
    assert not any(key.lower() == "authorization" for key, _ in r.prepare(state, path, with_auth=False).headers)
    assert not state.get("auth_origins")
    r.allow_auth_origin(state, approval)
    assert "fictional-credential" not in json.dumps(state["auth_origins"])
    assert ("Authorization", "Bearer fictional-credential") in r.prepare(state, path).headers
    request["url"] = "https://API.EXAMPLE.TEST:443/customers"
    assert ("Authorization", "Bearer fictional-credential") in r.prepare(state, path).headers
    for url in ("http://api.example.test/customers", "https://api.example.test:8443/customers",
                "https://sandbox.example.test/customers"):
        request["url"] = url
        assert pending(state, path).origin != approval.origin
    request["url"] = "{{base_url}}/orders"
    second = dict(id=r.uid(), name="Other", variables=environment["variables"])
    state["environments"].append(second)
    request["env"] = second["id"]
    assert pending(state, path).scope != approval.scope
    request["env"] = "inherit"
    request["headers"] = [r.row("Host", "sandbox.example.test")]
    try:
        r.prepare(state, path)
    except ValueError as error:
        assert not isinstance(error, r.AuthOriginRequired) and "origin" in str(error)
    else:
        raise AssertionError("A mismatched Host header must block authentication.")
    request["headers"] = []
    request["method"] = "CONNECT"
    request["target"] = "sandbox.example.test:443"
    try:
        r.prepare(state, path)
    except ValueError as error:
        assert not isinstance(error, r.AuthOriginRequired) and "origin" in str(error)
    else:
        raise AssertionError("A mismatched CONNECT target must block authentication.")
    request["method"] = "GET"
    request["target"] = ""
    package = r.share_package(state, path=path, secrets=True)
    assert "auth_origins" not in package
    package["auth_origins"] = state["auth_origins"]
    new_state = r.initial_state()
    r.import_package(new_state, package)
    assert "auth_origins" not in new_state
    pending(new_state, r.path_for(new_state, new_state["selected"]))


def check_dialog():
    with tempfile.TemporaryDirectory() as tmp:
        directory = Path(tmp)
        root = tk.Tk()
        app = r.App(root, r.Workspace(directory))
        errors = []
        root.report_callback_exception = lambda *exc: errors.append(exc)
        app.path[0]["auth"] = dict(mode="basic", username="fictional", password="example")
        app.path[-1]["url"] = "https://api.example.test/resource"

        def choose(caption):
            def click():
                dialog = root.grab_current()
                actions = dialog.winfo_children()[0].winfo_children()[-1]
                next(w for w in actions.winfo_children()
                     if isinstance(w, ttk.Button) and w.cget("text") == caption).invoke()
            root.after(20, click)

        sent = []
        with patch.object(r, "perform", side_effect=lambda req, job: sent.append(req) or r.Reply(status=200)):
            for caption, expected in (("Cancel", 0), ("Send without credentials", 1), ("Authorize this origin", 2)):
                choose(caption)
                app.send()
                while app.jobs:
                    root.update()
                assert len(sent) == expected and not errors, (caption, errors)
                assert bool(app.state.get("auth_origins")) == (caption == "Authorize this origin")
        assert not any(k.lower() == "authorization" for k, _ in sent[0].headers)
        assert any(k.lower() == "authorization" for k, _ in sent[1].headers)
        app.close()
        reopened = r.Workspace(directory)
        try:
            path = r.path_for(reopened.state, reopened.state["selected"])
            assert any(k.lower() == "authorization" for k, _ in r.prepare(reopened.state, path).headers)
        finally:
            reopened.close()


if __name__ == "__main__":
    check_policy()
    check_dialog()
    print("Passed origin checks, local approvals, cancellation, and sending without credentials.")
