//! Helm UI prototype in Iced 0.14 — settings window + non-activating HUD.
//! Throwaway code: fake data only.

mod mac;
mod tokens;

use std::time::{Duration, Instant};

use iced::animation::Easing;
use iced::theme::{Mode, Palette};
use iced::widget::{button, column, container, mouse_area, row, space, text, toggler, Space};
use iced::window;
use iced::{
    Alignment, Animation, Background, Border, Color, Element, Font, Length, Point, Size,
    Subscription, Task, Theme,
};

use tokens::Tokens;

const MONO: Font = Font::with_name("Menlo");
const UI: Font = Font::DEFAULT; // "SF Pro" / ".SF NS" names did not resolve via fontdb; DEFAULT resolves to the system sans.

const FADE_IN: Duration = Duration::from_millis(120);
const HOLD: Duration = Duration::from_millis(700);
const FADE_OUT: Duration = Duration::from_millis(200);

fn main() -> iced::Result {
    iced::daemon(Helm::boot, Helm::update, Helm::view)
        .title(Helm::title)
        .theme(Helm::theme)
        .subscription(Helm::subscription)
        .default_font(UI)
        .run()
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum HudKind {
    LeftHalf,
    LeftThird,
    LeftTwoThirds,
    RightHalf,
    Maximise,
    NextDisplay,
}

impl HudKind {
    fn label(self) -> &'static str {
        match self {
            HudKind::LeftHalf => "LEFT ½",
            HudKind::LeftThird => "LEFT ⅓",
            HudKind::LeftTwoThirds => "LEFT ⅔",
            HudKind::RightHalf => "RIGHT ½",
            HudKind::Maximise => "MAXIMISE",
            HudKind::NextDisplay => "NEXT DISPLAY",
        }
    }
    fn button_label(self) -> &'static str {
        match self {
            HudKind::LeftHalf => "Left ½",
            HudKind::LeftThird => "Left ⅓",
            HudKind::LeftTwoThirds => "Left ⅔",
            HudKind::RightHalf => "Right ½",
            HudKind::Maximise => "Maximise",
            HudKind::NextDisplay => "Next display",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Snap,
    Display,
    Other,
}

struct Shortcut {
    name: &'static str,
    key: &'static str,
    kind: Kind,
}

const SHORTCUTS: [Shortcut; 7] = [
    Shortcut { name: "Left half / thirds", key: "←", kind: Kind::Snap },
    Shortcut { name: "Right half / thirds", key: "→", kind: Kind::Snap },
    Shortcut { name: "Maximise", key: "Space", kind: Kind::Other },
    Shortcut { name: "Centre", key: "↓", kind: Kind::Other },
    Shortcut { name: "Restore", key: "↑", kind: Kind::Other },
    Shortcut { name: "Previous display", key: "[", kind: Kind::Display },
    Shortcut { name: "Next display", key: "]", kind: Kind::Display },
];

struct Hud {
    id: window::Id,
    kind: HudKind,
    started: Option<Instant>,
    fade: Animation<bool>,
    fading_out: bool,
}

struct Helm {
    settings: Option<window::Id>,
    hud: Option<Hud>,
    system_mode: Mode,
    forced: Option<Mode>,
    selected: usize,
    launch_at_login: bool,
    accessory: bool,
    shot_settings: Option<String>,
    shot_hud: Option<String>,
    now: Instant,
}

#[derive(Debug, Clone)]
enum Message {
    SettingsOpened(window::Id),
    SystemTheme(Mode),
    Force(Option<Mode>),
    Select(usize),
    LaunchAtLogin(bool),
    OpenSystemSettings,
    Preview(HudKind),
    PreviewDelayed,
    HudOpened(window::Id),
    Tick(Instant),
    Closed(window::Id),
    Shoot(window::Id, String),
    Shot(String, window::Screenshot),
    Noop,
}

impl Helm {
    fn boot() -> (Self, Task<Message>) {
        let args: Vec<String> = std::env::args().collect();
        let has = |f: &str| args.iter().any(|a| a == f);
        let val = |f: &str| args.iter().position(|a| a == f).and_then(|i| args.get(i + 1).cloned());
        let forced = if has("--light") {
            Some(Mode::Light)
        } else if has("--dark") {
            Some(Mode::Dark)
        } else {
            None
        };

        let mut tasks = vec![iced::system::theme().map(Message::SystemTheme)];
        let mut settings = None;
        if !has("--no-settings") {
            let (id, open) = window::open(window::Settings {
                size: Size::new(720.0, 520.0),
                resizable: false,
                position: window::Position::Centered,
                ..window::Settings::default()
            });
            settings = Some(id);
            tasks.push(open.map(Message::SettingsOpened));
        }
        if has("--hud-test") {
            let secs = val("--hud-delay").and_then(|v| v.parse().ok()).unwrap_or(3);
            tasks.push(delayed(Duration::from_secs(secs), Message::Preview(HudKind::LeftThird)));
        }
        (
            Helm {
                settings,
                hud: None,
                system_mode: Mode::Light,
                forced,
                selected: 0,
                launch_at_login: true,
                accessory: has("--accessory"),
                shot_settings: val("--shot-settings"),
                shot_hud: val("--shot-hud"),
                now: Instant::now(),
            },
            Task::batch(tasks),
        )
    }

    fn title(&self, id: window::Id) -> String {
        if Some(id) == self.settings { "Helm".into() } else { "Helm HUD".into() }
    }

    fn dark(&self) -> bool {
        self.forced.unwrap_or(self.system_mode) == Mode::Dark
    }

    fn theme(&self, id: window::Id) -> Theme {
        let t = Tokens::new(self.dark());
        let is_hud = self.hud.as_ref().is_some_and(|h| h.id == id);
        Theme::custom(
            if is_hud { "hud" } else { "helm" },
            Palette {
                background: if is_hud { Color::TRANSPARENT } else { t.bg },
                text: t.text,
                primary: t.violet,
                success: t.green,
                warning: t.amber,
                danger: t.red,
            },
        )
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            iced::system::theme_changes().map(Message::SystemTheme),
            window::close_events().map(Message::Closed),
        ];
        if self.hud.is_some() {
            subs.push(window::frames().map(Message::Tick));
        }
        Subscription::batch(subs)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::SettingsOpened(id) => {
                let mut tasks = vec![];
                if let Some(p) = self.shot_settings.clone() {
                    tasks.push(delayed(Duration::from_millis(1200), Message::Shoot(id, p)));
                }
                if self.accessory {
                    // objc2: NSApp.setActivationPolicy(.accessory) — no Dock icon.
                    tasks.push(window::run(id, |_| mac::set_accessory()).discard());
                }
                return Task::batch(tasks);
            }
            Message::SystemTheme(mode) => self.system_mode = mode,
            Message::Force(m) => self.forced = m,
            Message::Select(i) => self.selected = i,
            Message::LaunchAtLogin(v) => self.launch_at_login = v,
            Message::OpenSystemSettings => {}
            Message::PreviewDelayed => {
                return delayed(Duration::from_secs(3), Message::Preview(HudKind::LeftThird));
            }
            Message::Preview(kind) => {
                let close = self.hud.take().map(|h| window::close(h.id)).unwrap_or(Task::none());
                let (id, open) = window::open(window::Settings {
                    size: Size::new(220.0, 150.0),
                    position: window::Position::SpecificWith(|win, mon| {
                        Point::new((mon.width - win.width) / 2.0, mon.height - win.height - 140.0)
                    }),
                    visible: true,
                    resizable: false,
                    closeable: false,
                    minimizable: false,
                    decorations: false,
                    transparent: true,
                    level: window::Level::AlwaysOnTop,
                    exit_on_close_request: false,
                    ..window::Settings::default()
                });
                self.hud = Some(Hud {
                    id,
                    kind,
                    started: None,
                    fade: Animation::new(false).duration(FADE_IN).easing(Easing::EaseOut),
                    fading_out: false,
                });
                return close.chain(open.map(Message::HudOpened));
            }
            Message::HudOpened(id) => {
                eprintln!("hud opened {:?}", Instant::now());
                let now = Instant::now();
                if let Some(h) = self.hud.as_mut().filter(|h| h.id == id) {
                    h.started = Some(now);
                    h.fade.go_mut(true, now);
                    self.now = now;
                }
                // Iced API: setIgnoresMouseEvents(true) under the hood.
                let mut tasks = vec![window::enable_mouse_passthrough(id)];
                if let Some(p) = self.shot_hud.clone() {
                    tasks.push(delayed(Duration::from_millis(450), Message::Shoot(id, p)));
                }
                return Task::batch(tasks);
            }
            Message::Tick(now) => {
                self.now = now;
                let Some(h) = self.hud.as_mut() else { return Task::none() };
                let Some(started) = h.started else { return Task::none() };
                if !h.fading_out && now.duration_since(started) >= FADE_IN + HOLD {
                    h.fading_out = true;
                    h.fade = Animation::new(true)
                        .duration(FADE_OUT)
                        .easing(Easing::EaseIn)
                        .go(false, now);
                } else if h.fading_out && !h.fade.is_animating(now) {
                    let id = h.id;
                    self.hud = None;
                    return window::close(id);
                }
            }
            Message::Closed(id) => {
                if Some(id) == self.settings {
                    self.settings = None;
                }
                if self.hud.as_ref().is_some_and(|h| h.id == id) {
                    self.hud = None;
                }
            }
            Message::Shoot(id, path) => {
                return window::screenshot(id).map(move |s| Message::Shot(path.clone(), s));
            }
            Message::Shot(path, shot) => {
                save_png(&path, &shot);
                eprintln!("saved {path} ({}x{})", shot.size.width, shot.size.height);
            }
            Message::Noop => {}
        }
        Task::none()
    }

    fn view(&self, id: window::Id) -> Element<'_, Message> {
        if let Some(h) = self.hud.as_ref().filter(|h| h.id == id) {
            return self.hud_view(h);
        }
        self.settings_view()
    }

    // ---------------------------------------------------------------- settings

    fn settings_view(&self) -> Element<'_, Message> {
        let t = Tokens::new(self.dark());

        let mode_btn = |label: &'static str, m: Option<Mode>| {
            let active = self.forced == m;
            button(text(label).font(MONO).size(11))
                .padding([3, 8])
                .on_press(Message::Force(m))
                .style(move |_, status| {
                    let hover = matches!(status, button::Status::Hovered);
                    button::Style {
                        background: active.then_some(Background::Color(t.surface)),
                        text_color: if active || hover { t.text } else { t.muted },
                        border: Border::default().rounded(5).width(if active { 1 } else { 0 }).color(t.line),
                        ..button::Style::default()
                    }
                })
        };

        let header = row![
            text("Helm").size(20).color(t.text),
            text("✦").size(14).color(t.violet),
            space::horizontal(),
            row![mode_btn("auto", None), mode_btn("light", Some(Mode::Light)), mode_btn("dark", Some(Mode::Dark))]
                .spacing(2),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        // Shortcuts
        let mut list = column![].spacing(0);
        for (i, s) in SHORTCUTS.iter().enumerate() {
            list = list.push(self.shortcut_row(i, s, t));
        }
        let shortcuts = column![
            section_label("Shortcuts", Some(format!("{} shortcuts", SHORTCUTS.len())), t),
            list,
        ]
        .spacing(8)
        .width(Length::Fill);

        // Permissions
        let perm = |name: &'static str, ok: bool| -> Element<'_, Message> {
            let dot = container(Space::new().width(7).height(7)).style(move |_| container::Style {
                background: Some(Background::Color(if ok { t.green } else { t.red })),
                border: Border::default().rounded(4),
                ..container::Style::default()
            });
            let trailing: Element<'_, Message> = if ok {
                text("granted").font(MONO).size(11).color(t.muted).into()
            } else {
                outline_button("Open Settings", Message::OpenSystemSettings, t.violet, t).into()
            };
            row![dot, text(name).size(14).color(t.text), space::horizontal(), trailing]
                .spacing(10)
                .align_y(Alignment::Center)
                .height(38)
                .into()
        };

        let launch = row![
            text("Launch at login").size(14).color(t.text),
            space::horizontal(),
            toggler(self.launch_at_login)
                .on_toggle(Message::LaunchAtLogin)
                .size(18)
                .style(move |_, status| {
                    let on = matches!(status, toggler::Status::Active { is_toggled: true } | toggler::Status::Hovered { is_toggled: true });
                    toggler::Style {
                        background: Background::Color(if on { t.violet } else { t.line }),
                        background_border_width: 0.0,
                        background_border_color: Color::TRANSPARENT,
                        foreground: Background::Color(Color::WHITE),
                        foreground_border_width: 0.0,
                        foreground_border_color: Color::TRANSPARENT,
                        text_color: None,
                        border_radius: None,
                        padding_ratio: 0.12,
                    }
                }),
        ]
        .align_y(Alignment::Center)
        .height(38);

        let previews = [
            HudKind::LeftHalf,
            HudKind::LeftThird,
            HudKind::LeftTwoThirds,
            HudKind::RightHalf,
            HudKind::Maximise,
            HudKind::NextDisplay,
        ];
        let mut preview_row = row![].spacing(6);
        for k in previews {
            let accent = if k == HudKind::NextDisplay { t.amber } else { t.teal };
            preview_row = preview_row.push(outline_button(k.button_label(), Message::Preview(k), accent, t));
        }
        let preview_row = preview_row
            .push(outline_button("Preview in 3s", Message::PreviewDelayed, t.violet, t))
            .wrap()
            .vertical_spacing(6);

        let side = column![
            section_label("Permissions", None, t),
            perm("Accessibility", true),
            perm("Input Monitoring", false),
            Space::new().height(12),
            section_label("General", None, t),
            launch,
            Space::new().height(12),
            section_label("Preview HUD", None, t),
            preview_row,
        ]
        .spacing(4)
        .width(260);

        container(
            column![header, row![shortcuts, side].spacing(36)].spacing(24),
        )
        .padding([28, 36])
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(t.bg)),
            text_color: Some(t.text),
            ..container::Style::default()
        })
        .into()
    }

    fn shortcut_row<'a>(&self, i: usize, s: &'a Shortcut, t: Tokens) -> Element<'a, Message> {
        let selected = self.selected == i;
        let bar = container(Space::new().width(2).height(22)).style(move |_| container::Style {
            background: selected.then_some(Background::Color(t.violet)),
            border: Border::default().rounded(1),
            ..container::Style::default()
        });
        let kind_color = match s.kind {
            Kind::Snap => t.teal,
            Kind::Display => t.amber,
            Kind::Other => t.muted,
        };
        let tick = container(Space::new().width(6).height(6)).style(move |_| container::Style {
            border: Border::default().rounded(1).width(1.5).color(kind_color),
            ..container::Style::default()
        });
        let content = row![
            bar,
            Space::new().width(10),
            tick,
            Space::new().width(12),
            text(s.name).size(14).color(if selected { t.text } else { t.text_soft }),
            space::horizontal(),
            row![keycap("✦", t.violet, t), keycap(s.key, t.text_soft, t)].spacing(4),
        ]
        .align_y(Alignment::Center)
        .height(38)
        .padding(iced::Padding { right: 8.0, ..iced::Padding::ZERO });

        mouse_area(container(content).style(move |_| container::Style {
            background: selected.then_some(Background::Color(t.surface)),
            border: Border::default().rounded(6),
            ..container::Style::default()
        }))
        .on_press(Message::Select(i))
        .interaction(iced::mouse::Interaction::Pointer)
        .into()
    }

    // --------------------------------------------------------------------- HUD

    fn hud_view(&self, h: &Hud) -> Element<'_, Message> {
        let t = Tokens::new(self.dark());
        let a = h.fade.interpolate(0.0f32, 1.0f32, self.now);
        let fill = if h.kind == HudKind::NextDisplay { t.amber } else { t.violet };

        let filled = move || {
            container(Space::new().width(Length::Fill).height(Length::Fill)).style(move |_| container::Style {
                background: Some(Background::Color(fill.scale_alpha(a))),
                border: Border::default().rounded(3),
                ..container::Style::default()
            })
        };
        let gap = || Space::new().width(Length::Fill).height(Length::Fill);
        let screen = |inner: Element<'static, Message>, w: f32| {
            container(inner)
                .padding(4)
                .width(w)
                .height(72)
                .style(move |_| container::Style {
                    border: Border::default().rounded(6).width(1.5).color(t.muted.scale_alpha(a)),
                    ..container::Style::default()
                })
        };

        let diagram: Element<'_, Message> = match h.kind {
            HudKind::LeftHalf => screen(row![filled().width(Length::FillPortion(1)), gap().width(Length::FillPortion(1))].into(), 124.0).into(),
            HudKind::LeftThird => screen(row![filled().width(Length::FillPortion(1)), gap().width(Length::FillPortion(2))].into(), 124.0).into(),
            HudKind::LeftTwoThirds => screen(row![filled().width(Length::FillPortion(2)), gap().width(Length::FillPortion(1))].into(), 124.0).into(),
            HudKind::RightHalf => screen(row![gap().width(Length::FillPortion(1)), filled().width(Length::FillPortion(1))].into(), 124.0).into(),
            HudKind::Maximise => screen(filled().into(), 124.0).into(),
            HudKind::NextDisplay => row![
                screen(gap().into(), 64.0),
                text("→").font(MONO).size(14).color(t.muted.scale_alpha(a)),
                screen(filled().into(), 64.0),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
        };

        container(
            column![diagram, text(h.kind.label()).font(MONO).size(12).color(t.text.scale_alpha(a))]
                .spacing(14)
                .align_x(Alignment::Center),
        )
        .center(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(t.hud_bg.scale_alpha(a))),
            border: Border::default().rounded(16).width(1).color(t.line.scale_alpha(a)),
            ..container::Style::default()
        })
        .into()
    }
}

