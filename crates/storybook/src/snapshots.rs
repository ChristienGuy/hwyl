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

type Shots = Vec<(String, RgbaImage)>;

pub fn check() -> Result<()> {
    let _ = fs::remove_dir_all(FAILURES);
    let shots = shots()?;
    let problems = compare(&shots, Path::new(BASELINES), Path::new(FAILURES))?;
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
    let changes = keep(&shots, Path::new(BASELINES))?;
    for change in &changes {
        println!("{change}");
    }
    println!("{} of {} changed", changes.len(), shots.len());
    Ok(())
}

/// What differs from the baselines. Saves failed renders and their diffs.
fn compare(shots: &Shots, baselines: &Path, failures: &Path) -> Result<Vec<String>> {
    let mut problems = Vec::new();
    for (name, image) in shots {
        let failure = failures.join(name);
        let problem = match baseline(&baselines.join(name)) {
            Ok(Some(baseline)) if baseline == *image => continue,
            Ok(Some(baseline)) => {
                save(&diff(&baseline, image), &failure.with_extension("diff.png"))?;
                "changed".into()
            }
            Ok(None) => "no baseline".into(),
            Err(err) => format!("unreadable baseline: {err:#}"),
        };
        save(image, &failure)?;
        problems.push(format!("{name}: {problem}"));
    }
    let stale = stale(shots, baselines)?;
    problems.extend(stale.iter().map(|name| format!("{name}: no such story")));
    Ok(problems)
}

/// Makes the baselines match. Returns what it did.
fn keep(shots: &Shots, baselines: &Path) -> Result<Vec<String>> {
    let mut changes = Vec::new();
    for (name, image) in shots {
        let path = baselines.join(name);
        // One that can't be read is replaced too.
        if baseline(&path).ok().flatten().as_ref() != Some(image) {
            save(image, &path)?;
            changes.push(format!("wrote {name}"));
        }
    }
    for name in stale(shots, baselines)? {
        fs::remove_file(baselines.join(&name))?;
        changes.push(format!("removed {name}"));
    }
    Ok(changes)
}

/// Each story in both themes, named `<page>/<story>-<mode>.png`.
fn shots() -> Result<Shots> {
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

fn baseline(path: &Path) -> Result<Option<RgbaImage>> {
    if !path.exists() {
        return Ok(None);
    }
    let image = image::open(path)?;
    Ok(Some(image.into_rgba8()))
}

fn save(image: &RgbaImage, path: &Path) -> Result<()> {
    fs::create_dir_all(path.parent().context("snapshot path has a folder")?)?;
    image.save(path)?;
    Ok(())
}

/// Baselines whose story is gone. Files outside a page folder aren't ours.
fn stale(shots: &Shots, baselines: &Path) -> Result<Vec<String>> {
    let current: BTreeSet<&str> = shots.iter().map(|(name, _)| name.as_str()).collect();
    let mut stale = Vec::new();
    for page in fs::read_dir(baselines)? {
        let page: PathBuf = page?.path();
        if !page.is_dir() {
            continue;
        }
        for file in fs::read_dir(&page)? {
            let path = file?.path();
            let name = path.strip_prefix(baselines)?.to_string_lossy().into_owned();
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

    /// Empty folders for baselines and failures, removed again on drop.
    struct Folders(PathBuf);

    impl Folders {
        fn new(test: &str) -> Self {
            let root =
                std::env::temp_dir().join(format!("storybook-{test}-{}", std::process::id()));
            fs::create_dir_all(root.join("baselines")).unwrap();
            Self(root)
        }

        fn baselines(&self) -> PathBuf {
            self.0.join("baselines")
        }

        fn compare(&self, shots: &Shots) -> Vec<String> {
            compare(shots, &self.baselines(), &self.0.join("failures")).unwrap()
        }
    }

    impl Drop for Folders {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn shot(name: &str, height: u32) -> (String, RgbaImage) {
        (name.into(), RgbaImage::from_pixel(2, height, WHITE))
    }

    #[test]
    fn compare_finds_every_difference() {
        let folders = Folders::new("compare");
        let old = vec![
            shot("page/same-light.png", 2),
            shot("page/pixel-light.png", 2),
            shot("page/taller-light.png", 2),
            shot("page/broken-light.png", 2),
            shot("page/gone-dark.png", 2),
        ];
        keep(&old, &folders.baselines()).unwrap();
        fs::write(
            folders.baselines().join("page/broken-light.png"),
            "not a png",
        )
        .unwrap();
        // Not in a page folder, so not a story's.
        fs::write(folders.baselines().join("other-dark.png"), "").unwrap();

        let mut pixel = shot("page/pixel-light.png", 2);
        pixel.1.put_pixel(1, 1, BLACK);
        let new = vec![
            shot("page/same-light.png", 2),
            pixel,
            shot("page/taller-light.png", 3),
            shot("page/broken-light.png", 2),
            shot("page/new-light.png", 2),
        ];
        let problems = folders.compare(&new);
        assert_eq!(problems.len(), 5, "{problems:#?}");
        assert_eq!(problems[0], "page/pixel-light.png: changed");
        assert_eq!(problems[1], "page/taller-light.png: changed");
        assert!(problems[2].starts_with("page/broken-light.png: unreadable baseline"));
        assert_eq!(problems[3], "page/new-light.png: no baseline");
        assert_eq!(problems[4], "page/gone-dark.png: no such story");

        // Accepting settles all of them, and leaves other files alone.
        assert_eq!(keep(&new, &folders.baselines()).unwrap().len(), 5);
        assert_eq!(folders.compare(&new), Vec::<String>::new());
        assert!(folders.baselines().join("other-dark.png").exists());
    }
}
