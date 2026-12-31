//! Pictures compared pixel for pixel with committed PNGs.

#![expect(clippy::print_stdout, reason = "`--check` and `--accept` answer here")]

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result, bail};
use image::{Rgba, RgbaImage};

/// The build folder, where a failed check leaves what it saw.
const TARGET: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target");

/// A picture and its file's path within [`Baselines::folder`].
pub type Shot = (String, RgbaImage);

/// A set of committed pictures. Both methods take every picture of the set.
pub struct Baselines {
    /// Names the set: failed renders and their diffs go to `target/<name>`, and
    /// `just <name>-accept` keeps the new ones.
    pub name: &'static str,
    /// The committed PNGs.
    pub folder: &'static str,
    /// Whether a file in `folder`, or in a folder directly in it, is one of the
    /// set, so left over if no shot has its path.
    pub ours: fn(&str) -> bool,
}

impl Baselines {
    /// Fails on a picture that changed, is missing or is left over.
    pub fn check(&self, shots: &[Shot]) -> Result<()> {
        let name = self.name;
        let failures = Path::new(TARGET).join(name);
        // Only what this check saw.
        let _ = fs::remove_dir_all(&failures);
        let problems = self.compare(shots, &failures)?;
        if problems.is_empty() {
            println!("{name}: {} pictures match", shots.len());
            return Ok(());
        }
        bail!(
            "{}\nnew renders and diffs: target/{name}; `just {name}-accept` to keep them",
            problems.join("\n")
        )
    }

    /// Makes the committed pictures these, and says what changed.
    pub fn accept(&self, shots: &[Shot]) -> Result<()> {
        let changes = self.keep(shots)?;
        for change in &changes {
            println!("{change}");
        }
        println!("{} of {} changed", changes.len(), shots.len());
        Ok(())
    }

    /// What differs from the baselines. Saves failed renders and their diffs.
    fn compare(&self, shots: &[Shot], failures: &Path) -> Result<Vec<String>> {
        let mut problems = Vec::new();
        for (name, image) in shots {
            let failure = failures.join(name);
            let problem = match baseline(&Path::new(self.folder).join(name)) {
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
        let stale = self.stale(shots)?;
        problems.extend(stale.iter().map(|name| format!("{name}: no such picture")));
        Ok(problems)
    }

    /// Makes the baselines match. Returns what it did.
    fn keep(&self, shots: &[Shot]) -> Result<Vec<String>> {
        let folder = Path::new(self.folder);
        let mut changes = Vec::new();
        for (name, image) in shots {
            let path = folder.join(name);
            // One that can't be read is replaced too.
            if baseline(&path).ok().flatten().as_ref() != Some(image) {
                save(image, &path)?;
                changes.push(format!("wrote {name}"));
            }
        }
        for name in self.stale(shots)? {
            fs::remove_file(folder.join(&name))?;
            changes.push(format!("removed {name}"));
        }
        Ok(changes)
    }

    /// Baselines nothing draws any more.
    fn stale(&self, shots: &[Shot]) -> Result<Vec<String>> {
        let current: BTreeSet<&str> = shots.iter().map(|(name, _)| name.as_str()).collect();
        let folder = Path::new(self.folder);
        let mut files = Vec::new();
        for entry in fs::read_dir(folder)? {
            let path: PathBuf = entry?.path();
            if path.is_dir() {
                for file in fs::read_dir(&path)? {
                    files.push(file?.path());
                }
            } else {
                files.push(path);
            }
        }
        let mut stale = Vec::new();
        for path in files {
            let name = path.strip_prefix(folder)?.to_string_lossy().into_owned();
            if (self.ours)(&name) && !current.contains(name.as_str()) {
                stale.push(name);
            }
        }
        stale.sort();
        Ok(stale)
    }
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

    /// Empty folders for baselines and failures, removed again on drop.
    struct Folders(PathBuf);

    impl Folders {
        fn new(test: &str) -> Self {
            let root = std::env::temp_dir().join(format!("kit-{test}-{}", std::process::id()));
            fs::create_dir_all(root.join("baselines")).unwrap();
            Self(root)
        }

        fn baselines(&self) -> Baselines {
            let folder = self.0.join("baselines").to_string_lossy().into_owned();
            Baselines {
                name: "test",
                folder: folder.leak(),
                // As the stories': pictures in a folder of their own.
                ours: |name| name.contains('/') && name.ends_with(".png"),
            }
        }

        fn path(&self, name: &str) -> PathBuf {
            self.0.join("baselines").join(name)
        }

        fn compare(&self, shots: &[Shot]) -> Vec<String> {
            let failures = self.0.join("failures");
            self.baselines().compare(shots, &failures).unwrap()
        }
    }

    impl Drop for Folders {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn shot(name: &str, height: u32) -> Shot {
        (name.into(), RgbaImage::from_pixel(2, height, WHITE))
    }

    #[test]
    fn compare_finds_every_difference() {
        let folders = Folders::new("compare");
        let old = [
            shot("page/same-light.png", 2),
            shot("page/pixel-light.png", 2),
            shot("page/taller-light.png", 2),
            shot("page/broken-light.png", 2),
            shot("page/gone-dark.png", 2),
        ];
        folders.baselines().keep(&old).unwrap();
        fs::write(folders.path("page/broken-light.png"), "not a png").unwrap();
        // Not one of the set.
        fs::write(folders.path("other-dark.png"), "").unwrap();

        let mut pixel = shot("page/pixel-light.png", 2);
        pixel.1.put_pixel(1, 1, BLACK);
        let new = [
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
        assert_eq!(problems[4], "page/gone-dark.png: no such picture");
        // What a failed check leaves to look at.
        let failures = folders.0.join("failures/page");
        assert!(failures.join("pixel-light.png").exists());
        assert!(failures.join("pixel-light.diff.png").exists());

        // Accepting settles all of them, and leaves other files alone.
        assert_eq!(folders.baselines().keep(&new).unwrap().len(), 5);
        assert_eq!(folders.compare(&new), Vec::<String>::new());
        assert!(folders.path("other-dark.png").exists());
    }
}
