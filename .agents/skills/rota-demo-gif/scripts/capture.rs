#[path = "../src/app.rs"]
mod app;
#[path = "../src/collections.rs"]
mod collections;
#[path = "CAPTURE_DIALOG_MODULE"]
mod dialogs;
#[path = "../src/editor.rs"]
mod editor;
#[path = "../src/theme.rs"]
mod theme;
#[path = "../src/viewer.rs"]
mod viewer;

use eframe::egui::{self, Event, Key, Modifiers, PointerButton, pos2, vec2};
use rota::{sharing, workspace::Workspace};
use std::{
    fs::File,
    io::{Read, Write},
    net::TcpListener,
    path::PathBuf,
    time::{Duration, Instant},
};

struct Capture {
    app: app::App,
    start: Instant,
    output: PathBuf,
    next_frame: Instant,
    frame_number: usize,
    action: usize,
    request_bottom: f32,
}

impl eframe::App for Capture {
    fn raw_input_hook(&mut self, _: &egui::Context, input: &mut egui::RawInput) {
        let Some(&time) = [0.8, 2.4, 2.65, 2.9, 3.15, 4.45, 4.55].get(self.action) else {
            return;
        };
        if self.start.elapsed().as_secs_f32() < time {
            return;
        }
        match self.action {
            0 => input.events.extend([true, false].map(|pressed| Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::CTRL,
            })),
            1..=4 => {
                input.events.push(Event::PointerMoved(pos2(
                    860.0,
                    self.request_bottom + 175.0,
                )));
                input.events.push(Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -135.0),
                    modifiers: Modifiers::NONE,
                });
            }
            // Coordinates are relative to the egui content at the fixed demo width.
            5 | 6 => {
                let pos = pos2(426.0, self.request_bottom + 72.0);
                input.events.extend([
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: self.action == 5,
                        modifiers: Modifiers::NONE,
                    },
                ]);
            }
            _ => unreachable!(),
        }
        self.action += 1;
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.app.update(ctx, frame);
        if let Some(panel) =
            egui::containers::panel::PanelState::load(ctx, egui::Id::new("request"))
        {
            self.request_bottom = panel.rect.bottom();
        }
        for event in ctx.input(|input| input.events.clone()) {
            if let Event::Screenshot { image, .. } = event {
                let pixels: Vec<_> = image
                    .pixels
                    .iter()
                    .flat_map(|c| [c.r(), c.g(), c.b()])
                    .collect();
                let file = File::create(self.output.join(format!("{:04}.png", self.frame_number)))
                    .unwrap();
                let mut encoder =
                    png::Encoder::new(file, image.size[0] as u32, image.size[1] as u32);
                encoder.set_color(png::ColorType::Rgb);
                encoder
                    .write_header()
                    .unwrap()
                    .write_image_data(&pixels)
                    .unwrap();
                self.frame_number += 1;
            }
        }
        let now = Instant::now();
        if self.start.elapsed() >= Duration::from_secs_f32(6.2) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if now >= self.next_frame {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            self.next_frame = now + Duration::from_millis(100);
        }
        ctx.request_repaint_after(self.next_frame.saturating_duration_since(now));
    }
}

fn mock_products() -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let names = [
            "Essence Mascara Lash Princess",
            "Eyeshadow Palette",
            "Powder Canister",
            "Red Lipstick",
            "Nail Polish",
            "Wooden Bathroom Sink",
            "Apple",
            "Cooking Oil",
        ];
        let products: Vec<_> = names.iter().cycle().take(20).enumerate().map(|(index, title)| {
            serde_json::json!({"id": index + 1, "title": title, "price": 9 + index})
        }).collect();
        let body = serde_json::json!({"products": products, "total": 194, "skip": 0, "limit": 20})
            .to_string();
        for mut socket in listener.incoming().flatten() {
            let mut request = [0; 4096];
            let _ = socket.set_read_timeout(Some(Duration::from_secs(2)));
            if let Ok(1..) = socket.read(&mut request) {
                let _ = write!(
                    socket,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Demo-Source: local\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
            }
        }
    });
    port
}

fn main() -> eframe::Result {
    let output = PathBuf::from(std::env::args_os().nth(1).expect("Capture directory"));
    let port = mock_products();
    let mut workspace = Workspace::open(&output.join("workspace")).unwrap();
    let package = sharing::Package::decode(include_bytes!(
        "../outputs/examples/dummyjson/dummyjson.rota.json"
    ))
    .unwrap();
    workspace.state.roots.clear();
    sharing::import(&mut workspace.state, package, None).unwrap();
    let id = workspace.state.roots[0].children()[0].children()[0]
        .id
        .clone();
    let request = workspace
        .state
        .node_mut(&id)
        .unwrap()
        .request_mut()
        .unwrap();
    request.url = format!("http://127.0.0.1:{port}/products");
    request.params.retain(|pair| pair.key != "skip");
    request.params[0].value = "20".into();
    workspace.state.selected = id;

    let app = app::App::new(workspace).unwrap();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 754.0])
            .with_icon(theme::icon()),
        ..Default::default()
    };
    eframe::run_native(
        "Rota GIF Capture",
        options,
        Box::new(move |creation| {
            theme::apply(&creation.egui_ctx);
            let now = Instant::now();
            Ok(Box::new(Capture {
                app,
                start: now,
                output,
                next_frame: now + Duration::from_millis(200),
                frame_number: 0,
                action: 0,
                request_bottom: 0.0,
            }))
        }),
    )
}