fn save_png(path: &str, shot: &window::Screenshot) {
    let file = std::fs::File::create(path).expect("create png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), shot.size.width, shot.size.height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&shot.rgba).unwrap();
}

fn delayed(d: Duration, m: Message) -> Task<Message> {
    Task::future(async move {
        tokio::time::sleep(d).await;
        m
    })
}

fn section_label<'a>(label: &'a str, count: Option<String>, t: Tokens) -> Element<'a, Message> {
    let mut r = row![text(label.to_uppercase()).font(MONO).size(11).color(t.muted)];
    if let Some(c) = count {
        r = r.push(space::horizontal()).push(text(c).font(MONO).size(11).color(t.muted));
    }
    r.height(22).align_y(Alignment::Center).into()
}

fn keycap<'a>(label: &'a str, color: Color, t: Tokens) -> Element<'a, Message> {
    container(text(label).font(MONO).size(12).color(color))
        .padding([2, 7])
        .style(move |_| container::Style {
            border: Border::default().rounded(5).width(1).color(t.line),
            ..container::Style::default()
        })
        .into()
}

fn outline_button<'a>(label: &'a str, msg: Message, accent: Color, t: Tokens) -> button::Button<'a, Message> {
    button(text(label).size(12))
        .padding([4, 10])
        .on_press(msg)
        .style(move |_, status| {
            let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: hot.then_some(Background::Color(accent.scale_alpha(0.12))),
                text_color: t.text,
                border: Border::default()
                    .rounded(6)
                    .width(1)
                    .color(if hot { accent } else { t.line }),
                ..button::Style::default()
            }
        })
}

#[allow(dead_code)]
fn _unused(_: Message) {
    let _ = Message::Noop;
}
