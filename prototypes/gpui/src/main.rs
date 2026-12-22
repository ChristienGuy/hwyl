//! Helm UI prototype — GPUI 0.3 + gpui-kit (gpui-component) 1.1.
//! Throwaway: settings window + non-activating HUD, fake data only.
//!
//! Flags:
//!   --hud-test        fire a "LEFT ⅓" HUD 3s after launch (focus test)
//!   --hud-hold=MS     override the HUD hold time (for screenshots)
//!   --mode=light|dark force appearance at launch
//!   --dock            stay a Regular app (default: Accessory, no Dock icon)

mod hud;
mod native;
#[cfg(feature = "snapshot")]
mod snapshot;
#[cfg(not(feature = "snapshot"))]
mod snapshot {
    pub async fn run<T>(_: String, _: gpui_kit::AnyWindowHandle, _: T, _: &mut gpui_kit::AsyncApp) {
        eprintln!("built without --features snapshot");
    }
}

use std::time::Duration;

use gpui_kit::component::{
    button::{Button, ButtonVariants},
    switch::Switch,
    theme::{Theme, ThemeMode},
};
use gpui_kit::*;
use gpui_kit::prelude::FluentBuilder;

use hud::{HudRegion, show_hud};

// ---------------------------------------------------------------- palette

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Hsla,
    pub surface: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub line: Hsla,
    pub violet: Hsla,
    pub violet_soft: Hsla,
    pub teal: Hsla,
    pub amber: Hsla,
    pub green: Hsla,
    pub red: Hsla,
}

impl Palette {
    pub fn new(dark: bool) -> Self {
        if dark {
            Palette {
                bg: rgb(0x151417).into(),
                surface: rgb(0x1d1c21).into(),
                text: rgb(0xe8e6ee).into(),
                muted: rgb(0x8d8996).into(),
                line: rgb(0x2e2c35).into(),
                violet: rgb(0xa78bfa).into(),
                violet_soft: rgba(0xa78bfa1f).into(),
                teal: rgb(0x2dd4bf).into(),
                amber: rgb(0xfbbf24).into(),
                green: rgb(0x4ade80).into(),
                red: rgb(0xf87171).into(),
            }
        } else {
            Palette {
                bg: rgb(0xfbfaf8).into(),
                surface: rgb(0xffffff).into(),
                text: rgb(0x1c1b1f).into(),
                muted: rgb(0x77737f).into(),
                line: rgb(0xe7e4ea).into(),
                violet: rgb(0x7c3aed).into(),
                violet_soft: rgba(0x7c3aed14).into(),
                teal: rgb(0x0d9488).into(),
                amber: rgb(0xd97706).into(),
                green: rgb(0x16a34a).into(),
                red: rgb(0xdc2626).into(),
            }
        }
    }
}

pub const MONO: &str = "Menlo";

// ---------------------------------------------------------------- data

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Halves,
    Whole,
    Display,
}

struct Shortcut {
    name: &'static str,
    key: &'static str,
    kind: Kind,
}

const SHORTCUTS: &[Shortcut] = &[
    Shortcut { name: "Left half / thirds", key: "←", kind: Kind::Halves },
    Shortcut { name: "Right half / thirds", key: "→", kind: Kind::Halves },
    Shortcut { name: "Maximise", key: "Space", kind: Kind::Whole },
    Shortcut { name: "Centre", key: "↓", kind: Kind::Whole },
    Shortcut { name: "Restore", key: "↑", kind: Kind::Whole },
    Shortcut { name: "Previous display", key: "[", kind: Kind::Display },
    Shortcut { name: "Next display", key: "]", kind: Kind::Display },
];

// ---------------------------------------------------------------- settings view

pub struct Settings {
    selected: usize,
    launch_at_login: bool,
    pub forced: Option<ThemeMode>,
    hud_hold: Duration,
    _appearance: Option<Subscription>,
}

impl Settings {
    fn dark(&self, window: &Window) -> bool {
        match self.forced {
            Some(m) => m.is_dark(),
            None => ThemeMode::from(window.appearance()).is_dark(),
        }
    }

    pub fn set_forced(&mut self, forced: Option<ThemeMode>, window: &mut Window, cx: &mut Context<Self>) {
        self.forced = forced;
        let mode = forced.unwrap_or_else(|| window.appearance().into());
        apply_theme(mode, window, cx);
        cx.notify();
    }

    fn fire(&self, region: HudRegion, cx: &mut Context<Self>) {
        let dark = self.forced.map(|m| m.is_dark());
        show_hud(region, dark, self.hud_hold, cx);
    }
}

