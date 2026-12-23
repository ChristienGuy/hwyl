//! Design tokens for the "Quiet Tool" look, held as a GPUI global.
//!
//! ```ignore
//! kit::init(cx);                                    // light/dark from the system
//! let _sub = kit::theme::follow_system(window, cx); // keep following it
//! let t = cx.theme();                               // read tokens in render
//! ```

use std::time::Duration;

use gpui::{
    App, Context, Global, Hsla, Pixels, SharedString, Subscription, Window, WindowAppearance, px,
    rgb, rgba,
};

/// Which palette a [`Theme`] carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Light,
    Dark,
}

impl Mode {
    pub fn is_dark(self) -> bool {
        self == Mode::Dark
    }
}

impl From<WindowAppearance> for Mode {
    fn from(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Mode::Dark,
            _ => Mode::Light,
        }
    }
}

/// Colour tokens. Accents carry meaning: violet = Hyper/primary/selection and
/// whole-window actions, teal = halves & thirds, amber = display moves,
/// green/red = status.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub background: Hsla,
    pub surface: Hsla,
    pub surface_raised: Hsla,
    pub border: Hsla,
    /// Edges of keycaps, outline buttons and mini screens. Pale, as what is
    /// inside identifies them.
    pub border_strong: Hsla,
    /// The track of a control that is off.
    pub track_off: Hsla,
    pub text: Hsla,
    pub text_muted: Hsla,
    pub violet: Hsla,
    /// Text/icon colour on a violet fill.
    pub on_violet: Hsla,
    /// Translucent violet behind the selected option.
    pub violet_soft: Hsla,
    pub teal: Hsla,
    pub amber: Hsla,
    pub green: Hsla,
    pub red: Hsla,
}

impl Palette {
    pub fn light() -> Self {
        Self {
            background: rgb(0xfbfaf8).into(),
            surface: rgb(0xffffff).into(),
            surface_raised: rgb(0xf1eef5).into(),
            border: rgb(0xe7e4ea).into(),
            border_strong: rgb(0xcfcad6).into(),
            track_off: rgb(0x8b8695).into(),
            text: rgb(0x1c1b1f).into(),
            text_muted: rgb(0x6c6874).into(),
            violet: rgb(0x7c3aed).into(),
            on_violet: rgb(0xffffff).into(),
            violet_soft: rgba(0x7c3aed1e).into(),
            teal: rgb(0x0d9488).into(),
            amber: rgb(0xd97706).into(),
            green: rgb(0x16a34a).into(),
            red: rgb(0xdc2626).into(),
        }
    }

    pub fn dark() -> Self {
        Self {
            background: rgb(0x151417).into(),
            surface: rgb(0x1b1a1f).into(),
            surface_raised: rgb(0x26242c).into(),
            border: rgb(0x2e2c35).into(),
            border_strong: rgb(0x47444f).into(),
            track_off: rgb(0x6b6775).into(),
            text: rgb(0xe8e6ee).into(),
            text_muted: rgb(0x9a95a5).into(),
            violet: rgb(0xa78bfa).into(),
            on_violet: rgb(0x17131f).into(),
            violet_soft: rgba(0xa78bfa33).into(),
            teal: rgb(0x2dd4bf).into(),
            amber: rgb(0xfbbf24).into(),
            green: rgb(0x4ade80).into(),
            red: rgb(0xf87171).into(),
        }
    }
}

/// Font families and the two text sizes the look uses.
#[derive(Clone, Debug)]
pub struct Fonts {
    /// Action names, body text.
    pub ui: SharedString,
    /// Letter keycaps, segmented options, version number.
    pub mono: SharedString,
    /// Action names (~14pt).
    pub ui_size: Pixels,
    /// Segmented options, version number (~11pt).
    pub mono_size: Pixels,
}

impl Default for Fonts {
    fn default() -> Self {
        Self {
            // GPUI maps `.SystemUIFont` to SF Pro on macOS.
            ui: ".SystemUIFont".into(),
            // "SF Mono" is not registered system-wide (it ships inside
            // Terminal.app), so GPUI can't load it by name; Menlo can.
            mono: "Menlo".into(),
            ui_size: px(14.),
            mono_size: px(11.),
        }
    }
}

