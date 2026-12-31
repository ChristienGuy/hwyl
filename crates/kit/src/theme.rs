//! Design tokens for the "Quiet Tool" look, held as a GPUI global. What each
//! one is for is in `DESIGN.md`.
//!
//! ```ignore
//! kit::init(cx);                                    // light/dark from the system
//! let _sub = kit::theme::follow_system(window, cx); // keep following it
//! let t = cx.theme();                               // read tokens in render
//! ```

use std::time::Duration;

use gpui_kit::{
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

/// Colour tokens. Accents carry meaning.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub background: Hsla,
    pub surface: Hsla,
    pub surface_raised: Hsla,
    pub border: Hsla,
    /// Pale, as what is inside the edge identifies it.
    pub border_strong: Hsla,
    pub track_off: Hsla,
    pub text: Hsla,
    pub text_muted: Hsla,
    pub primary: Hsla,
    pub on_primary: Hsla,
    pub accent: Hsla,
    /// See-through.
    pub accent_soft: Hsla,
    pub coral: Hsla,
    pub on_coral: Hsla,
    pub gold: Hsla,
    pub plum: Hsla,
    pub green: Hsla,
    pub red: Hsla,
}

impl Palette {
    pub(crate) fn light() -> Self {
        Self {
            background: rgb(0xfcf9f9).into(),
            surface: rgb(0xfffefe).into(),
            surface_raised: rgb(0xf4efee).into(),
            border: rgb(0xe8e3e3).into(),
            border_strong: rgb(0xd1caca).into(),
            track_off: rgb(0x948d8d).into(),
            text: rgb(0x1f1919).into(),
            text_muted: rgb(0x696161).into(),
            primary: rgb(0x2b1a22).into(),
            on_primary: rgb(0xffffff).into(),
            accent: rgb(0xb81d52).into(),
            accent_soft: rgba(0xb81d521e).into(),
            coral: rgb(0xd8474f).into(),
            on_coral: rgb(0xffffff).into(),
            gold: rgb(0xc0600f).into(),
            plum: rgb(0xa92c6e).into(),
            green: rgb(0x049041).into(),
            red: rgb(0x9e122b).into(),
        }
    }

    pub(crate) fn dark() -> Self {
        Self {
            background: rgb(0x191217).into(),
            surface: rgb(0x20191e).into(),
            surface_raised: rgb(0x2c2329).into(),
            border: rgb(0x362d33).into(),
            border_strong: rgb(0x51474d).into(),
            track_off: rgb(0x6e626a).into(),
            text: rgb(0xebe6e9).into(),
            text_muted: rgb(0xa596a0).into(),
            primary: rgb(0xf6ebe8).into(),
            on_primary: rgb(0x2b1a22).into(),
            accent: rgb(0xfb7887).into(),
            accent_soft: rgba(0xfb788728).into(),
            coral: rgb(0xfb7d82).into(),
            on_coral: rgb(0x2b1a22).into(),
            gold: rgb(0xffb87c).into(),
            plum: rgb(0xd873bd).into(),
            green: rgb(0x56dc85).into(),
            red: rgb(0xf12941).into(),
        }
    }
}

/// The water and the paper boat, in the app icon's colours. A picture, so none
/// of these carries meaning.
#[derive(Clone, Copy, Debug)]
pub struct Sunset {
    /// Back to front, each from its left end to its right.
    pub water: [[Hsla; 2]; 3],
    /// Sail in light and in shade, then hull.
    pub boat: [Hsla; 4],
}

impl Sunset {
    pub(crate) fn light() -> Self {
        Self::new(
            [
                [0xfff0e4, 0xffe8e6],
                [0xffe5d3, 0xffd9da],
                [0xffd8c0, 0xfcc8d2],
            ],
            [0xff9a76, 0xf0728a, 0xffb497, 0xf78d8d],
        )
    }

