use rota::{
    model::{AuthMode, BodyKind, Kind, Node, Pair, ProxySettings, State, Variable},
    request::{InputError, prepare},
    sharing::{Package, Selection, export, import},
    workspace::Workspace,
};

#[test]
fn sample_collection_imports_with_fresh_ids_and_usable_requests() {
    let package = Package::decode(include_bytes!(
        "../outputs/examples/dummyjson/dummyjson.rota.json"
    ))
    .unwrap();
    let mut state = State::initial();
    let count = import(&mut state, package.clone(), None).unwrap();
    assert_eq!(count, (1, 1));
    let imported = &state.roots[1];
    assert_eq!(imported.name, "DummyJSON");
    assert_ne!(imported.id, package.roots[0].id);
    let mut collection = imported.clone();
    let mut requests = Vec::new();
    collection.visit_mut(&mut |node| {
        if node.kind() == Kind::Request {
            requests.push(node.id.clone());
        }
    });
    assert_eq!(requests.len(), 15);
    for id in requests {
        let prepared = prepare(&state, &id, false).unwrap();
        assert_eq!(prepared.url.host_str(), Some("dummyjson.com"));
    }
    import(&mut state, package, None).unwrap();
    assert_eq!(state.roots[2].name, "DummyJSON (2)");
    state.validate(false).unwrap();
}

#[test]
fn export_redacts_nested_secrets_and_aliases_while_preserving_the_original() {
    let mut state = State::initial();
    let selected = state.selected.clone();
    let env = &mut state.environments[0];
    env.variables.extend([
        Variable {
            key: "alias".into(),
            value: "{{indirect}}".into(),
            secret: false,
        },
        Variable {
            key: "indirect".into(),
            value: "local-alias-value".into(),
            secret: false,
        },
        Variable {
            key: "header_name".into(),
            value: "X-API-Key".into(),
            secret: false,
        },
        Variable {
            key: "nested".into(),
            value: r#"{"privateKey":"local-env-json"}"#.into(),
            secret: false,
        },
        Variable {
            key: "base_url".into(),
            value: "https://local-user:local-pass@example.test?access_token=local-env-url".into(),
            secret: false,
        },
    ]);
    state.roots[0].auth.mode = AuthMode::Bearer;
    state.roots[0].auth.token = "{{alias}}".into();
    state.auth_origins.insert(
        "local-policy".into(),
        vec!["https://example.test:443".into()],
    );
    state.proxy = Some(ProxySettings {
        password: "local-proxy-password".into(),
        ..Default::default()
    });

    let request = state.node_mut(&selected).unwrap().request_mut().unwrap();
    request.url =
        "https://local-user:local-pass@example.test?api_key=local-query&ok=1#token=local-fragment"
            .into();
    request.headers = vec![
        Pair::new("{{header_name}}", "local-header"),
        Pair::new("Authorization", "Bearer {{alias}}"),
    ];
    request
        .params
        .push(Pair::new("refreshToken", "local-parameter"));
    request.form.push(Pair::new("password", "local-form"));
    request.body_kind = BodyKind::Json;
    request.body =
        r#"{"ok":1,"ok":2,"nested":[{"password":"local-json","token":{{alias}}}],"code":876543}"#
            .into();
    request.file = "C:\\private\\local-file".into();
    let saved = state.clone();

    let selection = Selection::Item(selected.clone());
    let (mut safe, mut omitted) = export(&state, &selection, false).unwrap();
    let contents = safe.preview().unwrap();
    for private in [
        "local-user",
        "local-pass",
        "local-query",
        "local-fragment",
        "local-header",
        "local-json",
        "local-parameter",
        "local-form",
        "local-env-json",
        "local-env-url",
        "local-alias-value",
        "local-policy",
        "local-proxy-password",
        "local-file",
    ] {
        assert!(!contents.contains(private), "Found a secret: {private}");
    }
    assert!(omitted.len() >= 9);
    assert!(contents.contains("Bearer {{alias}}"));
    assert_eq!(
        safe.roots[0]
            .request()
            .unwrap()
            .body
            .matches("\"ok\"")
            .count(),
        2
    );
    assert!(
        safe.environments[0]
            .variables
            .iter()
            .find(|row| row.key == "indirect")
            .unwrap()
            .secret
    );
    let start = contents[..contents.find("876543").unwrap()].chars().count();
    safe.mask(start..start + 6, false, &mut omitted).unwrap();
    assert!(
        safe.roots[0]
            .request()
            .unwrap()
            .body
            .contains("\"code\":null")
    );
    assert!(state == saved);
    let full = export(&state, &selection, true)
        .unwrap()
        .0
        .preview()
        .unwrap();
    assert!(full.contains("local-json") && full.contains("local-alias-value"));
    for value in ["local-policy", "local-proxy-password", "local-file"] {
        assert!(!full.contains(value));
    }
}

