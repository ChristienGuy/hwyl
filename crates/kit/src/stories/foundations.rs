//! The theme's tokens, with their jobs from `DESIGN.md`. Each group is destructured with no `..`, so a new
//! colour, font, text size, space or radius doesn't compile until it is shown here.

use gpui_kit::base::{ReducedMotion, Transition, transition};
use gpui_kit::{
    AnyElement, App, Div, ElementId, Hsla, IntoElement as _, ParentElement as _, Pixels, Rgba,
    SharedString, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

use super::{Page, Story, design::job};
use crate::{
    ActiveTheme as _, Button, Theme,
    mini_screen::{SCREEN, WINDOW},
    sea::ease_in_out,
    theme::{Fonts, Motion, Palette, Radii, Spacing, Sunset, TextSizes},
};

/// WCAG AA for body text, and for shapes that carry meaning.
const TEXT_MIN: f32 = 4.5;
const SHAPE_MIN: f32 = 3.;

pub(super) fn pages() -> Vec<Page> {
    vec![
        Page::new(
            "Colour",
            "Accents carry meaning, so pick by job, not by look. Text needs 4.5:1 against what \
             it sits on, meaningful shapes 3:1.",
        )
        .child(Story::drawn("Palette", |_, cx| palette(cx)))
        .child(Story::drawn("Text contrast", |_, cx| text_contrast(cx)))
        .child(Story::drawn("Shape contrast", |_, cx| shape_contrast(cx)))
        .child(Story::drawn("Sunset", |_, cx| sunset(cx))),
        Page::new("Type", "Two faces, and eight sizes named by job.")
            .child(Story::drawn("Faces", |_, cx| type_styles(cx)))
            .child(Story::drawn("Sizes", |_, cx| type_sizes(cx))),
        Page::new(
            "Spacing",
            "Gaps and padding. `margin` is the window's edge.",
        )
        .child(Story::drawn("Scale", |_, cx| spacing(cx))),
        Page::new(
            "Radii",
            "The bigger the box, the bigger the corner. Mini screens set their own.",
        )
        .child(Story::drawn("Scale", |_, cx| radii(cx))),
        Page::new(
            "Surfaces",
            "Three fills and two edges. Of the panels, only those floating over other content \
             have a shadow: tooltips, toasts and pop-overs.",
        )
        .child(Story::drawn("Nested", |_, cx| nested(cx)))
        .child(Story::drawn("Edges", |_, cx| edges(cx))),
        Page::new(
            "Motion",
            "Named by what they are for. All ease out, quick to start and slow to settle, but \
             draining, which starts slowly too. Hover, \
             pressing a button and arrow keys are instant, and with Reduce Motion on so is \
             everything else. The samples here play either way.",
        )
        .child(Story::drawn("Durations", durations)),
    ]
}

fn palette(cx: &App) -> AnyElement {
    let t = cx.theme();
    let Palette {
        background,
        surface,
        surface_raised,
        border,
        border_strong,
        track_off,
        text,
        text_muted,
        primary,
        on_primary,
        accent,
        accent_soft,
        coral,
        on_coral,
        gold,
        plum,
        green,
        red,
    } = t.colors;
    let rows = [
        ("background", background),
        ("surface", surface),
        ("surface_raised", surface_raised),
        ("border", border),
        ("border_strong", border_strong),
        ("track_off", track_off),
        ("text", text),
        ("text_muted", text_muted),
        ("primary", primary),
        ("on_primary", on_primary),
        ("accent", accent),
        ("accent_soft", accent_soft),
        ("coral", coral),
        ("on_coral", on_coral),
        ("gold", gold),
        ("plum", plum),
        ("green", green),
        ("red", red),
    ];
    column(t)
        .children(rows.map(|(name, color)| {
            line(t)
                .child(swatch(color, t))
                .child(token(name, t))
                .child(value(hex(color), t).w(px(96.)))
                .child(job(&format!("colors.{name}")))
        }))
        .into_any_element()
}

/// The onboarding picture's colours, left to right.
fn sunset(cx: &App) -> AnyElement {
    let t = cx.theme();
    let Sunset { water, boat } = t.sunset;
    let row = |name: &'static str, colors: Vec<Hsla>| {
        line(t)
            .child(token(name, t))
            .child(
                div()
                    .w(px(280.))
                    .flex()
                    .gap(t.space.xs)
                    .children(colors.into_iter().map(|color| swatch(color, t))),
            )
            .child(job(&format!("sunset.{name}")))
    };
    column(t)
        .child(row("water", water.into_iter().flatten().collect()))
        .child(row("boat", boat.to_vec()))
        .into_any_element()
}

