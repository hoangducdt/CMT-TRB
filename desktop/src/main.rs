#![cfg_attr(windows, windows_subsystem = "windows")]

use std::borrow::Cow;
use std::path::PathBuf;
use std::process::Command;

use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::{Icon, WindowBuilder};
use wry::http::{Request, Response, StatusCode, header};
use wry::{NewWindowResponse, WebContext, WebViewBuilder};

mod hid;
use hid::{Bridge, UserEvent};

include!(concat!(env!("OUT_DIR"), "/site.rs"));

const HID_SHIM: &str = include_str!("hid_shim.js");

const WINDOW_ICON: &[u8] = include_bytes!("../icon.rgba");

#[cfg(windows)]
const START_URL: &str = "http://trb.localhost/";
#[cfg(not(windows))]
const START_URL: &str = "trb://localhost/";

fn main() -> wry::Result<()> {
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let ipc_proxy = proxy.clone();
    let window = WindowBuilder::new()
        .with_title("TRB Helper")
        .with_inner_size(LogicalSize::new(1440.0, 900.0))
        .with_min_inner_size(LogicalSize::new(400.0, 500.0))
        .with_window_icon(Icon::from_rgba(WINDOW_ICON.to_vec(), 64, 64).ok())
        .build(&event_loop)
        .expect("Không tạo được cửa sổ");

    let mut context = WebContext::new(Some(data_dir()));
    let builder = WebViewBuilder::new_with_web_context(&mut context)
        .with_custom_protocol("trb".into(), |_id, req| serve(&req))
        .with_url(START_URL)
        .with_devtools(false)
        .with_initialization_script(HID_SHIM)
        .with_ipc_handler(move |req| {
            let _ = ipc_proxy.send_event(UserEvent::Ipc(req.body().clone()));
        })
        .with_navigation_handler(|url| {
            if is_internal(&url) {
                return true;
            }
            open_external(&url);
            false
        })
        .with_new_window_req_handler(|url, _| {
            if !is_internal(&url) {
                open_external(&url);
            }
            NewWindowResponse::Deny
        });

    #[cfg(not(target_os = "linux"))]
    let webview = builder.build(&window)?;
    #[cfg(target_os = "linux")]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().expect("Không có vbox GTK"))?
    };

    let mut bridge = Bridge::default();
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(UserEvent::Ipc(msg)) => {
                let js = bridge.handle(&msg, &proxy);
                let _ = webview.evaluate_script(&js);
            }
            Event::UserEvent(UserEvent::Script(js)) => {
                let _ = webview.evaluate_script(&js);
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *control_flow = ControlFlow::Exit,
            _ => {}
        }
    })
}

fn serve(req: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let path = match req.uri().path() {
        "" | "/" => "/index.html",
        p => p,
    };
    match FILES.iter().find(|(p, _, _)| *p == path) {
        Some((_, ctype, body)) => Response::builder()
            .header(header::CONTENT_TYPE, *ctype)
            .header(header::CACHE_CONTROL, "no-cache")
            .body(Cow::Borrowed(*body))
            .unwrap_or_else(|_| not_found()),
        None => not_found(),
    }
}

fn not_found() -> Response<Cow<'static, [u8]>> {
    let mut r = Response::new(Cow::Borrowed(&b"Not found"[..]));
    *r.status_mut() = StatusCode::NOT_FOUND;
    r
}

fn is_internal(url: &str) -> bool {
    ["http://trb.localhost", "https://trb.localhost", "trb://", "blob:", "data:", "about:"].iter().any(|p| url.starts_with(p))
}

fn open_external(url: &str) {
    if !["http://", "https://", "mailto:", "msteams:"].iter().any(|p| url.starts_with(p)) {
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).creation_flags(CREATE_NO_WINDOW).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}

fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("TRB Helper");
    let _ = std::fs::create_dir_all(&dir);
    dir
}
