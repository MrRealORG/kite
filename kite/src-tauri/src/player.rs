//! Separate WebView2 process. No Tauri bridge, commands or access to the launcher's profile.
use std::path::Path;
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    window::WindowBuilder,
};
use wry::{http::Response, NewWindowResponse, WebContext, WebViewBuilder};

pub fn run(file: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let game = kite_core::Game::load(file)?;
    game.set_network_consent(|url| {
        rfd::MessageDialog::new()
            .set_title("KITE · Allow one HTTPS request?")
            .set_description(format!(
                "This APK wants to read {url}\nThe website will see your IP address."
            ))
            .set_buttons(rfd::MessageButtons::OkCancel)
            .show()
            == rfd::MessageDialogResult::Ok
    });
    let data = std::path::PathBuf::from(
        std::env::var_os("LOCALAPPDATA").ok_or("Missing local app folder")?,
    )
    .join("Kite")
    .join("Players")
    .join(&game.profile.id);
    std::fs::create_dir_all(&data)?;
    let mut context = WebContext::new(Some(data));
    let events = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title(format!("{}  ·  KITE Core", game.profile.name))
        .with_inner_size(LogicalSize::new(480., 760.))
        .with_min_inner_size(LogicalSize::new(320., 420.))
        .build(&events)?;
    let game = std::sync::Arc::new(game);
    let view = WebViewBuilder::new_with_web_context(&mut context)
        .with_initialization_script(game.controls())
        .with_asynchronous_custom_protocol("kitegame".into(), move |_, request, responder| {
            let click = request.uri().path().starts_with("/event/click/");
            let game = game.clone();
            let serve = move || {
                let resource = game.response(request.uri().path());
                let found = resource.is_some();
                let (mime, body) = resource.unwrap_or(("text/plain", b"Not found".to_vec()));
                responder.respond(
                    Response::builder()
                        .status(if found { 200 } else { 404 })
                        .header("Content-Type", mime)
                        .header("Content-Security-Policy", kite_core::POLICY)
                        .header("X-Content-Type-Options", "nosniff")
                        .header("Cache-Control", "no-store")
                        .body(body)
                        .unwrap(),
                );
            };
            if click {
                std::thread::spawn(serve);
            } else {
                serve();
            }
        })
        .with_navigation_handler(|url| {
            url.starts_with("http://kitegame.localhost/")
                || url.starts_with("kitegame://localhost/")
        })
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_download_started_handler(|_, _| false)
        .with_url("kitegame://localhost/index.html")
        .build(&window)?;
    events.run(move |event, _, flow| {
        let _keep_alive = (&window, &view, &context);
        *flow = ControlFlow::Wait;
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            *flow = ControlFlow::Exit;
        }
    })
}
