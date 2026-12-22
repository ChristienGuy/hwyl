//! Every kit component in one window.
//!
//! ```sh
//! cargo run -p kit --example gallery                     # follows system appearance
//! cargo run -p kit --example gallery -- --mode=dark      # force light|dark
//! cargo run -p kit --example gallery -- --fonts          # print which mono fonts GPUI resolves
//! cargo run -p kit --example gallery --features snapshot -- --snapshot
//!     # writes crates/kit/screenshots/gallery-{light,dark}.png and quits
//! ```

use gpui::{
    App, AppContext as _, Bounds, Context, Entity, FontWeight, IntoElement, ParentElement, Render,
    Styled, Subscription, TitlebarOptions, Window, WindowBounds, WindowOptions, div, px, size,
};
use kit::{
    ActiveTheme, Button, ButtonSize, Direction, DisplayMove, Key, Keycap, Marker, MiniScreen, Mode,
    Region, Row, SectionLabel, Segmented, Status, StatusDot, Theme, Toggle, Tooltip,
};

struct Shortcut {
    name: &'static str,
    key: Key,
    kind: Kind,
}

#[derive(Clone, Copy)]
enum Kind {
    Halves,
    Whole,
    Display,
}

fn shortcuts() -> [Shortcut; 4] {
    [
        Shortcut {
            name: "Left half / thirds",
            key: Key::LEFT,
            kind: Kind::Halves,
        },
        Shortcut {
            name: "Right half / thirds",
            key: Key::RIGHT,
            kind: Kind::Halves,
        },
        Shortcut {
            name: "Maximise",
            key: Key::SPACE,
            kind: Kind::Whole,
        },
        Shortcut {
            name: "Next display",
            key: Key::char(']'),
            kind: Kind::Display,
        },
    ]
}

struct Gallery {
    selected: usize,
    launch_at_login: bool,
    sounds: bool,
    /// `None` follows the system.
    forced: Option<Mode>,
    _appearance: Subscription,
}

impl Gallery {
    fn new(forced: Option<Mode>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let appearance = cx.observe_window_appearance(window, |this: &mut Self, window, cx| {
            if this.forced.is_none() {
                Theme::for_appearance(window.appearance()).apply(cx);
            }
        });
        let gallery = Self {
            selected: 0,
            launch_at_login: true,
            sounds: false,
            forced,
            _appearance: appearance,
        };
        gallery.apply_theme(window, cx);
        gallery
    }

    fn apply_theme(&self, window: &Window, cx: &mut App) {
        match self.forced {
            Some(mode) => Theme::new(mode).apply(cx),
            None => Theme::for_appearance(window.appearance()).apply(cx),
        }
    }

    fn set_forced(&mut self, forced: Option<Mode>, window: &mut Window, cx: &mut Context<Self>) {
        self.forced = forced;
        self.apply_theme(window, cx);
        cx.notify();
    }
}

fn keys(id: &'static str, ix: usize, key: Key) -> impl IntoElement {
    div()
        .flex()
        .gap(px(4.))
        .child(Keycap::hyper((id, ix * 2)))
        .child(Keycap::new((id, ix * 2 + 1), key))
}

fn mono(text: impl Into<gpui::SharedString>, cx: &App) -> impl IntoElement {
    let t = cx.theme();
    div()
        .font_family(t.fonts.mono.clone())
        .text_size(t.fonts.mono_size)
        .text_color(t.colors.text_muted)
        .child(text.into())
}

fn column() -> gpui::Div {
    div().flex().flex_col()
}

impl Render for Gallery {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.theme().clone();
        let c = t.colors;

