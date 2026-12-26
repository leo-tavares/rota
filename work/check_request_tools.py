"""Exercise the request editor and response viewer in a temporary workspace."""
import json
from pathlib import Path
import sys
import tempfile
import tkinter as tk
from tkinter import ttk
from types import SimpleNamespace
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "outputs"))
import rota as r


def widgets(parent, cls):
    matches = []
    for child in parent.winfo_children():
        if isinstance(child, cls):
            matches.append(child)
        matches.extend(widgets(child, cls))
    return matches


def click(parent, caption):
    next(w for w in widgets(parent, ttk.Button) if w.cget("text") == caption).invoke()


def prepare_authorized(state, path):
    """Approve only the origins specified in the test fixtures."""
    try:
        return r.prepare(state, path)
    except r.AuthOriginRequired as exc:
        r.allow_auth_origin(state, exc)
        return r.prepare(state, path)


def verify(tmp):
    root = tk.Tk()
    store = r.Workspace(tmp)
    app = r.App(root, store)
    errors = []
    root.report_callback_exception = lambda *error: errors.append(error)
    try:
        root.geometry("900x640")
        root.update()
        req = app.path[-1]
        env = store.state["environments"][0]
        req["url"] = "{{base_url}}/{{resource}}"
        click(app.content, "Send")
        assert "Local" in app.replies[req["id"]].error
        click(app.response, "Edit variable")
        win = root.grab_current()
        assert "readonly" in widgets(win, ttk.Entry)[0].state()
        widgets(win, ttk.Entry)[1].insert(0, "products")
        click(win, "Save")
        assert r.prepare(store.state, app.path).target == "/products"
        env["variables"].append(dict(key="lines", value="1,\n2", secret=False))
        req.update(body_kind="json", body='{"a":[{{lines}}],\n"b":?}')
        app.send()
        assert app.page == "body" and app.body_text.index("insert") == "2.4"
        app.body_text.delete("insert")
        app.body_text.insert("insert", "3")
        root.update()
        assert json.loads(r.prepare(store.state, app.path).body) == {"a":[1,2],"b":3}

        folder = r.make_node("folder", "Team")
        collection = app.path[0]
        collection["children"] = [folder]
        folder["children"] = [req]
        folder.update(env=env["id"], auth=dict(mode="bearer", token="example"))
        app.select(req["id"])
        with patch.object(app, "menu") as popup:
            app.item_menu()
            dict(popup.call_args.args[0])["Duplicate"]()
        clone = app.path[-1]
        assert folder["children"] == [req,clone] and req["id"] != clone["id"]
        assert prepare_authorized(store.state, app.path) == prepare_authorized(store.state, r.path_for(store.state,req["id"]))
        root.clipboard_clear()
        root.clipboard_append("limit=20&tag=a&tag=b&text=caf%C3%A9+menu")
        widgets(app.editor,ttk.Entry)[0].event_generate("<<Paste>>")
        root.update()
        assert [(v["key"],v["value"]) for v in clone["params"]] == [
            ("limit","20"),("tag","a"),("tag","b"),("text","café menu")]
        assert req["params"] == [r.row()]
        app.set_page("headers")
        root.clipboard_clear()
        root.clipboard_append("X-Test: a:b\r\nX-Test: c")
        click(app.editor,"Bulk paste")
        assert clone["headers"] == [r.row("X-Test","a:b"),r.row("X-Test","c")]
        root.clipboard_clear()
        root.clipboard_append("X-Test: partial\ninvalid")
        with patch.object(r.messagebox,"showerror") as failure:
            click(app.editor,"Bulk paste")
            assert failure.called
        assert len(clone["headers"]) == 2

        reply = r.Reply(status=200, reason="OK", headers=[("Content-Type","application/json")],
                        data=b'{"accessToken":"demo.abc.xyz","results":["Name","name"]}')
        app.remember(clone["id"], reply)
        app.draw_response()
        target = app.search_target
        target.focus_force()
        root.update()
        target.event_generate("<Control-f>")
        root.update()
        search = app.response_search
        search.input.insert(0, "name")
        assert target.get(*search.match) == "Name"
        search.input.event_generate("<Return>")
        assert target.get(*search.match) == "name"
        search.input.event_generate("<Shift-Return>")
        assert target.get(*search.match) == "Name"
        search.input.event_generate("<Escape>")
        assert not search.bar.winfo_exists()
        start = target.search("demo.abc.xyz","1.0")
        target.tag_add("sel",start,start+"+12c")
        with patch.object(app, "menu") as popup:
            app.selected_value_menu(SimpleNamespace(widget=target))
            dict(popup.call_args.args[0])["Save to environment…"]()
        win = root.grab_current()
        key, value = widgets(win, ttk.Entry)
        assert key.get()=="access_token" and value.get()=="demo.abc.xyz" and value.cget("show")
        click(win,"Save")
        record = next(v for v in env["variables"] if v["key"]=="access_token")
        assert record == dict(key="access_token",value="demo.abc.xyz",secret=True)
        app.variable_dialog("access_token","other")
        win=root.grab_current()
        with patch.object(r.messagebox,"askyesno",return_value=False):
            click(win,"Save")
        click(win,"Cancel")
        assert record["value"] == "demo.abc.xyz"
        assert "demo.abc.xyz" not in json.dumps(r.share_package(store.state,path=app.path))
        # Search should also find text in a table.
        app.remember(clone["id"],r.Reply(status=200,headers=[("Content-Type","text/csv")],data=b"a,b\nc,d"))
        app.draw_response()
        app.find_in_response()
        app.response_search.input.insert(0,"d")
        assert app.search_target.item(app.search_target.selection()[0],"values") == ("c","d")
        app.close_response_search()
        # Cancel leaves the workspace untouched. Saving links the new environment only to the copy.
        clone["env"]="none"
        app.send()
        click(app.response,"Edit variable")
        click(root.grab_current(),"Cancel")
        assert clone["env"]=="none" and len(store.state["environments"])==1
        click(app.response,"Edit variable")
        win=root.grab_current()
        widgets(win,ttk.Entry)[1].insert(0,"http://localhost:8081")
        click(win,"Save")
        assert r.env_for(store.state,app.path)[0] != env["id"] and req["env"]=="inherit"
        root.update()
        assert not errors, errors
    finally:
        app.close()
    reopened = r.Workspace(tmp)
    try:
        assert len(reopened.state["environments"])==2
        assert r.path_for(reopened.state,clone["id"])[-1]["headers"] == clone["headers"]
    finally:
        reopened.close()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        verify(Path(directory))
    print("Passed request fixes, duplication, bulk paste, search, and response variables.")