    pub(crate) fn dark() -> Self {
        Self::new(
            [
                [0x2a1826, 0x33192f],
                [0x3a1c30, 0x45203c],
                [0x4e2436, 0x5a2549],
            ],
            [0xffd9b8, 0xff9a76, 0xfff3e8, 0xffc9ad],
        )
    }

    fn new(water: [[u32; 2]; 3], boat: [u32; 4]) -> Self {
        let color = |hex| rgb(hex).into();
        Self {
            water: water.map(|ends| ends.map(color)),
            boat: boat.map(color),
        }
    }
}

/// Font families.
#[derive(Clone, Debug)]
pub struct Fonts {
    pub ui: SharedString,
    pub mono: SharedString,
}

impl Default for Fonts {
    fn default() -> Self {
        Self {
            // GPUI maps `.SystemUIFont` to SF Pro on macOS.
            ui: ".SystemUIFont".into(),
            // "SF Mono" is not registered system-wide (it ships inside
            // Terminal.app), so GPUI can't load it by name; Menlo can.
            mono: "Menlo".into(),
        }
    }
}

/// Text sizes, named by job.
#[derive(Clone, Copy, Debug)]
pub struct TextSizes {
    pub caption: Pixels,
    pub small: Pixels,
    pub label: Pixels,
    pub body: Pixels,
    pub title: Pixels,
    pub display: Pixels,
    pub heading: Pixels,
    pub hero: Pixels,
}

