// Helm — Tauri v2 throwaway prototype (control baseline).
//
// CLI flags:
//   --hud=panel|window   HUD implementation (default: panel = tauri-nspanel NSPanel)
//   --hud-test           fire a "LEFT ⅓" HUD 3s after launch (focus test)
//   --theme=light|dark   force window appearance at launch (for screenshots)
//   --no-settings        don't show the settings window at launch
//   --snapshot=DIR       debug: write light/dark/HUD PNGs via WKWebView.takeSnapshot

mod snapshot;

use std::sync::atomic::{AtomicU64, Ordering};
use std::{thread, time::Duration};

use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{
    ActivationPolicy, AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Position, Size,
    Theme, WebviewUrl, WebviewWindowBuilder,
};
use tauri_nspanel::{
    tauri_panel, CollectionBehavior, ManagerExt, PanelBuilder, PanelLevel, StyleMask,
};

tauri_panel! {
    panel!(HudPanel {
        config: {
            can_become_key_window: false,
            can_become_main_window: false,
            is_floating_panel: true
        }
    })
}

const HUD_W: f64 = 220.0;
const HUD_H: f64 = 150.0;
// fade-in 120 + hold 700 + fade-out 200 (+ slack)
const HUD_TOTAL_MS: u64 = 1080;

#[derive(Clone, Copy, PartialEq, Debug)]
enum HudImpl {
    Panel,
    Window,
}

struct HelmState {
    hud_impl: HudImpl,
    generation: AtomicU64,
}

fn arg_value(name: &str) -> Option<String> {
    std::env::args().find_map(|a| a.strip_prefix(&format!("--{name}=")).map(str::to_owned))
}

fn has_flag(name: &str) -> bool {
    std::env::args().any(|a| a == format!("--{name}"))
}

fn hud_position(app: &AppHandle) -> (f64, f64) {
    match app.primary_monitor().ok().flatten() {
        Some(m) => {
            let s = m.scale_factor();
            let size = m.size().to_logical::<f64>(s);
            let pos = m.position().to_logical::<f64>(s);
            (
                pos.x + (size.width - HUD_W) / 2.0,
                pos.y + size.height - HUD_H - 140.0,
            )
        }
        None => (600.0, 700.0),
    }
}

fn create_hud(app: &AppHandle, which: HudImpl) -> tauri::Result<()> {
    let (x, y) = hud_position(app);
    match which {
        HudImpl::Panel => {
            PanelBuilder::<_, HudPanel>::new(app, "hud")
                .url(WebviewUrl::App("hud.html".into()))
                .position(Position::Logical(LogicalPosition::new(x, y)))
                .size(Size::Logical(LogicalSize::new(HUD_W, HUD_H)))
                .level(PanelLevel::Status)
                .no_activate(true)
                .style_mask(StyleMask::empty().borderless().nonactivating_panel())
                .collection_behavior(
                    CollectionBehavior::new()
                        .can_join_all_spaces()
                        .stationary()
                        .full_screen_auxiliary()
                        .ignores_cycle(),
                )
                .hides_on_deactivate(false)
                .has_shadow(false)
                .ignores_mouse_events(true)
                .transparent(true)
                .with_window(|w| {
                    w.decorations(false)
                        .transparent(true)
                        .visible(false)
                        .focused(false)
                        .skip_taskbar(true)
                        .resizable(false)
                })
                .build()?;
        }
        HudImpl::Window => {
            let w = WebviewWindowBuilder::new(app, "hud", WebviewUrl::App("hud.html".into()))
                .decorations(false)
                .transparent(true)
                .always_on_top(true)
                .visible_on_all_workspaces(true)
                .focused(false)
                .focusable(false)
                .skip_taskbar(true)
                .resizable(false)
                .shadow(false)
                .visible(false)
                .inner_size(HUD_W, HUD_H)
                .position(x, y)
                .build()?;
            w.set_ignore_cursor_events(true)?;
        }
    }
    Ok(())
}

fn show_hud(app: &AppHandle, show: bool) {
    let st = app.state::<HelmState>();
    match st.hud_impl {
        HudImpl::Panel => {
            if let Ok(p) = app.get_webview_panel("hud") {
                if show {
                    p.show(); // orderFrontRegardless, never makeKey
                } else {
                    p.hide();
                }
            }
        }
        HudImpl::Window => {
            if let Some(w) = app.get_webview_window("hud") {
                let _ = if show { w.show() } else { w.hide() };
            }
        }
    }
}

