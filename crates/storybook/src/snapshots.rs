//! `--check` / `--accept`: every story as a PNG, compared pixel for pixel with
//! the committed baselines in `crates/kit/screenshots/<page>/`.
//!
//! Baselines hold for one machine's text rendering: accept again after a macOS
//! update.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result, bail};
use gpui::{
    AppContext as _, Context, IntoElement, ParentElement, Render, Styled, Window, div, px, size,
};
use image::{Rgba, RgbaImage};
use kit::{
    ActiveTheme as _, Mode, Theme,
    snapshot::Windowless,
    stories::{Page, pages},
};

const BASELINES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../kit/screenshots");
/// Failed renders and their diffs; emptied by each check.
const FAILURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/stories");

/// Story width on a page, in points. The height is trimmed to the drawing.
const WIDTH: f32 = 768.;
const MAX_HEIGHT: f32 = 1600.;
const PADDING: f32 = 24.;

pub fn check() -> Result<()> {
    let _ = fs::remove_dir_all(FAILURES);
    let mut problems = Vec::new();
    let shots = shots()?;
    for (name, image) in &shots {
        let Some(baseline) = baseline(name)? else {
            problems.push(format!("{name}: no baseline"));
            save(image, &Path::new(FAILURES).join(name))?;
            continue;
        };
        if baseline != *image {
            problems.push(format!("{name}: changed"));
            let path = Path::new(FAILURES).join(name);
            save(image, &path)?;
            save(&diff(&baseline, image), &path.with_extension("diff.png"))?;
        }
    }
    problems.extend(stale(&shots)?.iter().map(|n| format!("{n}: no such story")));

    if problems.is_empty() {
        println!("{} story snapshots match", shots.len());
        return Ok(());
    }
    bail!(
        "{}\nnew renders and diffs: target/stories; `just stories-accept` to keep them",
        problems.join("\n")
    )
}

pub fn accept() -> Result<()> {
    let shots = shots()?;
    let mut changed = 0;
    for (name, image) in &shots {
        if baseline(name)?.as_ref() != Some(image) {
            save(image, &Path::new(BASELINES).join(name))?;
            println!("wrote {name}");
            changed += 1;
        }
    }
    for name in stale(&shots)? {
        fs::remove_file(Path::new(BASELINES).join(&name))?;
        println!("removed {name}");
        changed += 1;
    }
    println!("{changed} of {} changed", shots.len());
    Ok(())
}

/// Each story in both themes, named `<page>/<story>-<mode>.png`.
fn shots() -> Result<Vec<(String, RgbaImage)>> {
    let mut windowless = Windowless::new();
    let mut shots = Vec::new();
    for (page_ix, page) in pages().iter().enumerate() {
        for (story_ix, story) in page.stories().iter().enumerate() {
            for (mode, mode_name) in [(Mode::Light, "light"), (Mode::Dark, "dark")] {
                let name = format!("{}/{}-{mode_name}.png", page.slug(), story.slug());
                let image = windowless
                    .render(size(px(WIDTH), px(MAX_HEIGHT)), |_, cx| {
                        Theme::new(mode).apply(cx);
                        cx.new(|_| Sheet {
                            page: pages().swap_remove(page_ix),
                            story: story_ix,
                        })
                    })
                    .with_context(|| name.clone())?;
                shots.push((name, trim(image)));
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
fn trim(image: RgbaImage) -> RgbaImage {
    let background = *image.get_pixel(0, 0);
    let last = image
        .enumerate_pixels()
        .filter(|(_, _, pixel)| **pixel != background)
        .map(|(_, y, _)| y)
        .max()
        .unwrap_or(0);
    // Renders are 2x.
    let height = (last + 1 + PADDING as u32 * 2).min(image.height());
    image::imageops::crop_imm(&image, 0, 0, image.width(), height).to_image()
}

fn baseline(name: &str) -> Result<Option<RgbaImage>> {
    let path = Path::new(BASELINES).join(name);
    if !path.exists() {
        return Ok(None);
    }
    let image = image::open(&path).with_context(|| path.display().to_string())?;
    Ok(Some(image.into_rgba8()))
}

fn save(image: &RgbaImage, path: &Path) -> Result<()> {
    fs::create_dir_all(path.parent().context("snapshot path has a folder")?)?;
    image.save(path)?;
    Ok(())
}

/// Baselines whose story is gone. Files outside a page folder aren't ours.
fn stale(shots: &[(String, RgbaImage)]) -> Result<Vec<String>> {
    let current: BTreeSet<&str> = shots.iter().map(|(name, _)| name.as_str()).collect();
    let mut stale = Vec::new();
    for page in fs::read_dir(BASELINES)? {
        let page: PathBuf = page?.path();
        if !page.is_dir() {
            continue;
        }
        for file in fs::read_dir(&page)? {
            let path = file?.path();
            let name = path.strip_prefix(BASELINES)?.to_string_lossy().into_owned();
            let is_baseline = name.ends_with("-light.png") || name.ends_with("-dark.png");
            if is_baseline && !current.contains(name.as_str()) {
                stale.push(name);
            }
        }
    }
    stale.sort();
    Ok(stale)
}

/// The new render faded back, with every changed pixel in red.
fn diff(old: &RgbaImage, new: &RgbaImage) -> RgbaImage {
    let (w, h) = (old.width().max(new.width()), old.height().max(new.height()));
    RgbaImage::from_fn(w, h, |x, y| {
        let after = new.get_pixel_checked(x, y);
        if old.get_pixel_checked(x, y) != after {
            return Rgba([255, 0, 0, 255]);
        }
        let Rgba([r, g, b, _]) = *after.unwrap_or(&Rgba([255; 4]));
        let fade = |v: u8| 255 - (255 - v) / 4;
        Rgba([fade(r), fade(g), fade(b), 255])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Rgba<u8> = Rgba([255; 4]);
    const BLACK: Rgba<u8> = Rgba([0, 0, 0, 255]);
    const RED: Rgba<u8> = Rgba([255, 0, 0, 255]);

    #[test]
    fn diff_marks_changed_and_added_pixels() {
        let old = RgbaImage::from_pixel(2, 1, WHITE);
        let mut new = RgbaImage::from_pixel(2, 2, WHITE);
        new.put_pixel(1, 0, BLACK);
        let diff = diff(&old, &new);
        assert_eq!(*diff.get_pixel(0, 0), WHITE);
        assert_eq!(*diff.get_pixel(1, 0), RED);
        assert_eq!(*diff.get_pixel(0, 1), RED);
    }

    #[test]
    fn trim_keeps_padding_below_the_drawing() {
        let mut image = RgbaImage::from_pixel(4, 500, WHITE);
        image.put_pixel(2, 99, BLACK);
        assert_eq!(trim(image).height(), 100 + 48);
    }
}