/// A colour on what it sits on, both named.
type Pair = [(&'static str, Hsla); 2];

fn text_pairs(c: &Palette) -> Vec<Pair> {
    let page = ("background", c.background);
    let panel = ("surface", c.surface);
    let raised = ("surface_raised", c.surface_raised);
    let text = ("text", c.text);
    let muted = ("text_muted", c.text_muted);
    let accent = ("accent", c.accent);
    vec![
        [text, page],
        [text, panel],
        [text, raised],
        [muted, page],
        [muted, panel],
        [accent, page],
        [accent, raised],
        // See-through fills sit on the window background, or a toast.
        [accent, ("accent_soft", c.background.blend(c.accent_soft))],
        [
            accent,
            ("accent_soft, raised", c.surface_raised.blend(c.accent_soft)),
        ],
        [("on_primary", c.on_primary), ("primary", c.primary)],
    ]
}

/// Shapes as drawn, on what they are drawn on. One that misses, in either
/// theme, says what else carries its meaning.
fn shapes(c: &Palette) -> Vec<(Pair, Option<&'static str>)> {
    let page = ("background", c.background);
    let panel = ("surface", c.surface);
    let screen = c.background.blend(c.surface_raised.opacity(SCREEN));
    let window = |color: Hsla| screen.blend(color.opacity(WINDOW));
    let screen = ("a mini screen", screen);
    vec![
        ([("primary", c.primary), page], None),
        ([("coral", c.coral), page], None),
        ([("on_coral", c.on_coral), ("coral", c.coral)], None),
        ([("gold", c.gold), page], None),
        ([("plum", c.plum), page], None),
        ([("green", c.green), page], None),
        ([("red", c.red), page], None),
        ([("track_off", c.track_off), page], None),
        (
            [("track_off", c.track_off), panel],
            Some("The white knob shows which way it is"),
        ),
        ([("coral", c.coral), panel], None),
        // A button's warning, while the button is hovered or open.
        (
            [("gold", c.gold), ("surface_raised", c.surface_raised)],
            None,
        ),
        ([("coral", window(c.coral)), screen], None),
        ([("gold", window(c.gold)), screen], None),
        ([("plum", window(c.plum)), screen], None),
        (
            [("accent_soft", c.background.blend(c.accent_soft)), page],
            Some("The selected text changes colour too"),
        ),
        (
            [("border_strong", c.border_strong), page],
            Some("What is inside identifies it"),
        ),
    ]
}

fn text_contrast(cx: &App) -> AnyElement {
    let t = cx.theme();
    column(t)
        .children(
            text_pairs(&t.colors)
                .into_iter()
                .map(|[(name, color), (on, fill)]| {
                    line(t)
                        .child(
                            div()
                                .w(px(220.))
                                .flex_none()
                                .px(t.space.md)
                                .py(t.space.sm)
                                .rounded(t.radius.md)
                                .border_1()
                                .border_color(t.colors.border)
                                .bg(fill)
                                .text_color(color)
                                .child("Move to the next display"),
                        )
                        .child(ratio(contrast(color, fill), TEXT_MIN, t))
                        .child(value(format!("{name} on {on}"), t))
                }),
        )
        .into_any_element()
}

fn shape_contrast(cx: &App) -> AnyElement {
    let t = cx.theme();
    column(t)
        .children(
            shapes(&t.colors)
                .into_iter()
                .map(|([(name, color), (on, fill)], reason)| {
                    let contrast = contrast(color, fill);
                    line(t)
                        .child(swatch(color, t))
                        .child(ratio(contrast, SHAPE_MIN, t))
                        .child(value(format!("{name} on {on}"), t).w(px(192.)))
                        .children(reason.filter(|_| contrast < SHAPE_MIN))
                }),
        )
        .into_any_element()
}

fn type_styles(cx: &App) -> AnyElement {
    let t = cx.theme();
    let Fonts { ui, mono } = &t.fonts;
    let rows = [
        (
            "ui",
            ui,
            t.text.body,
            "Move the window to the left half of the display. Press again for a third, \
             and once more for two thirds.",
        ),
        (
            "mono",
            mono,
            t.text.caption,
            "12 shortcuts, 3 displays, 1920 × 1080. Counts and keys line up because every \
             character is the same width: 0123456789.",
        ),
    ];
    column(t)
        .gap(t.space.xl)
        .children(rows.map(|(name, family, size, sample)| {
            div()
                .flex()
                .flex_col()
                .gap(t.space.sm)
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .child(value(format!("{name}  {family}"), t).w(px(150.)))
                        .child(job(&format!("fonts.{name}"))),
                )
                .child(
                    div()
                        .max_w(px(420.))
                        .font_family(family.clone())
                        .text_size(size)
                        .child(sample),
                )
        }))
        .into_any_element()
}

fn type_sizes(cx: &App) -> AnyElement {
    let t = cx.theme();
    let TextSizes {
        caption,
        small,
        label,
        body,
        title,
        display,
        heading,
        hero,
    } = t.text;
    let steps = [
        ("caption", caption),
        ("small", small),
        ("label", label),
        ("body", body),
        ("title", title),
        ("display", display),
        ("heading", heading),
        ("hero", hero),
    ];
    column(t)
        .children(steps.map(|(name, size)| {
            line(t)
                .child(token(name, t))
                .child(value(size.to_string(), t).w(px(48.)))
                .child(
                    div()
                        .flex_none()
                        .w(px(150.))
                        .text_size(size)
                        .child("Left half"),
                )
                .child(job(&format!("text.{name}")))
        }))
        .into_any_element()
}

fn spacing(cx: &App) -> AnyElement {
    let t = cx.theme();
    let Spacing {
        xs,
        sm,
        md,
        lg,
        xl,
        xxl,
        margin,
    } = t.space;
    let steps = [
        ("xs", xs),
        ("sm", sm),
        ("md", md),
        ("lg", lg),
        ("xl", xl),
        ("xxl", xxl),
        ("margin", margin),
    ];
    column(t)
        .children(steps.map(|(name, step)| {
            line(t)
                .child(token(name, t))
                .child(value(step.to_string(), t).w(px(48.)))
                .child(
                    div()
                        .flex_none()
                        .w(px(48.))
                        .child(div().w(step).h(t.space.lg).bg(t.colors.coral)),
                )
                .child(job(&format!("space.{name}")))
        }))
        .into_any_element()
}

fn radii(cx: &App) -> AnyElement {
    let t = cx.theme();
    let Radii { sm, md, lg } = t.radius;
    let steps = [("sm", sm), ("md", md), ("lg", lg)];
    div()
        .flex()
        .gap(t.space.xl)
        .children(steps.map(|(name, radius)| {
            div()
                .flex()
                .flex_col()
                .gap(t.space.sm)
                .text_size(t.text.body)
                .child(bordered(radius, t.colors.border_strong).size(px(96.)))
                .child(value(format!("{name}  {radius}"), t))
                .child(job(&format!("radius.{name}")))
        }))
        .into_any_element()
}

fn nested(cx: &App) -> AnyElement {
    let t = cx.theme();
    let c = &t.colors;
    let layer = |name, fill: Hsla| {
        bordered(t.radius.lg, c.border)
            .p(t.space.lg)
            .flex()
            .flex_col()
            .gap(t.space.md)
            .bg(fill)
            .child(value(name, t))
    };
    layer("background", c.background)
        .child(layer("surface", c.surface).child(layer("surface_raised", c.surface_raised)))
        .into_any_element()
}

fn edges(cx: &App) -> AnyElement {
    let t = cx.theme();
    let c = &t.colors;
    let fills = [
        ("background", c.background),
        ("surface", c.surface),
        ("surface_raised", c.surface_raised),
    ];
    div()
        .flex()
        .gap(t.space.lg)
        .children(fills.map(|(name, fill)| {
            div()
                .flex_1()
                .p(t.space.lg)
                .flex()
                .flex_col()
                .gap(t.space.md)
                .bg(fill)
                .child(value(name, t))
                .children(
                    [("border", c.border), ("border_strong", c.border_strong)].map(
                        |(name, edge)| {
                            bordered(t.radius.md, edge)
                                .p(t.space.md)
                                .child(value(name, t))
                        },
                    ),
                )
        }))
        .into_any_element()
}

fn durations(window: &mut Window, cx: &mut App) -> AnyElement {
    let t = cx.theme().clone();
    let Motion {
        enter,
        slide,
        fade,
        drain,
    } = t.motion;
    let rows = [
        ("enter", enter),
        ("slide", slide),
        ("fade", fade),
        ("drain", drain),
    ];
    let (track, block) = (px(160.), px(24.));
    column(&t)
        .children(rows.map(|(name, duration)| {
            let played =
                window.use_keyed_state((ElementId::from(name), "played"), cx, |_, _| false);
            let at: f32 = transition(
                (ElementId::from(name), "at"),
                if *played.read(cx) { 1. } else { 0. },
                // Pressing Play is asking to see it.
                {
                    let play = Transition::new(duration).reduced_motion(ReducedMotion::Continue);
                    if name == "drain" {
                        play.ease(ease_in_out)
                    } else {
                        play
                    }
                },
                window,
                cx,
            );
            line(&t)
                .child(token(name, &t).w(px(48.)))
                .child(value(format!("{} ms", duration.as_millis()), &t).w(px(56.)))
                .child(
                    div()
                        .flex_none()
                        .w(track)
                        .h(block)
                        .rounded(t.radius.sm)
                        .bg(t.colors.surface_raised)
                        .child(
                            div()
                                .ml((track - block) * at)
                                .size(block)
                                .rounded(t.radius.sm)
                                .bg(t.colors.coral),
                        ),
                )
                .child(
                    Button::outline(name)
                        .child("Play")
                        .on_click(move |_, _, cx| {
                            let now = !*played.read(cx);
                            played.write(cx, now);
                        }),
                )
                .child(job(&format!("motion.{name}")))
        }))
        .into_any_element()
}

fn column(t: &Theme) -> Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .text_size(t.text.body)
}