fn fire_hud(app: &AppHandle, kind: String) {
    let gen = app.state::<HelmState>().generation.fetch_add(1, Ordering::SeqCst) + 1;
    let a = app.clone();
    let k = kind.clone();
    let _ = app.run_on_main_thread(move || {
        show_hud(&a, true);
        let _ = a.emit_to("hud", "hud", k);
    });
    let a = app.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(HUD_TOTAL_MS));
        if a.state::<HelmState>().generation.load(Ordering::SeqCst) == gen {
            let b = a.clone();
            let _ = a.run_on_main_thread(move || show_hud(&b, false));
        }
    });
}

#[tauri::command]
fn preview_hud(app: AppHandle, kind: String) {
    fire_hud(&app, kind);
}

#[tauri::command]
fn preview_hud_delayed(app: AppHandle, kind: String, ms: u64) {
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(ms));
        fire_hud(&app, kind);
    });
}

#[tauri::command]
fn set_theme(app: AppHandle, mode: String) {
    let theme = match mode.as_str() {
        "light" => Some(Theme::Light),
        "dark" => Some(Theme::Dark),
        _ => None,
    };
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_theme(theme);
    }
}

#[tauri::command]
fn open_system_settings() {
    let _ = std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent")
        .spawn();
}

fn show_settings(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn snapshot_sequence(app: AppHandle, dir: String) {
    let main = app.get_webview_window("main").unwrap();
    let hud = app.get_webview_window("hud").unwrap();
    let step = |ms| thread::sleep(Duration::from_millis(ms));
    step(1500);
    set_theme(app.clone(), "light".into());
    step(500);
    snapshot::snapshot(&main, format!("{dir}/settings-light.png"));
    step(800);
    set_theme(app.clone(), "dark".into());
    step(500);
    snapshot::snapshot(&main, format!("{dir}/settings-dark.png"));
    step(800);
    fire_hud(&app, "left-third".into());
    step(450);
    snapshot::snapshot(&hud, format!("{dir}/hud-left-third.png"));
    step(1500);
    fire_hud(&app, "next-display".into());
    step(450);
    snapshot::snapshot(&hud, format!("{dir}/hud-next-display.png"));
}

fn main() {
    let hud_impl = match arg_value("hud").as_deref() {
        Some("window") => HudImpl::Window,
        _ => HudImpl::Panel,
    };
    eprintln!("[helm] hud impl = {hud_impl:?}");

    tauri::Builder::default()
        .plugin(tauri_nspanel::init())
        .manage(HelmState {
            hud_impl,
            generation: AtomicU64::new(0),
        })
        .invoke_handler(tauri::generate_handler![
            preview_hud,
            preview_hud_delayed,
            set_theme,
            open_system_settings
        ])
        .setup(move |app| {
            // Menu-bar utility: no Dock icon, no app menu.
            app.set_activation_policy(ActivationPolicy::Accessory);

            let handle = app.handle().clone();
            create_hud(&handle, hud_impl)?;

            // Tray
            let open = MenuItem::with_id(app, "open", "Helm Settings…", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit Helm", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &quit])?;
            TrayIconBuilder::with_id("helm")
                .icon_templated(Image::from_bytes(include_bytes!("../icons/tray.png"))?)
                .menu(&menu)
                .show_menu_on_left_click(true)
                .on_menu_event(|app, e| match e.id.as_ref() {
                    "open" => show_settings(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;

            if let Some(mode) = arg_value("theme") {
                set_theme(handle.clone(), mode);
            }
            if has_flag("no-settings") {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.hide();
                }
            } else {
                show_settings(&handle);
            }
            if let Some(dir) = arg_value("snapshot") {
                let h = handle.clone();
                thread::spawn(move || snapshot_sequence(h, dir));
            }
            if has_flag("hud-test") {
                let h = handle.clone();
                thread::spawn(move || {
                    thread::sleep(Duration::from_secs(3));
                    eprintln!("[helm] hud-test firing");
                    fire_hud(&h, "left-third".into());
                });
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running Helm");
}