        let mode_ix = match self.forced {
            None => 0,
            Some(Mode::Light) => 1,
            Some(Mode::Dark) => 2,
        };
        let header = div()
            .flex()
            .justify_between()
            .items_center()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(t.space.sm)
                    .child(div().text_size(px(18.)).text_color(c.violet).child("✦"))
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Helm kit"),
                    )
                    .child(mono("component gallery", cx)),
            )
            .child(
                Segmented::new("mode")
                    .option("auto")
                    .option("light")
                    .option("dark")
                    .selected(mode_ix)
                    .on_select({
                        let view = cx.entity();
                        move |ix, window, cx| {
                            let forced = [None, Some(Mode::Light), Some(Mode::Dark)][ix];
                            view.update(cx, |g, cx| g.set_forced(forced, window, cx));
                        }
                    }),
            );

        let shortcuts = shortcuts();
        let count = shortcuts.len();
        let rows = shortcuts.into_iter().enumerate().map(|(i, s)| {
            let accent = match s.kind {
                Kind::Halves => c.teal,
                Kind::Whole => c.violet,
                Kind::Display => c.amber,
            };
            Row::new(("shortcut", i))
                .selected(i == self.selected)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selected = i;
                    cx.notify();
                }))
                .leading(Marker::new(accent))
                .child(s.name)
                .trailing(keys("row-key", i, s.key))
        });

        let status = column()
            .flex_1()
            .child(SectionLabel::new("Status").count(3))
            .child(
                Row::new("ax")
                    .leading(StatusDot::new(Status::Ok))
                    .child("Accessibility")
                    .child(mono("granted", cx)),
            )
            .child(
                Row::new("login-items")
                    .leading(StatusDot::new(Status::Warn))
                    .child("Login item")
                    .child(mono("needs approval", cx)),
            )
            .child(
                Row::new("im")
                    .leading(StatusDot::new(Status::Error))
                    .child("Input Monitoring")
                    .child(
                        div()
                            .font_family(t.fonts.mono.clone())
                            .text_size(t.fonts.mono_size)
                            .text_color(c.red)
                            .child("not granted"),
                    )
                    .trailing(
                        Button::primary("open-settings")
                            .size(ButtonSize::Small)
                            .child("Open Settings"),
                    ),
            );

        let toggles = column()
            .flex_1()
            .child(SectionLabel::new("Toggles"))
            .child(
                Row::new("login").child("Launch at login").trailing(
                    Toggle::new("login-toggle")
                        .label("Launch at login")
                        .checked(self.launch_at_login)
                        .on_change({
                            let view = cx.entity();
                            move |v, _, cx| {
                                view.update(cx, |g, cx| {
                                    g.launch_at_login = v;
                                    cx.notify();
                                })
                            }
                        }),
                ),
            )
            .child(
                Row::new("sounds").child("Play sounds").trailing(
                    Toggle::new("sounds-toggle")
                        .label("Play sounds")
                        .checked(self.sounds)
                        .on_change({
                            let view = cx.entity();
                            move |v, _, cx| {
                                view.update(cx, |g, cx| {
                                    g.sounds = v;
                                    cx.notify();
                                })
                            }
                        }),
                ),
            )
            .child(
                Row::new("locked").child("Managed by profile").trailing(
                    Toggle::new("locked-toggle")
                        .label("Managed by profile")
                        .checked(true)
                        .disabled(true),
                ),
            );

        let buttons = column().child(SectionLabel::new("Buttons & keys")).child(
            div()
                .pt(t.space.md)
                .flex()
                .items_center()
                .gap(t.space.sm)
                .child(Button::primary("b-primary").child("Primary"))
                .child(Button::outline("b-outline").child("Outline"))
                .child(Button::ghost("b-ghost").child("Ghost"))
                .child(div().w(t.space.md))
                .child(
                    Button::primary("b-primary-sm")
                        .size(ButtonSize::Small)
                        .child("Small"),
                )
                .child(
                    Button::outline("b-outline-sm")
                        .size(ButtonSize::Small)
                        .child("Left ⅓"),
                )
                .child(
                    Button::ghost("b-ghost-sm")
                        .size(ButtonSize::Small)
                        .child("Reset"),
                )
                .child(
                    Button::outline("b-disabled")
                        .size(ButtonSize::Small)
                        .disabled(true)
                        .child("Disabled"),
                )
                .child(div().flex_1())
                .child(keys("btn-key", 0, Key::char('[')))
                .child(keys("btn-key", 1, Key::char(']'))),
        );

        // Every legend, to check glyph coverage and optical centring; the last
        // keycap carries a forced-open tooltip for review.
        let all_keys: Vec<Key> = Key::NAMED
            .iter()
            .cloned()
            .chain([
                Key::function(1),
                Key::function(12),
                Key::char('t'),
                Key::char('7'),
            ])
            .collect();
        let keycaps = column()
            .child(SectionLabel::new("Keycaps").count(all_keys.len()))
            .child(
                div()
                    .pt(t.space.md)
                    .flex()
                    .items_start()
                    .gap(px(6.))
                    .children(
                        all_keys
                            .into_iter()
                            .enumerate()
                            .map(|(i, k)| Keycap::new(("keycap", i), k)),
                    )
                    .child(
                        div()
                            .ml(t.space.md)
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(Keycap::new("keycap-tip", Key::FORWARD_DELETE))
                            .child(Tooltip::new().child(Key::FORWARD_DELETE.name().clone())),
                    ),
            );

        let half = Region::new(0., 0., 0.5, 1.);
        let screens = column().child(SectionLabel::new("Mini screens")).child(
            div()
                .pt(t.space.md)
                .flex()
                .items_center()
                .gap(t.space.lg)
                .child(
                    MiniScreen::new()
                        .accent(c.teal)
                        .region(half)
                        .ghost(Region::new(0., 0., 2. / 3., 1.)),
                )
                .child(MiniScreen::new().region(Region::FULL))
                .child(
                    MiniScreen::new()
                        .ghost(Region::FULL)
                        .region(Region::new(0.3, 0.22, 0.48, 0.56)),
                )
                .child(DisplayMove::new(Direction::Left))
                .child(DisplayMove::new(Direction::Right))
                .child(
                    MiniScreen::new()
                        .size(size(px(96.), px(60.)))
                        .accent(c.teal)
                        .region(half.mirrored())
                        .active(),
                ),
        );

        div()
            .size_full()
            .bg(c.background)
            .text_color(c.text)
            .font_family(t.fonts.ui.clone())
            .px(t.space.margin)
            .py(px(28.))
            .flex()
            .flex_col()
            .gap(px(22.))
            .child(header)
            .child(
                column()
                    .child(SectionLabel::new("Shortcuts").count(count))
                    .children(rows),
            )
            .child(div().flex().gap(t.space.xxl).child(status).child(toggles))
            .child(buttons)
            .child(keycaps)
            .child(screens)
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    let forced = match args.iter().find_map(|a| a.strip_prefix("--mode=")) {
        Some("light") => Some(Mode::Light),
        Some("dark") => Some(Mode::Dark),
        _ => None,
    };
    let snapshot = has("--snapshot");
    let fonts = has("--fonts");

    gpui_platform::application().run(move |cx: &mut App| {
        kit::init(cx);
        kit::window_keys::init(cx);

        if fonts {
            let names = cx.text_system().all_font_names();
            for want in [
                "SF Mono",
                ".AppleSystemUIFontMonospaced",
                "Menlo",
                "JetBrains Mono",
            ] {
                eprintln!("[fonts] {want}: {}", names.iter().any(|n| n == want));
            }
        }

        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(860.), px(760.)),
                cx,
            ))),
            titlebar: Some(TitlebarOptions {
                title: Some("Helm kit gallery".into()),
                ..Default::default()
            }),
            ..Default::default()
        };

        let view_slot: std::rc::Rc<std::cell::RefCell<Option<Entity<Gallery>>>> =
            Default::default();
        let opened = cx.open_window(options, {
            let view_slot = view_slot.clone();
            move |window, cx| {
                let view = cx.new(|cx| Gallery::new(forced, window, cx));
                *view_slot.borrow_mut() = Some(view.clone());
                cx.new(|cx| gpui_base::Root::new(view, window, cx))
            }
        });
        cx.activate(true);

        cx.spawn(async move |cx| {
            let Ok(handle) = opened.await else {
                eprintln!("[gallery] window failed to open");
                return;
            };
            let view = view_slot.borrow_mut().take();
            if snapshot && let Some(view) = view {
                snapshot::run(handle.into(), view, cx).await;
            }
        })
        .detach();
    });
}

#[cfg(feature = "snapshot")]
mod snapshot {
    use std::time::Duration;

    use gpui::{AnyWindowHandle, AppContext as _, AsyncApp, Entity};
    use kit::Mode;

    use crate::Gallery;

    pub async fn run(handle: AnyWindowHandle, view: Entity<Gallery>, cx: &mut AsyncApp) {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/screenshots");
        let _ = std::fs::create_dir_all(dir);
        for (mode, name) in [(Mode::Light, "gallery-light"), (Mode::Dark, "gallery-dark")] {
            let _ = cx.update_window(handle, |_, window, cx| {
                view.update(cx, |g, cx| g.set_forced(Some(mode), window, cx));
            });
            cx.background_executor()
                .timer(Duration::from_millis(700))
                .await;
            kit::snapshot::capture(handle, &format!("{dir}/{name}.png"), cx);
        }
        cx.update(|cx| cx.quit());
    }
}

#[cfg(not(feature = "snapshot"))]
mod snapshot {
    pub async fn run(
        _: gpui::AnyWindowHandle,
        _: gpui::Entity<crate::Gallery>,
        _: &mut gpui::AsyncApp,
    ) {
        eprintln!("[snapshot] build with --features snapshot");
    }
}
