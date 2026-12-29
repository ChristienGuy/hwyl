//! Menu-bar status item: template icon + Settings / Pause / Quit menu,
//! with Update at its top while there is a newer version.
//!
//! muda delivers menu clicks on the main thread through a global handler; we forward
//! them into a channel drained by a GPUI foreground task, so no polling timer runs.

use futures::StreamExt;
use futures::channel::mpsc;
use gpui_kit::{App, Global};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use crate::config::Config;
use crate::readiness::{self, Off};
use crate::settings;
use crate::updates::{self, Offer};

const ICON_2X: &[u8] = include_bytes!("../../resources/tray@2x.png");
/// Alpha multiplier for the icon while Hyper is off.
const PAUSED_ALPHA: f32 = 0.35;

const ID_UPDATE: &str = "update";
const ID_SETTINGS: &str = "settings";
const ID_PAUSE: &str = "pause";
const ID_QUIT: &str = "quit";

/// What the menu says about a newer version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line {
    Update,
    Updating,
    /// As they may have seen nothing else of it.
    Failed,
}

impl Line {
    fn text(self) -> &'static str {
        match self {
            Line::Update => "Update Hwyl",
            Line::Updating => "Updating…",
            Line::Failed => "Update Failed, Try Again",
        }
    }

    fn put_on(self, item: &MenuItem) {
        item.set_text(self.text());
        item.set_enabled(self != Line::Updating);
    }
}

struct Tray {
    icon: TrayIcon,
    menu: Menu,
    /// About a newer version, and the line under it: in the menu only while
    /// `offered`.
    update: (MenuItem, PredefinedMenuItem),
    offered: Option<Line>,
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

    let update = (
        MenuItem::with_id(ID_UPDATE, Line::Update.text(), true, None),
        PredefinedMenuItem::separator(),
    );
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
        .with_menu(Box::new(menu.clone()))
        .with_tooltip("Hwyl")
        .with_autosave_name("me.chrisguy.hwyl.tray")
        .build()?;

    cx.set_global(Tray {
        icon,
        menu,
        update,
        offered: None,
        pause_item,
        active,
        paused,
    });

