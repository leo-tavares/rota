use rota::{
    model::{AuthMode, BodyKind, Kind, Node, Pair, ProxySettings, State, Variable},
    request::{ExpansionError, InputError, paste_headers, paste_pairs, prepare},
};

#[test]
fn inheritance_and_origin_approval_follow_the_auth_source() {
    let mut state = State::initial();
    let selected = state.selected.clone();
    let source = &mut state.roots[0];
    source.auth.mode = AuthMode::Bearer;
    source.auth.token = "{{token}}".into();
    state.environments[0].variables.push(Variable {
        key: "token".into(),
        value: "test-value".into(),
        secret: true,
    });
    let approval = match prepare(&state, &selected, true) {
        Err(InputError::Approval(approval)) => approval,
        _ => panic!("Expected origin approval."),
    };
    assert_eq!(approval.origin, "http://localhost:8000");
    assert_eq!(approval.source, "My collection");
    assert!(
        !prepare(&state, &selected, false)
            .unwrap()
            .headers
            .contains_key("authorization")
    );
    approval.clone().allow(&mut state);
    assert_eq!(
        prepare(&state, &selected, true).unwrap().headers["authorization"],
        "Bearer test-value"
    );

    let request = state.node_mut(&selected).unwrap().request_mut().unwrap();
    request.url = "http://LOCALHOST:8000/another".into();
    assert!(prepare(&state, &selected, true).is_ok());
    let request = state.node_mut(&selected).unwrap().request_mut().unwrap();
    request
        .headers
        .push(Pair::new("Host", "different.test:8000"));
    assert!(matches!(
        prepare(&state, &selected, true),
        Err(InputError::Field(_))
    ));
    let request = state.node_mut(&selected).unwrap().request_mut().unwrap();
    request.headers.clear();
    request.method = "CONNECT".into();
    request.target = "localhost:8001".into();
    assert!(matches!(
        prepare(&state, &selected, true),
        Err(InputError::Field(_))
    ));
    let request = state.node_mut(&selected).unwrap().request_mut().unwrap();
    request.url = "https://localhost:8000/another".into();
    request.method = "GET".into();
    assert!(matches!(
        prepare(&state, &selected, true),
        Err(InputError::Approval(_))
    ));
    state.roots[0].auth.token = "updated-value".into();
    let Err(InputError::Approval(changed)) = prepare(&state, &selected, true) else {
        panic!("Expected new approval.");
    };
    assert_ne!(approval.scope, changed.scope);
}

#[test]
fn legacy_approval_scope_matches_python_json_escaping() {
    let mut state = State::initial();
    state.roots[0].id = "example-é".into();
    state.roots[0].auth.mode = AuthMode::Basic;
    state.roots[0].auth.username = "dev😀".into();
    state.roots[0].auth.password = "a/b".into();
    let Err(InputError::Approval(approval)) = prepare(&state, &state.selected, true) else {
        panic!("Expected approval.");
    };
    assert_eq!(
        approval.scope,
        "6f693097ea048ab41dc36c8d9a4ee4e82655f9224c547df6ff6a03a4cb550815"
    );
}

#[test]
fn invalid_variables_and_json_point_to_the_editor() {
    let mut state = State::initial();
    let selected = state.selected.clone();
    state
        .node_mut(&selected)
        .unwrap()
        .request_mut()
        .unwrap()
        .url = "{{unknown}}".into();
    assert!(matches!(prepare(&state, &selected, true),
        Err(InputError::Expansion(ExpansionError::Missing { key, .. })) if key == "unknown"));
    let request = state.node_mut(&selected).unwrap().request_mut().unwrap();
    request.url = "{{base_url}}".into();
    request.body_kind = BodyKind::Json;
    request.body = "{\n  \"x\": {{invalid}}\n}".into();
    state.environments[0].variables.push(Variable {
        key: "invalid".into(),
        value: "not-json".into(),
        secret: false,
    });
    assert!(matches!(
        prepare(&state, &selected, true),
        Err(InputError::Json {
            line: 2,
            column: 8,
            position: 9,
            ..
        })
    ));
    state.environments[0].variables[1].value = "{{invalid}}".into();
    assert!(matches!(
        prepare(&state, &selected, true),
        Err(InputError::Expansion(ExpansionError::Cycle(_)))
    ));
}

#[test]
fn bulk_paste_and_proxy_bypass_preserve_order_and_duplicates() {
    let params = paste_pairs("?a=1&a=%C3%A1\nanother=a+b");
    assert_eq!(
        params,
        [
            Pair::new("a", "1"),
            Pair::new("a", "á"),
            Pair::new("another", "a b")
        ]
    );
    assert_eq!(
        paste_headers("X-Value: a:b\nX-Value: c").unwrap(),
        [Pair::new("X-Value", "a:b"), Pair::new("X-Value", "c")]
    );
    assert!(paste_headers("bad header: value").is_err());

    let mut state = State::initial();
    let selected = state.selected.clone();
    let request = state.node_mut(&selected).unwrap().request_mut().unwrap();
    request.url = "http://dev.internal.test./café?x=1".into();
    request.params = params;
    state.proxy = Some(ProxySettings {
        enabled: true,
        host: "proxy.example.test".into(),
        bypass: "*.internal.test, localhost".into(),
        authenticate: true,
        username: "user".into(),
        ..Default::default()
    });
    let result = prepare(&state, &selected, true).unwrap();
    assert_eq!(result.target, "/caf%C3%A9?x=1&a=1&a=%C3%A1&another=a+b");
    assert!(result.proxy.is_none());
    state
        .node_mut(&selected)
        .unwrap()
        .request_mut()
        .unwrap()
        .url = "http://internal.test/".into();
    assert!(
        matches!(prepare(&state, &selected, true), Err(InputError::Field(text)) if text == rota::request::PLAIN_PROXY_MESSAGE)
    );
}

#[test]
fn collections_move_and_reject_cycles() {
    let mut state = State::initial();
    let collection = state.roots[0].id.clone();
    let selected = state.selected.clone();
    let a = state
        .insert(Node::new(Kind::Folder, "Folder A"), Some(&collection))
        .unwrap();
    let b = state
        .insert(Node::new(Kind::Folder, "Folder B"), Some(&a))
        .unwrap();
    assert!(state.move_node(&a, &b).is_err());
    state.move_node(&selected, &b).unwrap();
    let names: Vec<_> = state
        .path(&selected)
        .iter()
        .map(|node| node.name.as_str())
        .collect();
    assert_eq!(
        names,
        ["My collection", "Folder A", "Folder B", "Check status"]
    );
    let duplicate = state.duplicate_request(&selected).unwrap();
    assert_ne!(selected, duplicate);
    let path = state.path(&duplicate);
    let siblings = path[path.len() - 2].children();
    assert_eq!(siblings[1].name, "Check status (copy)");
    assert!(siblings[0].request() == siblings[1].request());
    assert!(state.validate(false).is_ok());
}
