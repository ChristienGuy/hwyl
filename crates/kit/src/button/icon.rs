//! Small pictures for buttons, drawn as strokes: the kit has no image files.

use gpui_kit::{
    App, Bounds, IntoElement, PathBuilder, Pixels, RenderOnce, Styled as _, Window, canvas, point,
    px,
};

/// Width and height, and the stroke, at every button size.
const SIZE: Pixels = px(16.);
const STROKE: Pixels = px(1.25);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Drawing {
    Sliders,
}

/// A picture for [`crate::Button::icon`], in the button's text colour. Says
/// nothing to screen readers: the button has the name.
#[derive(IntoElement)]
pub struct Icon {
    drawing: Drawing,
}

impl Icon {
    /// Two sliders: settings.
    pub fn sliders() -> Self {
        Self {
            drawing: Drawing::Sliders,
        }
    }
}

impl RenderOnce for Icon {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| match self.drawing {
                Drawing::Sliders => {
                    slider(bounds, 5., 10.5, window);
                    slider(bounds, 11., 5.5, window);
                }
            },
        )
        .flex_none()
        .size(SIZE)
    }
}

/// A line across at `y`, with a ring on it at `x`, both from the top left.
fn slider(bounds: Bounds<Pixels>, y: f32, x: f32, window: &mut Window) {
    const LEFT: f32 = 2.;
    const RIGHT: f32 = 14.;
    const RING: f32 = 2.;
    let at = |x: f32, y: f32| bounds.origin + point(px(x), px(y));
    let mut path = PathBuilder::stroke(STROKE);
    path.move_to(at(LEFT, y));
    path.line_to(at(x - RING, y));
    path.move_to(at(x + RING, y));
    path.line_to(at(RIGHT, y));
    let radii = point(px(RING), px(RING));
    path.move_to(at(x - RING, y));
    path.arc_to(radii, px(0.), false, true, at(x + RING, y));
    path.arc_to(radii, px(0.), false, true, at(x - RING, y));
    path.close();
    match path.build() {
        Ok(path) => window.paint_path(path, window.text_style().color),
        Err(error) => log::error!("icon: {error}"),
    }
}