#[test]
fn imported_request_has_resolved_folder_settings_and_keeps_local_network_policy() {
    let mut source = State::initial();
    let selected = source.selected.clone();
    let env = source.default_env.clone();
    source.roots[0].env = env;
    source.roots[0].auth.mode = AuthMode::Basic;
    source.roots[0].auth.username = "tester".into();
    source.roots[0].auth.password = "local-password".into();
    let package = export(&source, &Selection::Item(selected.clone()), true)
        .unwrap()
        .0;

    let mut target = State::empty();
    target
        .auth_origins
        .insert("existing".into(), vec!["http://already.test:80".into()]);
    target.proxy = Some(ProxySettings {
        host: "already.test".into(),
        ..Default::default()
    });
    assert_eq!(import(&mut target, package, None).unwrap(), (1, 1));
    assert_ne!(target.selected, selected);
    assert_eq!(target.roots[0].name, "Imported");
    assert_eq!(target.proxy.as_ref().unwrap().host, "already.test");
    assert!(target.auth_origins.contains_key("existing"));
    assert!(matches!(
        prepare(&target, &target.selected, true),
        Err(InputError::Approval(_))
    ));
}

#[test]
fn workspace_keeps_version_one_data_locked_and_protected() {
    let temporary = tempfile::tempdir().unwrap();
    let directory = temporary.path();
    let mut workspace = Workspace::open(directory).unwrap();
    let selected = workspace.state.selected.clone();
    workspace.state.node_mut(&selected).unwrap().auth.password = "private-sample-password".into();
    workspace.save().unwrap();
    assert!(Workspace::open(directory).is_err());
    let encoded = std::fs::read_to_string(directory.join("workspace.json")).unwrap();
    #[cfg(windows)]
    {
        assert!(encoded.contains("relay-dpapi"));
        assert!(!encoded.contains("private-sample-password"));
    }
    drop(workspace);
    let mut reopened = Workspace::open(directory).unwrap();
    assert_eq!(
        reopened.state.path(&selected).last().unwrap().auth.password,
        "private-sample-password"
    );
    reopened.state.default_env = "none".into();
    reopened.save().unwrap();
    drop(reopened);
    assert_eq!(
        Workspace::open(directory).unwrap().state.default_env,
        "none"
    );
}

#[test]
fn maximum_folder_depth_survives_package_round_trip() {
    let mut state = State::initial();
    let mut parent = state.roots[0].id.clone();
    for level in 1..=80 {
        parent = state
            .insert(
                Node::new(Kind::Folder, format!("Folder {level}")),
                Some(&parent),
            )
            .unwrap();
    }
    assert!(
        state
            .insert(Node::new(Kind::Request, "Too deep"), Some(&parent))
            .is_err()
    );
    let root = state.roots[0].id.clone();
    let package = export(&state, &Selection::Item(root), false).unwrap().0;
    let encoded = package.preview().unwrap();
    let decoded = Package::decode(encoded.as_bytes()).unwrap();
    assert_eq!(decoded.roots.len(), 1);
}
