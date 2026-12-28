//! `--check` / `--accept`: every story as a PNG, compared with the committed
//! baselines in `crates/kit/screenshots/<page>/`.

use anyhow::{Context as _, Result, bail};
use gpui_kit::{
    AppContext as _, Context, IntoElement, ParentElement, Render, Styled, Window, div, px, size,
};
use image::RgbaImage;
use kit::{
    ActiveTheme as _, Mode, Theme,
    snapshot::{Baselines, Shot, Windowless},
    stories::{Page, pages},
};

const BASELINES: Baselines = Baselines {
    name: "stories",
    folder: concat!(env!("CARGO_MANIFEST_DIR"), "/../kit/screenshots"),
    // Files outside a page folder aren't ours.
    ours: |name| {
        name.contains('/') && (name.ends_with("-light.png") || name.ends_with("-dark.png"))
    },
};

/// Story width on a page, in points. The height is trimmed to the drawing.
const WIDTH: f32 = 768.;
const MAX_HEIGHT: f32 = 1600.;
const PADDING: f32 = 24.;

pub fn check() -> Result<()> {
    BASELINES.check(&shots()?)
}

pub fn accept() -> Result<()> {
    BASELINES.accept(&shots()?)
}

/// Each story in both themes, named `<page>/<story>-<mode>.png`.
fn shots() -> Result<Vec<Shot>> {
    let mut windowless = Windowless::new();
    let mut shots = Vec::new();
    for (page_ix, page) in pages().iter().enumerate() {
        for (story_ix, story) in page.stories().iter().enumerate() {
            for mode in [Mode::Light, Mode::Dark] {
                let name = page.picture(story, mode);
                let image = windowless
                    .render(size(px(WIDTH), px(MAX_HEIGHT)), |_, cx| {
                        Theme::new(mode).apply(cx);
                        cx.new(|_| Sheet {
                            page: pages().swap_remove(page_ix),
                            story: story_ix,
                        })
                    })
                    .with_context(|| name.clone())?;
                let image = trim(image).with_context(|| name.clone())?;
                shots.push((name, image));
            }
        }
    }
    Ok(shots)
}

/// One story on the window background.
struct Sheet {
    page: Page,
    story: usize,
}

impl Render for Sheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let drawing = self.page.stories()[self.story].render(window, cx);
        let t = cx.theme();
        div()
            .size_full()
            .p(px(PADDING))
            .bg(t.colors.background)
            .text_color(t.colors.text)
            .font_family(t.fonts.ui.clone())
            .child(drawing)
    }
}

/// Cuts the empty space below the drawing, keeping its padding.
fn trim(image: RgbaImage) -> Result<RgbaImage> {
    let background = *image.get_pixel(0, 0);
    let last = image
        .enumerate_pixels()
        .filter(|(_, _, pixel)| **pixel != background)
        .map(|(_, y, _)| y)
        .max()
        .unwrap_or(0);
    if last + 1 == image.height() {
        bail!("story is taller than MAX_HEIGHT, so its end would go unchecked");
    }
    let right = image.width() - 1;
    if (0..=last).any(|y| *image.get_pixel(right, y) != background) {
        bail!("story runs off the right edge, so its end would go unchecked");
    }
    // Renders are 2x.
    let height = (last + 1 + PADDING as u32 * 2).min(image.height());
    Ok(image::imageops::crop_imm(&image, 0, 0, image.width(), height).to_image())
}

#[cfg(test)]
mod tests {
    use image::Rgba;

    use super::*;

    const WHITE: Rgba<u8> = Rgba([255; 4]);
    const BLACK: Rgba<u8> = Rgba([0, 0, 0, 255]);

    #[test]
    fn trim_keeps_padding_below_the_drawing() {
        let mut image = RgbaImage::from_pixel(4, 500, WHITE);
        image.put_pixel(2, 99, BLACK);
        assert_eq!(trim(image).unwrap().height(), 100 + 48);
    }

    #[test]
    fn trim_refuses_a_drawing_that_is_cut_off() {
        let mut image = RgbaImage::from_pixel(4, 500, WHITE);
        image.put_pixel(2, 499, BLACK);
        assert!(trim(image).is_err());
        let mut image = RgbaImage::from_pixel(4, 500, WHITE);
        image.put_pixel(3, 99, BLACK);
        assert!(trim(image).is_err());
    }
}