/// Switch gpui-component's theme and recolour its primary to Helm violet.
pub fn apply_theme(mode: ThemeMode, window: &mut Window, cx: &mut App) {
    Theme::change(mode, Some(window), cx);
    let p = Palette::new(mode.is_dark());
    Theme::update(cx, |t| {
        t.primary = p.violet;
        t.primary_hover = p.violet.opacity(0.9);
        t.primary_active = p.violet.opacity(0.8);
        t.primary_foreground = gpui_kit::white();
        t.button_primary = p.violet;
        t.button_primary_hover = p.violet.opacity(0.9);
        t.button_primary_active = p.violet.opacity(0.8);
        t.button_primary_foreground = gpui_kit::white();
        t.switch_thumb = gpui_kit::white();
        t.ring = p.violet;
        t.radius = px(6.);
    });
}

fn section_label(text: &str, trailing: Option<String>, p: Palette) -> impl IntoElement {
    div()
        .flex()
        .justify_between()
        .items_end()
        .pb_2()
        .mb_1()
        .border_b_1()
        .border_color(p.line)
        .child(
            div()
                .font_family(MONO)
                .text_size(px(11.))
                .text_color(p.muted)
                .child(text.to_uppercase()),
        )
        .children(trailing.map(|t| {
            div()
                .font_family(MONO)
                .text_size(px(11.))
                .text_color(p.muted)
                .child(t)
        }))
}

