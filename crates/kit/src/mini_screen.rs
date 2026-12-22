//! Small display drawings: one screen ([`MiniScreen`]) and a display move
//! ([`DisplayMove`], two overlapping screens). The settings rows and the HUD
//! both draw with these.

use gpui::{
    AnyElement, App, Div, FontWeight, Hsla, IntoElement, ParentElement, Pixels, RenderOnce, Size,
    Styled, Window, div, prelude::FluentBuilder as _, px, size,
};
use smallvec::SmallVec;

use crate::ActiveTheme;

#[cfg(feature = "stories")]
pub(crate) mod stories;

/// A rect normalised to a screen's inner area, `0..=1` on both axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Region {
    /// The whole screen.
    pub const FULL: Region = Region::new(0., 0., 1., 1.);

    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    /// Mirrored left↔right.
    pub fn mirrored(self) -> Self {
        Self {
            x: 1. - self.x - self.w,
            ..self
        }
    }
}

/// Default drawing size: a settings-row illustration slot.
const ROW_SIZE: Size<Pixels> = Size {
    width: px(56.),
    height: px(36.),
};

/// Corner and inset treatment, scaled from the screen's height. Ratios come
/// from the 36pt row screen (10 / 6 / 4); floors keep tiny screens legible and
/// caps keep big ones (the HUD) from turning into pills.
#[derive(Clone, Copy)]
struct Look {
    radius: f32,
    fill_radius: f32,
    inset: f32,
}

impl Look {
    fn for_height(h: f32) -> Self {
        Self {
            radius: (h * 10. / 36.).clamp(4., 12.),
            fill_radius: (h * 6. / 36.).clamp(2., 7.),
            inset: (h * 4. / 36.).clamp(3., 5.),
        }
    }
}

/// One display outline. Optionally a filled window `region`, a dashed `ghost`
/// (a previous frame, or the next size a repeat press gives), and children
/// centred on top.
///
/// ```ignore
/// MiniScreen::new().accent(c.teal)
///     .region(Region::new(0., 0., 0.5, 1.))
///     .ghost(Region::new(0., 0., 2. / 3., 1.))
/// ```
#[derive(IntoElement)]
pub struct MiniScreen {
    size: Size<Pixels>,
    accent: Option<Hsla>,
    region: Option<Region>,
    ghost: Option<Region>,
    active: bool,
    children: SmallVec<[AnyElement; 1]>,
}

impl Default for MiniScreen {
    fn default() -> Self {
        Self::new()
    }
}

impl MiniScreen {
    /// A 56×36 empty screen.
    pub fn new() -> Self {
        Self {
            size: ROW_SIZE,
            accent: None,
            region: None,
            ghost: None,
            active: false,
            children: SmallVec::new(),
        }
    }

    pub fn size(mut self, size: Size<Pixels>) -> Self {
        self.size = size;
        self
    }

    /// Colour of the region, ghost and active edge (default violet).
    pub fn accent(mut self, accent: Hsla) -> Self {
        self.accent = Some(accent);
        self
    }

    /// The window's frame, filled.
    pub fn region(mut self, region: Region) -> Self {
        self.region = Some(region);
        self
    }

    /// A dashed outline: where the window was, or where it goes next.
    pub fn ghost(mut self, region: Region) -> Self {
        self.ghost = Some(region);
        self
    }

    /// Edge in the accent: the screen the window lands on.
    pub fn active(mut self) -> Self {
        self.active = true;
        self
    }
}