/// Spacing scale, in points.
#[derive(Clone, Copy, Debug)]
pub struct Spacing {
    pub xs: Pixels,
    pub sm: Pixels,
    pub md: Pixels,
    pub lg: Pixels,
    pub xl: Pixels,
    pub xxl: Pixels,
    /// Window margin.
    pub margin: Pixels,
}

impl Default for Spacing {
    fn default() -> Self {
        Self {
            xs: px(4.),
            sm: px(8.),
            md: px(12.),
            lg: px(16.),
            xl: px(24.),
            xxl: px(32.),
            margin: px(36.),
        }
    }
}

/// Corner radii.
#[derive(Clone, Copy, Debug)]
pub struct Radii {
    pub sm: Pixels,
    pub md: Pixels,
    pub lg: Pixels,
}

impl Default for Radii {
    fn default() -> Self {
        Self {
            sm: px(7.),
            md: px(10.),
            lg: px(16.),
        }
    }
}

/// How long things take, by what they do. All of them ease out.
#[derive(Clone, Copy, Debug)]
pub struct Motion {
    /// Something appears.
    pub enter: Duration,
    /// Something moves.
    pub slide: Duration,
    /// A colour changes in place.
    pub fade: Duration,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            enter: Duration::from_millis(125),
            slide: Duration::from_millis(150),
            fade: Duration::from_millis(200),
        }
    }
}

/// All tokens. Set as a global by [`crate::init`]; read with [`ActiveTheme::theme`].
#[derive(Clone, Debug)]
pub struct Theme {
    pub mode: Mode,
    pub colors: Palette,
    pub fonts: Fonts,
    pub space: Spacing,
    pub radius: Radii,
    pub motion: Motion,
}

impl Global for Theme {}

impl Theme {
    pub fn new(mode: Mode) -> Self {
        Self {
            mode,
            colors: match mode {
                Mode::Light => Palette::light(),
                Mode::Dark => Palette::dark(),
            },
            fonts: Fonts::default(),
            space: Spacing::default(),
            radius: Radii::default(),
            motion: Motion::default(),
        }
    }

    pub fn for_appearance(appearance: WindowAppearance) -> Self {
        Self::new(appearance.into())
    }

    /// Replaces the global theme and redraws every window.
    pub fn apply(self, cx: &mut App) {
        cx.set_global(self);
        cx.refresh_windows();
    }
}

/// Read access to the global [`Theme`].
pub trait ActiveTheme {
    fn theme(&self) -> &Theme;
}

impl ActiveTheme for App {
    fn theme(&self) -> &Theme {
        self.global::<Theme>()
    }
}

/// Matches the global theme to the app-wide system appearance, for surfaces
/// with no window to [`follow_system`] (e.g. a HUD shown while nothing else
/// is open). Only swaps on a mode change.
pub fn sync_system(cx: &mut App) {
    let fresh = Theme::for_appearance(cx.window_appearance());
    if cx
        .try_global::<Theme>()
        .is_none_or(|t| t.mode != fresh.mode)
    {
        cx.set_global(fresh);
    }
}

/// Applies `window`'s appearance now and on every system light/dark change,
/// and Reduce Motion whenever the window comes to the front: `gpui-base`
/// doesn't follow it on macOS, but it is changed in another app.
/// Keep the subscription alive for as long as the theme should follow.
pub fn follow_system<T: 'static>(window: &mut Window, cx: &mut Context<T>) -> Subscription {
    Theme::for_appearance(window.appearance()).apply(cx);
    let appearance = window.observe_window_appearance(|window, cx| {
        Theme::for_appearance(window.appearance()).apply(cx);
    });
    Subscription::join(appearance, follow_reduce_motion(window, cx))
}

/// The Reduce Motion half of [`follow_system`], for a window with a theme of
/// its own.
pub fn follow_reduce_motion<T: 'static>(window: &mut Window, cx: &mut Context<T>) -> Subscription {
    cx.observe_window_activation(window, |_, window, cx| {
        if window.is_window_active() {
            gpui_base::apply_system_reduce_motion(cx);
        }
    })
}