    // Keep tray UI in sync with state, whoever changes it.
    readiness::on_change(cx, sync);
    follow_updates(offer_update, cx);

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

/// Calls `f` when [`update_line`] may give something else.
fn follow_updates(f: fn(&mut App), cx: &mut App) {
    readiness::on_change(cx, f);
    cx.observe_global::<Config>(f).detach();
    updates::on_change(cx, f);
}

fn handle(event: MenuEvent, cx: &mut App) {
    match event.id().as_ref() {
        ID_UPDATE => updates::update(cx),
        ID_SETTINGS => {
            crate::settings::open(cx);
            crate::onboarding::skip(cx);
        }
        ID_PAUSE => {
            // Always another answer, which calls `sync`.
            readiness::set_paused(!readiness::now(cx).paused, cx);
        }
        ID_QUIT => {
            log::info!("quit");
            cx.quit();
        }
        other => log::warn!("unknown menu item {other}"),
    }
}

fn sync(cx: &mut App) {
    let ready = readiness::now(cx);
    // Dim too while Hyper can't run: a permission is missing, or it failed.
    let off = ready.off.is_some_and(|off| off != Off::Disabled);
    let tray = cx.global::<Tray>();
    // Check items toggle themselves on click; set explicitly so state stays the source of truth.
    tray.pause_item.set_checked(ready.paused);
    let icon = if off { &tray.paused } else { &tray.active };
    if let Err(err) = tray.icon.set_icon_templated(Some(icon.clone())) {
        log::warn!("tray icon update failed: {err}");
    }
}

/// What belongs in the menu.
fn update_line(cx: &App) -> Option<Line> {
    Some(match settings::update_in_sight(cx)? {
        Offer::Updating => Line::Updating,
        Offer::Update if updates::failed_untold(cx).is_some() => Line::Failed,
        Offer::Update => Line::Update,
    })
}

/// Puts it in the menu, changes it, or takes it out.
fn offer_update(cx: &mut App) {
    let offer = update_line(cx);
    if cx.global::<Tray>().offered == offer {
        return;
    }
    let tray = cx.global_mut::<Tray>();
    let (item, line) = &tray.update;
    if let Some(offer) = offer {
        offer.put_on(item);
    }
    let changed = match (tray.offered, offer) {
        (None, Some(_)) => tray.menu.insert_items(&[item, line], 0),
        (Some(_), None) => tray.menu.remove(item).and_then(|()| tray.menu.remove(line)),
        _ => Ok(()),
    };
    match changed {
        Ok(()) => {
            tray.offered = offer;
            log::info!("menu says about an update: {:?}", offer.map(Line::text));
        }
        Err(err) => log::warn!("menu update failed: {err}"),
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

/// Needs GPUI's test app: `cargo test -p hwyl --features snapshot`.
#[cfg(all(test, feature = "snapshot"))]
mod tests {
    use gpui_kit::TestAppContext;
    use platform::permissions::Accessibility;
    use platform::updater::Pretend;

    use super::*;
    use crate::hyper::POLL;
    use crate::readiness::app_tests::{Mac, pass};
    use crate::readiness::{Permission, Readiness, pretend};

    fn answer(missing: &[Permission], off: Option<Off>) -> Readiness {
        Readiness {
            missing: missing.to_vec(),
            paused: off == Some(Off::Paused),
            off,
        }
    }

    /// What [`follow_updates`] last had the menu say.
    struct Seen(Option<Line>);
    impl Global for Seen {}

    fn follow(cx: &mut App) {
        cx.set_global(Seen(None));
        updates::pretend(cx);
        follow_updates(|cx| cx.global_mut::<Seen>().0 = update_line(cx), cx);
    }

    fn seen(cx: &mut TestAppContext) -> Option<Line> {
        cx.update(|cx| cx.global::<Seen>().0)
    }

    #[gpui_kit::test]
    fn update_is_offered_when_known_and_nothing_is_wrong(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_global(Config::default());
            // No check yet, then nothing newer.
            assert_eq!(update_line(cx), None);
            updates::force(None, cx);
            assert_eq!(update_line(cx), None);

            updates::force(Some("999.0.0"), cx);
            let missing = &[Permission::InputMonitoring];
            for (ready, offered) in [
                (answer(&[], None), Some(Line::Update)),
                (answer(&[], Some(Off::Paused)), Some(Line::Update)),
                (answer(&[], Some(Off::NotStarted)), Some(Line::Update)),
                (answer(&[], Some(Off::Disabled)), Some(Line::Update)),
                (answer(missing, Some(Off::Missing)), None),
                (answer(missing, Some(Off::Paused)), None),
                (answer(&[], Some(Off::Stuck)), None),
            ] {
                pretend(ready.clone(), cx);
                assert_eq!(update_line(cx), offered, "{ready:?}");
            }
            pretend(answer(&[], None), cx);

            cx.global_mut::<Config>().check_for_updates = false;
            assert_eq!(update_line(cx), None);
        });
    }

    #[gpui_kit::test]
    fn an_install_shows_from_press_to_failure_and_back(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_global(Config::default());
            updates::pretend(cx);
            updates::pretend_found("999.0.0", cx);
            assert_eq!(update_line(cx), Some(Line::Update));

            updates::update(cx);
            // Whatever is wrong with the permissions.
            pretend(answer(&[], Some(Off::Stuck)), cx);
            assert_eq!(update_line(cx), Some(Line::Updating));
            updates::pretend_next(Pretend::Failed, cx);
        });
        cx.run_until_parked();
        cx.update(|cx| {
            assert_eq!(update_line(cx), None);
            pretend(answer(&[], None), cx);
            assert_eq!(update_line(cx), Some(Line::Failed));
            // Settings said it.
            updates::told(cx);
            assert_eq!(update_line(cx), Some(Line::Update));
        });
    }

    #[gpui_kit::test]
    fn the_menu_item_installs_and_follows(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_global(Config::default());
            follow(cx);
        });
        cx.update(|cx| updates::pretend_found("999.0.0", cx));
        cx.run_until_parked();
        assert_eq!(seen(cx), Some(Line::Update));
        let id = tray_icon::menu::MenuId::new(ID_UPDATE);
        cx.update(|cx| handle(MenuEvent { id }, cx));
        assert_eq!(seen(cx), Some(Line::Updating));
    }

    #[gpui_kit::test]
    fn an_update_leaves_the_menu_with_a_permission_also_while_paused(cx: &mut TestAppContext) {
        let mac = Mac::running(cx);
        cx.update(follow);
        cx.update(|cx| updates::pretend_found("999.0.0", cx));
        cx.run_until_parked();
        for paused in [false, true] {
            cx.update(|cx| readiness::set_paused(paused, cx));
            assert_eq!(seen(cx), Some(Line::Update));
            mac.allow(Accessibility::Off, true);
            pass(POLL, cx);
            assert_eq!(seen(cx), None, "paused: {paused}");
            mac.allow(Accessibility::AllApps, true);
            pass(POLL, cx);
            assert_eq!(seen(cx), Some(Line::Update), "paused: {paused}");
        }
    }

    #[test]
    fn it_cannot_be_clicked_while_updating() {
        let item = MenuItem::with_id(ID_UPDATE, "", true, None);
        for (line, text, enabled) in [
            (Line::Update, "Update Hwyl", true),
            (Line::Updating, "Updating…", false),
            (Line::Failed, "Update Failed, Try Again", true),
        ] {
            line.put_on(&item);
            assert_eq!((item.text().as_str(), item.is_enabled()), (text, enabled));
        }
    }

    #[gpui_kit::test]
    fn automatic_updates_are_not_in_the_menu(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_global(Config {
                update_automatically: true,
                ..Config::default()
            });
            // This build can't: someone has to.
            updates::force(Some("999.0.0"), cx);
            assert_eq!(update_line(cx), Some(Line::Update));
            updates::pretend(cx);
            let version = || "999.0.0".to_owned();
            updates::pretend_found(&version(), cx);
            assert_eq!(update_line(cx), None);
            // Nor one they pressed Update for, beside the version.
            updates::update(cx);
            assert_eq!(update_line(cx), None);
            updates::pretend_next(Pretend::Failed, cx);
            assert_eq!(update_line(cx), None);
            // It would never go in.
            let (version, alone) = (version(), false);
            updates::pretend_next(Pretend::Found { version, alone }, cx);
            assert_eq!(update_line(cx), Some(Line::Update));
        });
    }
}
