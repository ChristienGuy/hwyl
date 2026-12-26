//! Menu-bar status item: template icon + Settings / Pause / Quit menu.
//!
//! muda delivers menu clicks on the main thread through a global handler; we forward
//! them into a channel drained by a GPUI foreground task, so no polling timer runs.

use futures::StreamExt;
use futures::channel::mpsc;
use gpui_kit::{App, Global};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use crate::hyper::{self, Off};
use crate::state::AppState;

const ICON_2X: &[u8] = include_bytes!("../../resources/tray@2x.png");
/// Alpha multiplier for the icon while Hyper is off.
const PAUSED_ALPHA: f32 = 0.35;

const ID_SETTINGS: &str = "settings";
const ID_PAUSE: &str = "pause";
const ID_QUIT: &str = "quit";

struct Tray {
    icon: TrayIcon,
    pause_item: CheckMenuItem,
    active: Icon,
    paused: Icon,
}

impl Global for Tray {}

/// Builds the status item and starts handling its menu. Call once, on the main thread,
/// inside `Application::run`.
pub fn init(cx: &mut App) -> anyhow::Result<()> {
    let (rgba, w, h) = decode_png(ICON_2X)?;
    let active = Icon::from_rgba_with_scale(rgba.clone(), w, h, 2.0)?;
    let paused = Icon::from_rgba_with_scale(dim(rgba, PAUSED_ALPHA), w, h, 2.0)?;

    let settings_item = MenuItem::with_id(ID_SETTINGS, "Settings…", true, None);
    let pause_item = CheckMenuItem::with_id(ID_PAUSE, "Pause Hwyl", true, false, None);
    let quit_item = MenuItem::with_id(ID_QUIT, "Quit Hwyl", true, None);
    let menu = Menu::with_items(&[
        &settings_item,
        &pause_item,
        &PredefinedMenuItem::separator(),
        &quit_item,
    ])?;

    let icon = TrayIconBuilder::new()
        .with_id("hwyl")
        .with_icon_templated(active.clone())
        .with_menu(Box::new(menu))
        .with_tooltip("Hwyl")
        .with_autosave_name("me.chrisguy.hwyl.tray")
        .build()?;

    cx.set_global(Tray {
        icon,
        pause_item,
        active,
        paused,
    });

    // Keep tray UI in sync with state, whoever changes it.
    cx.observe_global::<AppState>(sync).detach();
    hyper::observe(cx, sync);

    let (tx, mut rx) = mpsc::unbounded::<MenuEvent>();
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event| {
        let _ = tx.unbounded_send(event);
    })));
    cx.spawn(async move |cx| {
        while let Some(event) = rx.next().await {
            cx.update(|cx| handle(event, cx));
        }
    })
    .detach();

    Ok(())
}

fn handle(event: MenuEvent, cx: &mut App) {
    match event.id().as_ref() {
        ID_SETTINGS => crate::settings::open(cx),
        ID_PAUSE => {
            let paused = !cx.global::<AppState>().paused;
            // `global_mut` notifies observers, which calls `sync`.
            cx.global_mut::<AppState>().paused = paused;
            log::info!("{}", if paused { "paused" } else { "resumed" });
        }
        ID_QUIT => {
            log::info!("quit");
            cx.quit();
        }
        other => log::warn!("unknown menu item {other}"),
    }
}

fn sync(cx: &mut App) {
    let paused = cx.global::<AppState>().paused;
    // Dim too while Hyper can't run: a permission is missing, or it failed.
    let off = matches!(hyper::off(cx), Some(Off::Paused | Off::NotStarted));
    let tray = cx.global::<Tray>();
    // Check items toggle themselves on click; set explicitly so state stays the source of truth.
    tray.pause_item.set_checked(paused);
    let icon = if off { &tray.paused } else { &tray.active };
    if let Err(err) = tray.icon.set_icon_templated(Some(icon.clone())) {
        log::warn!("tray icon update failed: {err}");
    }
}

fn decode_png(bytes: &[u8]) -> anyhow::Result<(Vec<u8>, u32, u32)> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = decoder.read_info()?;
    let mut buf = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or_else(|| anyhow::anyhow!("png too large"))?
    ];
    let info = reader.next_frame(&mut buf)?;
    anyhow::ensure!(
        info.color_type == png::ColorType::Rgba && info.bit_depth == png::BitDepth::Eight,
        "tray icon must decode to 8-bit RGBA, got {:?}/{:?}",
        info.color_type,
        info.bit_depth
    );
    buf.truncate(info.buffer_size());
    Ok((buf, info.width, info.height))
}

fn dim(mut rgba: Vec<u8>, factor: f32) -> Vec<u8> {
    for px in rgba.as_chunks_mut::<4>().0 {
        px[3] = (px[3] as f32 * factor).round() as u8;
    }
    rgba
}