impl ParentElement for MiniScreen {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for MiniScreen {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme();
        let c = t.colors;
        let accent = self.accent.unwrap_or(c.violet);
        let (w, h) = (f32::from(self.size.width), f32::from(self.size.height));
        let look = Look::for_height(h);
        let iw = (w - 2. * look.inset).max(0.);
        let ih = (h - 2. * look.inset).max(0.);
        // Inset is measured from the outer edge; the 1pt border sits inside it.
        let place = |r: Region| {
            div()
                .absolute()
                .left(px(look.inset - 1. + r.x * iw))
                .top(px(look.inset - 1. + r.y * ih))
                .w(px((r.w * iw).max(2.)))
                .h(px((r.h * ih).max(2.)))
                .rounded(px(look.fill_radius))
        };
        div()
            .relative()
            .flex_none()
            .w(self.size.width)
            .h(self.size.height)
            .rounded(px(look.radius))
            .border_1()
            .border_color(if self.active {
                accent.opacity(0.7)
            } else {
                c.border_strong
            })
            .bg(c.surface_raised.opacity(0.6))
            .when_some(self.region, |d, r| {
                d.child(place(r).bg(accent.opacity(0.9)))
            })
            .when_some(self.ghost, |d, r| {
                d.child(
                    place(r)
                        .border_1()
                        .border_dashed()
                        .border_color(accent.opacity(0.9)),
                )
            })
            .when(!self.children.is_empty(), |d| {
                d.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .children(self.children),
                )
            })
    }
}

/// Which way a [`DisplayMove`] goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
}

/// A window moving to another display: the display it leaves outlined behind,
/// the one it lands on in front, filled, with an arrow the way it moved.
/// The pair is centred in `size`.
///
/// `DisplayMove::new(Direction::Right).accent(c.amber)`
#[derive(IntoElement)]
pub struct DisplayMove {
    direction: Direction,
    size: Size<Pixels>,
    accent: Option<Hsla>,
    backdrop: Option<Hsla>,
}

impl DisplayMove {
    pub fn new(direction: Direction) -> Self {
        Self {
            direction,
            size: ROW_SIZE,
            accent: None,
            backdrop: None,
        }
    }

    pub fn size(mut self, size: Size<Pixels>) -> Self {
        self.size = size;
        self
    }

    pub fn accent(mut self, accent: Hsla) -> Self {
        self.accent = Some(accent);
        self
    }

    /// The colour behind the drawing (default: the window background), so
    /// the front screen hides the back one and the arrow reads on the fill.
    pub fn backdrop(mut self, color: Hsla) -> Self {
        self.backdrop = Some(color);
        self
    }
}

impl RenderOnce for DisplayMove {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme();
        let accent = self.accent.unwrap_or(t.colors.amber);
        let backdrop = self.backdrop.unwrap_or(t.colors.background);
        let (w, h) = (f32::from(self.size.width), f32::from(self.size.height));
        // Proportions of the 56×36 row slot: 38×25 screens, offset 18 across
        // and 7 down, the pair's box centred vertically.
        let (sw, sh) = ((w * 38. / 56.).round(), (h * 25. / 36.).round());
        let dy = (h * 7. / 36.).round();
        let top = ((h - sh - dy) / 2.).round();
        let right = self.direction == Direction::Right;
        let (back_x, front_x) = if right { (0., w - sw) } else { (w - sw, 0.) };
        let screen = size(px(sw), px(sh));
        let at = |x: f32, y: f32| div().absolute().left(px(x)).top(px(y));
        div()
            .relative()
            .flex_none()
            .w(self.size.width)
            .h(self.size.height)
            .child(at(back_x, top).child(MiniScreen::new().size(screen).accent(accent)))
            .child(
                at(front_x, top + dy)
                    .rounded(px(Look::for_height(sh).radius))
                    .bg(backdrop)
                    .child(
                        MiniScreen::new()
                            .size(screen)
                            .accent(accent)
                            .region(Region::FULL)
                            .active()
                            .child(arrow(self.direction, backdrop, sh, cx)),
                    ),
            )
    }
}

fn arrow(direction: Direction, color: Hsla, screen_h: f32, cx: &App) -> Div {
    div()
        .font_family(cx.theme().fonts.ui.clone())
        .text_size(px((screen_h * 0.52).clamp(11., 20.)))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color)
        .child(match direction {
            Direction::Left => "←",
            Direction::Right => "→",
        })
}
