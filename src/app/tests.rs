use std::time::Duration;

use eframe::egui::{self, accesskit::Role};
use rota::{sharing, transport::Reply};

use crate::theme;

use super::{App, Context, Workspace};

#[test]
fn primary_controls_and_selection_are_accessible_across_window_sizes() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = App::new(Workspace::open(directory.path()).unwrap()).unwrap();
    let package = sharing::Package::decode(include_bytes!(
        "../../examples/dummyjson/dummyjson.rota.json"
    ))
    .unwrap();
    sharing::import(app.state_mut(), package, None).unwrap();
    let selected = app.state().roots[1].children()[0].children()[0].id.clone();
    app.state_mut()
        .node_mut(&selected)
        .unwrap()
        .request_mut()
        .unwrap()
        .params
        .retain(|pair| pair.key != "skip");
    app.select(selected.clone());
    app.replies.insert(
        selected,
        Reply {
            status: 200,
            reason: "OK".into(),
            data: br#"{"products":[]}"#.to_vec(),
            elapsed: Duration::from_millis(40),
            truncated: false,
            headers: Vec::new(),
        },
    );

    for size in [egui::vec2(800.0, 600.0), egui::vec2(1240.0, 820.0)] {
        for scale in [1.0, 1.25, 1.5] {
            let ctx = Context::default();
            theme::apply(&ctx);
            ctx.enable_accesskit();
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(scale);
            let _ = ctx.run(input.clone(), |ctx| app.render(ctx));
            let output = ctx.run(input, |ctx| app.render(ctx));
            let tree = output.platform_output.accesskit_update.unwrap();
            let nodes = tree.nodes.iter().map(|(_, node)| node);
            let request_panel =
                egui::containers::panel::PanelState::load(&ctx, egui::Id::new("request"))
                    .unwrap()
                    .rect;
            assert!(nodes.clone().any(|node| node.role() == Role::TreeItem
                && node.label() == Some("List products")
                && node.is_selected() == Some(true)));
            for heading in ["Name", "Value"] {
                let header = nodes
                    .clone()
                    .find(|node| node.role() == Role::Label && node.value() == Some(heading))
                    .unwrap();
                let row_label = format!("{heading}, row 1");
                let first_field = nodes
                    .clone()
                    .find(|node| node.label() == Some(row_label.as_str()))
                    .unwrap();
                let inset = header.bounds().unwrap().x0 - first_field.bounds().unwrap().x0;
                assert!(
                    (inset - 8.0).abs() < 1.0,
                    "Misaligned {heading} column at {size:?} @ {scale}: {inset}"
                );
            }
            for label in [
                "Rota",
                "Hide collections",
                "Filter items",
                "Default environment",
                "Manage",
                "Import",
                "Export",
                "Proxy off",
                "Send",
                "Params",
                "Environment",
                "Response",
                "Headers (0)",
                "Search",
                "Copy",
                "+ Add parameter",
                "Bulk paste…",
                "Name",
                "Value",
            ] {
                let control = nodes
                    .clone()
                    .find(|node| {
                        node.label() == Some(label)
                            || node.role() == Role::Label && node.value() == Some(label)
                    })
                    .unwrap_or_else(|| panic!("Missing {label}"));
                let bounds = control.bounds().unwrap();
                assert!(
                    bounds.x0 >= 0.0
                        && bounds.y0 >= 0.0
                        && bounds.x1 <= f64::from(size.x * scale)
                        && bounds.y1 <= f64::from(size.y * scale),
                    "{label} outside {size:?} @ {scale}: {bounds:?}"
                );
                if matches!(label, "+ Add parameter" | "Bulk paste…") {
                    assert!(
                        bounds.y1
                            <= f64::from(
                                (request_panel.bottom() - f32::from(theme::INSET)) * scale
                            ),
                        "{label} clipped by the request panel at {size:?} @ {scale}: {bounds:?}"
                    );
                }
            }
        }
    }
}