fn line(t: &Theme) -> Div {
    div().flex().items_center().gap(t.space.lg)
}

fn bordered(radius: Pixels, edge: Hsla) -> Div {
    div().rounded(radius).border_1().border_color(edge)
}

fn swatch(color: Hsla, t: &Theme) -> Div {
    bordered(t.radius.sm, t.colors.border)
        .flex_none()
        .w(px(40.))
        .h(px(24.))
        .bg(color)
}

fn token(name: &'static str, t: &Theme) -> Div {
    value(name, t).w(px(112.)).text_color(t.colors.text)
}

fn value(text: impl Into<SharedString>, t: &Theme) -> Div {
    div()
        .flex_none()
        .font_family(t.fonts.mono.clone())
        .text_size(t.text.caption)
        .text_color(t.colors.text_muted)
        .child(text.into())
}

/// The ratio, marked when it misses `min`.
fn ratio(ratio: f32, min: f32, t: &Theme) -> Div {
    let low = ratio < min;
    // Rounded down: 4.46 must not read as a passing 4.5.
    let shown = (ratio * 10.).floor() / 10.;
    let mark = if low {
        format!("  below {min}")
    } else {
        String::new()
    };
    value(format!("{shown:.1}:1{mark}"), t)
        .w(px(136.))
        .when(!low, |d| d.text_color(t.colors.text))
        .when(low, |d| d.text_color(t.colors.red))
}

