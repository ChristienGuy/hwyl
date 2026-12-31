//! Small display drawings: one screen ([`MiniScreen`]) and a display move
//! ([`DisplayMove`], two overlapping screens), drawn in the settings rows.

use gpui_kit::{
    AnyElement, App, Div, FontWeight, Hsla, InteractiveElement as _, IntoElement, ParentElement,
    Pixels, RenderOnce, Size, Styled, Window, div, prelude::FluentBuilder as _, px, size,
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
    pub(crate) fn mirrored(self) -> Self {
        Self {
            x: 1. - self.x - self.w,
            ..self
        }
    }
}

/// How solid the screen and the window on it are. The Colour page measures
/// contrast with them.
pub(crate) const SCREEN: f32 = 0.6;
pub(crate) const WINDOW: f32 = 0.9;

/// The display-move arrow, sized to its screen: part of the drawing, not text.
const ARROW: Pixels = px(9.);

/// Default drawing size: a settings-row illustration slot.
pub(crate) const ROW_SIZE: Size<Pixels> = Size {
    width: px(40.),
    height: px(26.),
};

/// Corner and inset treatment, scaled from the screen's height. Ratios come
/// from a 36pt screen (10 / 6 / 4); floors keep tiny screens legible and
/// caps keep big ones from turning into pills.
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

/// Across a screen this size, where [`Region`]s are measured from and how far.
pub(crate) struct Inner {
    pub x: Pixels,
    pub width: Pixels,
}

pub(crate) fn inner(screen: Size<Pixels>) -> Inner {
    let inset = px(Look::for_height(screen.height.into()).inset);
    Inner {
        x: inset,
        width: screen.width - inset * 2.,
    }
}

/// One display outline. Optionally a filled window `region`, a dashed `ghost`
/// (a previous frame), and children centred on top.
///
/// ```ignore
/// MiniScreen::new().accent(c.gold)
///     .region(Region::new(0., 0., 0.5, 1.))
///     .ghost(Region::FULL)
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
    /// A 40×26 empty screen.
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

    /// Colour of the region, ghost and active edge (default coral).
    pub fn accent(mut self, accent: Hsla) -> Self {
        self.accent = Some(accent);
        self
    }

    /// The window's frame, filled.
    pub fn region(mut self, region: Region) -> Self {
        self.region = Some(region);
        self
    }

    /// A dashed outline: where the window was.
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
        let accent = self.accent.unwrap_or(c.coral);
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
            .bg(c.surface_raised.opacity(SCREEN))
            .when_some(self.region, |d, r| {
                d.child(
                    place(r)
                        .debug_selector(|| "mini-screen-region".into())
                        .bg(accent.opacity(WINDOW)),
                )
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

/// Which way a [`DisplayMove`](crate::DisplayMove) goes, or the side a
/// [`SnapCycle`](crate::SnapCycle) snaps to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
}

/// A window moving to another display: the display it leaves outlined behind,
/// the one it lands on in front, filled, with an arrow the way it moved.
/// Always plum, the colour of display moves.
///
/// `DisplayMove::new(Direction::Right)`
#[derive(IntoElement)]
pub struct DisplayMove {
    direction: Direction,
}

impl DisplayMove {
    pub fn new(direction: Direction) -> Self {
        Self { direction }
    }
}

impl RenderOnce for DisplayMove {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme();
        let accent = t.colors.plum;
        // Behind the front screen, so it hides the back one, and the arrow's
        // colour, so it reads on the fill.
        let backdrop = t.colors.background;
        // 27×18 screens in the 40×26 slot, offset 13 across and 5 down, the
        // pair centred vertically to the nearest point.
        let (sw, sh, dx, dy, top) = (27., 18., 13., 5., 2.);
        let right = self.direction == Direction::Right;
        let (back_x, front_x) = if right { (0., dx) } else { (dx, 0.) };
        let screen = size(px(sw), px(sh));
        let at = |x: f32, y: f32| div().absolute().left(px(x)).top(px(y));
        div()
            .relative()
            .flex_none()
            .w(ROW_SIZE.width)
            .h(ROW_SIZE.height)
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
                            .child(arrow(self.direction, backdrop, cx)),
                    ),
            )
    }
}

fn arrow(direction: Direction, color: Hsla, cx: &App) -> Div {
    div()
        .font_family(cx.theme().fonts.ui.clone())
        .text_size(ARROW)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color)
        .child(match direction {
            Direction::Left => "←",
            Direction::Right => "→",
        })
}