fn keycap(label: &str, color: Hsla, p: Palette) -> impl IntoElement {
    div()
        .min_w(px(24.))
        .h(px(22.))
        .px(px(6.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(5.))
        .border_1()
        .border_color(p.line)
        .font_family(MONO)
        .text_size(px(12.))
        .text_color(color)
        .child(label.to_string())
}

fn dot(color: Hsla) -> impl IntoElement {
    div().size(px(7.)).rounded_full().bg(color)
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::new(self.dark(window));

        let rows = SHORTCUTS.iter().enumerate().map(|(i, s)| {
            let selected = i == self.selected;
            let accent = match s.kind {
                Kind::Halves => p.teal,
                Kind::Whole => p.violet,
                Kind::Display => p.amber,
            };
            div()
                .id(("row", i))
                .h(px(36.))
                .flex()
                .items_center()
                .justify_between()
                .pl(px(14.))
                .pr(px(10.))
                .border_l_2()
                .border_color(if selected { p.violet } else { transparent_black() })
                .when(selected, |d| d.bg(p.violet_soft))
                .hover(|d| d.bg(p.violet_soft))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selected = i;
                    cx.notify();
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(div().size(px(6.)).rounded(px(1.5)).bg(accent))
                        .child(div().text_size(px(14.)).text_color(p.text).child(s.name)),
                )
                .child(
                    div()
                        .flex()
                        .gap_1()
                        .child(keycap("✦", p.violet, p))
                        .child(keycap(s.key, p.text, p)),
                )
        });

        let preview = |id: &'static str, label: &'static str, region: HudRegion| {
            Button::new(id)
                .outline()
                .compact()
                .label(label)
                .on_click(cx.listener(move |this, _, _, cx| this.fire(region, cx)))
        };

        let mode_btn = |id: &'static str, label: &'static str, mode: Option<ThemeMode>, active: bool| {
            div()
                .id(id)
                .px(px(8.))
                .py(px(3.))
                .rounded(px(4.))
                .font_family(MONO)
                .text_size(px(11.))
                .cursor_pointer()
                .text_color(if active { p.violet } else { p.muted })
                .when(active, |d| d.bg(p.violet_soft))
                .hover(|d| d.text_color(p.text))
                .child(label)
                .on_click(cx.listener(move |this, _, window, cx| this.set_forced(mode, window, cx)))
        };

        div()
            .size_full()
            .bg(p.bg)
            .text_color(p.text)
            .px(px(36.))
            .py(px(28.))
            .flex()
            .flex_col()
            .gap(px(22.))
            // header
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().text_size(px(18.)).text_color(p.violet).child("✦"))
                            .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child("Helm"))
                            .child(
                                div()
                                    .font_family(MONO)
                                    .text_size(px(11.))
                                    .text_color(p.muted)
                                    .child("caps lock → hyper"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .p(px(2.))
                            .rounded(px(6.))
                            .border_1()
                            .border_color(p.line)
                            .child(mode_btn("m-sys", "auto", None, self.forced.is_none()))
                            .child(mode_btn("m-light", "light", Some(ThemeMode::Light), self.forced == Some(ThemeMode::Light)))
                            .child(mode_btn("m-dark", "dark", Some(ThemeMode::Dark), self.forced == Some(ThemeMode::Dark))),
                    ),
            )
            // shortcuts
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(section_label("Shortcuts", Some(format!("{} shortcuts", SHORTCUTS.len())), p))
                    .children(rows),
            )
            // lower: permissions | HUD previews
            .child(div().flex().gap(px(32.)).child(div().flex_1().flex().flex_col()
                    .child(section_label("Permissions", None, p))
                    .child(
                        div()
                            .h(px(36.))
                            .pl(px(16.))
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(dot(p.green))
                            .child(div().text_size(px(14.)).child("Accessibility"))
                            .child(div().font_family(MONO).text_size(px(11.)).text_color(p.muted).child("granted")),
                    )
                    .child(
                        div()
                            .h(px(36.))
                            .pl(px(16.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_3()
                                    .child(dot(p.red))
                                    .child(div().text_size(px(14.)).child("Input Monitoring"))
                                    .child(div().font_family(MONO).text_size(px(11.)).text_color(p.red).child("not granted")),
                            )
                            .child(Button::new("open-settings").primary().compact().label("Open Settings")),
                    )
                    .child(
                        div()
                            .mt_2()
                            .h(px(36.))
                            .pl(px(16.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .border_t_1()
                            .border_color(p.line)
                            .child(div().text_size(px(14.)).child("Launch at login"))
                            .child(
                                Switch::new("login")
                                    .checked(self.launch_at_login)
                                    .color(p.violet)
                                    .on_change(cx.listener(|this, v: &bool, _, cx| {
                                        this.launch_at_login = *v;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
                    // HUD previews
                    .child(div().w(px(250.)).flex().flex_col()
                    .child(section_label("Preview HUD", None, p))
                    .child(
                        div()
                            .pt_2()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(preview("p-l2", "Left ½", HudRegion::LeftHalf))
                            .child(preview("p-l3", "Left ⅓", HudRegion::LeftThird))
                            .child(preview("p-l23", "Left ⅔", HudRegion::LeftTwoThirds))
                            .child(preview("p-r2", "Right ½", HudRegion::RightHalf))
                            .child(preview("p-max", "Maximise", HudRegion::Maximise))
                            .child(preview("p-next", "Next display", HudRegion::NextDisplay))
                            .child(
                                Button::new("p-delay")
                                    .primary()
                                    .compact()
                                    .label("Preview in 3s")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let hold = this.hud_hold;
                                        let dark = this.forced.map(|m| m.is_dark());
                                        cx.spawn(async move |_, cx| {
                                            cx.background_executor().timer(Duration::from_secs(3)).await;
                                            cx.update(|cx| show_hud(HudRegion::LeftThird, dark, hold, cx));
                                        })
                                        .detach();
                                    })),
                            ),
                    ),
            ))
    }
}

// ---------------------------------------------------------------- main

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    let val = |k: &str| args.iter().find_map(|a| a.strip_prefix(k).map(str::to_string));

    let hud_test = has("--hud-test");
    let focus_log = has("--focus-log");
    let snapshot_dir = val("--snapshot=");
    let dock = has("--dock");
    let hud_hold = Duration::from_millis(val("--hud-hold=").and_then(|v| v.parse().ok()).unwrap_or(700));
    let forced = match val("--mode=").as_deref() {
        Some("light") => Some(ThemeMode::Light),
        Some("dark") => Some(ThemeMode::Dark),
        _ => None,
    };

    gpui_kit::application().run(move |cx: &mut App| {
        gpui_kit::init(cx);

        if !dock {
            // GPUI's own API: accessory app that still shows windows (no Dock icon).
            cx.set_activation_policy(ActivationPolicy::Accessory);
        }

        let size = size(px(720.), px(560.));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size, cx))),
            titlebar: Some(TitlebarOptions {
                title: Some("Helm".into()),
                ..Default::default()
            }),
            ..Default::default()
        };

        let opened = gpui_kit::open_window(options, cx, move |window, cx| {
            let mode = forced.unwrap_or_else(|| window.appearance().into());
            apply_theme(mode, window, cx);
            cx.new(|cx| {
                let sub = cx.observe_window_appearance(window, |this: &mut Settings, window, cx| {
                    if this.forced.is_none() {
                        apply_theme(window.appearance().into(), window, cx);
                        cx.notify();
                    }
                });
                Settings {
                    selected: 0,
                    launch_at_login: true,
                    forced,
                    hud_hold,
                    _appearance: Some(sub),
                }
            })
        });

        let snapshot_dir = snapshot_dir.clone();
        cx.spawn(async move |cx| {
            let Ok((handle, view)) = opened.await else { return };
            if let Some(dir) = snapshot_dir {
                snapshot::run(dir, handle, view, cx).await;
            }
        })
        .detach();

        if !dock {
            cx.activate(true);
        }

        if focus_log {
            // Focus-test probe: print Helm's own active/key-window state on every change.
            cx.spawn(async move |cx| {
                let t0 = std::time::Instant::now();
                let mut last = String::new();
                loop {
                    let s = cx.update(|_| native::focus_state());
                    if s != last {
                        eprintln!("[focus] t+{:.2} {}", t0.elapsed().as_secs_f32(), s);
                        last = s;
                    }
                    cx.background_executor().timer(Duration::from_millis(20)).await;
                }
            })
            .detach();
        }

        if hud_test {
            cx.spawn(async move |cx| {
                cx.background_executor().timer(Duration::from_secs(3)).await;
                eprintln!("[hud-test] firing HUD");
                cx.update(|cx| show_hud(HudRegion::LeftThird, forced.map(|m| m.is_dark()), hud_hold, cx));
            })
            .detach();
        }
    });
}