/// `#7c3aed`, with its opacity when see-through: `#7c3aed 18%`.
fn hex(color: Hsla) -> String {
    let Rgba { r, g, b, a } = color.into();
    let [r, g, b] = [r, g, b].map(|channel| (channel * 255.).round() as u8);
    let hex = format!("#{r:02x}{g:02x}{b:02x}");
    if a < 1. {
        format!("{hex} {:.0}%", a * 100.)
    } else {
        hex
    }
}

/// WCAG 2 contrast ratio of two opaque colours.
fn contrast(a: Hsla, b: Hsla) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn luminance(color: Hsla) -> f32 {
    let Rgba { r, g, b, .. } = color.into();
    let [r, g, b] = [r, g, b].map(|channel| {
        if channel <= 0.04045 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

#[cfg(test)]
mod tests {
    use gpui_kit::{rgb, rgba};

    use super::*;

    #[test]
    fn contrast_matches_wcag() {
        let white = rgb(0xffffff).into();
        assert!((contrast(rgb(0x000000).into(), white) - 21.).abs() < 0.01);
        assert!((contrast(white, rgb(0x767676).into()) - 4.54).abs() < 0.01);
        // Not a grey, so it needs the right weight on each channel.
        assert!((contrast(rgb(0x7c3aed).into(), white) - 5.70).abs() < 0.01);
    }

    #[test]
    fn colours_keep_their_contrast() {
        let themes = [Palette::light(), Palette::dark()];
        for c in themes {
            for [(name, color), (on, fill)] in text_pairs(&c) {
                let ratio = contrast(color, fill);
                assert!(ratio >= TEXT_MIN, "{name} on {on}: {ratio}");
            }
        }
        let [light, dark] = themes.map(|c| shapes(&c));
        for ((light, reason), (dark, _)) in light.into_iter().zip(dark) {
            let [(name, _), (on, _)] = light;
            let ratios = [light, dark].map(|[(_, color), (_, fill)]| contrast(color, fill));
            let misses = ratios.iter().any(|ratio| *ratio < SHAPE_MIN);
            assert_eq!(misses, reason.is_some(), "{name} on {on}: {ratios:?}");
        }
    }

    #[test]
    fn hex_survives_hsla() {
        assert_eq!(hex(rgb(0x0d9488).into()), "#0d9488");
        assert_eq!(hex(rgba(0x7c3aed2e).into()), "#7c3aed 18%");
    }
}