impl Default for TextSizes {
    fn default() -> Self {
        Self {
            caption: px(11.),
            small: px(12.),
            label: px(13.),
            body: px(14.),
            title: px(16.),
            display: px(18.),
            heading: px(24.),
            hero: px(34.),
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
            margin: px(20.),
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

/// How long things take. All of them ease out, but `drain`, which eases both
/// ways.
#[derive(Clone, Copy, Debug)]
pub struct Motion {
    pub enter: Duration,
    pub slide: Duration,
    pub fade: Duration,
    pub drain: Duration,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            enter: Duration::from_millis(125),
            slide: Duration::from_millis(150),
            fade: Duration::from_millis(200),
            drain: Duration::from_secs(1),
        }
    }
}

/// All tokens. Set as a global by [`crate::init`]; read with [`ActiveTheme::theme`].
#[derive(Clone, Debug)]
pub struct Theme {
    pub mode: Mode,
    pub colors: Palette,
    pub sunset: Sunset,
    pub fonts: Fonts,
    pub text: TextSizes,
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
            sunset: match mode {
                Mode::Light => Sunset::light(),
                Mode::Dark => Sunset::dark(),
            },
            fonts: Fonts::default(),
            text: TextSizes::default(),
            space: Spacing::default(),
            radius: Radii::default(),
            motion: Motion::default(),
        }
    }

    pub fn for_appearance(appearance: WindowAppearance) -> Self {
        Self::new(appearance.into())
    }

    /// Replaces the global theme, mirrors it into `gpui-base`'s tokens, and
    /// redraws every window.
    pub fn apply(self, cx: &mut App) {
        self.install_base_tokens(cx);
        cx.set_global(self);
        cx.refresh_windows();
    }

    /// Copies the tokens that have a `gpui-base` role into its theme, for
    /// what base draws itself (scrollbars, text selection, inputs). Roles with
    /// no match here keep base's default for the same appearance.
    fn install_base_tokens(&self, cx: &mut App) {
        let c = &self.colors;
        let base = gpui_kit::base::Theme::global_mut(cx);
        let (appearance, mut colors) = match self.mode {
            Mode::Light => (
                gpui_kit::base::ThemeAppearance::Light,
                gpui_kit::base::ColorTokens::light(),
            ),
            Mode::Dark => (
                gpui_kit::base::ThemeAppearance::Dark,
                gpui_kit::base::ColorTokens::dark(),
            ),
        };
        base.appearance = appearance;

        colors.background = c.background;
        colors.foreground = c.text;
        colors.surface = c.surface;
        colors.surface_foreground = c.text;
        colors.primary = c.primary;
        colors.primary_foreground = c.on_primary;
        colors.muted_foreground = c.text_muted;
        colors.accent = c.surface_raised;
        colors.accent_foreground = c.text;
        colors.destructive = c.red;
        colors.border = c.border;
        colors.input = c.border_strong;
        colors.ring = c.accent;
        colors.selection = c.accent_soft;

        let tokens = &mut base.tokens;
        tokens.colors = colors;
        tokens.radius.sm = self.radius.sm;
        tokens.radius.md = self.radius.md;
        tokens.radius.lg = self.radius.lg;
        tokens.spacing.xs = self.space.xs;
        tokens.spacing.sm = self.space.sm;
        tokens.spacing.md = self.space.md;
        tokens.spacing.lg = self.space.lg;
        tokens.spacing.xl = self.space.xl;
        tokens.spacing.xxl = self.space.xxl;
        tokens.typography.sans = self.fonts.ui.clone();
        tokens.typography.mono = self.fonts.mono.clone();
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
            gpui_kit::base::apply_system_reduce_motion(cx);
        }
    })
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;

    fn assert_base_matches(cx: &App, mode: Mode) {
        let ours = cx.theme();
        assert_eq!(ours.mode, mode);
        let base = gpui_kit::base::Theme::global(cx);
        let want = match mode {
            Mode::Light => gpui_kit::base::ThemeAppearance::Light,
            Mode::Dark => gpui_kit::base::ThemeAppearance::Dark,
        };
        assert_eq!(base.appearance, want);

        let (c, b) = (&ours.colors, &base.tokens.colors);
        assert_eq!(b.background, c.background);
        assert_eq!(b.foreground, c.text);
        assert_eq!(b.surface, c.surface);
        assert_eq!(b.surface_foreground, c.text);
        assert_eq!(b.primary, c.primary);
        assert_eq!(b.primary_foreground, c.on_primary);
        assert_eq!(b.muted_foreground, c.text_muted);
        assert_eq!(b.accent, c.surface_raised);
        assert_eq!(b.accent_foreground, c.text);
        assert_eq!(b.destructive, c.red);
        assert_eq!(b.border, c.border);
        assert_eq!(b.input, c.border_strong);
        assert_eq!(b.ring, c.accent);
        assert_eq!(b.selection, c.accent_soft);
        assert!(b.selection.a < 1., "selection is drawn under the glyphs");

        let base_default = match mode {
            Mode::Light => gpui_kit::base::ColorTokens::light(),
            Mode::Dark => gpui_kit::base::ColorTokens::dark(),
        };
        assert_eq!(b.secondary, base_default.secondary, "no role of ours");
        assert_eq!(b.muted, base_default.muted, "no role of ours");

        let t = &base.tokens;
        assert_eq!(
            (t.radius.sm, t.radius.md, t.radius.lg),
            (ours.radius.sm, ours.radius.md, ours.radius.lg)
        );
        assert_eq!(t.spacing.xs, ours.space.xs);
        assert_eq!(t.spacing.xxl, ours.space.xxl);
        assert_eq!(t.typography.sans, ours.fonts.ui);
        assert_eq!(t.typography.mono, ours.fonts.mono);
    }

    #[gpui_kit::test]
    fn init_mirrors_the_palette_into_base_tokens(cx: &mut TestAppContext) {
        cx.update(crate::init);
        cx.update(|cx| {
            let mode = cx.theme().mode;
            assert_base_matches(cx, mode);
        });
    }

    #[gpui_kit::test]
    fn apply_mirrors_light_and_dark_into_base_tokens(cx: &mut TestAppContext) {
        cx.update(crate::init);
        for mode in [Mode::Dark, Mode::Light, Mode::Dark] {
            cx.update(|cx| {
                Theme::new(mode).apply(cx);
                assert_base_matches(cx, mode);
            });
        }
    }
}
