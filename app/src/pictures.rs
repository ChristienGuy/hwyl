//! Pictures of the settings window and onboarding (`--features snapshot`): each lists its states in
//! its own `snapshot.rs`. They are drawn with no window on screen and compared with their PNGs in `app/screenshots/`.
//!
//! ```sh
//! just settings-check    # every state against its pictures
//! just settings-accept   # keep the new renders
//! ```
//!
//! A state says everything its picture shows, and is drawn in an app of its own, so nothing is left
//! over from another. Nothing is read from this Mac but its fonts and keyboard layout.

use anyhow::{Context as _, Result, anyhow};
use gpui_kit::{App, AppContext as _, Entity, Pixels, Render, Size, Window};
use kit::Mode;
use kit::snapshot::{Baselines, RgbaImage, Shot, Windowless};

use crate::permission::Permission;
use crate::readiness::{self, Off, Readiness};
use crate::{config, setup};

const BASELINES: Baselines = Baselines {
    name: "settings",
    folder: concat!(env!("CARGO_MANIFEST_DIR"), "/screenshots"),
    ours: |name| name.ends_with(".png"),
};

/// A state's pictures: the end of each file's name, and its theme.
pub type Modes = &'static [(&'static str, Mode)];
pub const BOTH: Modes = &[("-light", Mode::Light), ("-dark", Mode::Dark)];

/// What a window finds when it opens.
#[derive(Clone, Copy)]
pub struct Mac {
    /// The permissions missing.
    pub missing: &'static [Permission],
    pub off: Option<Off>,
    /// Someone came back after being asked for Input Monitoring.
    pub back: bool,
    /// As `config.toml`.
    pub config: &'static str,
}

impl Mac {
    /// Everything granted, shortcuts on and the default config.
    pub const READY: Self = Self {
        missing: &[],
        off: None,
        back: false,
        config: "",
    };

    pub fn readiness(&self) -> Readiness {
        Readiness {
            missing: self.missing.to_vec(),
            paused: self.off == Some(Off::Paused),
            off: self.off,
        }
    }

    /// A window with `view` in it, in an app of its own.
    pub fn draw<V: Render>(
        &self,
        mode: Mode,
        size: Size<Pixels>,
        view: impl FnOnce(&mut Window, &mut App) -> Entity<V>,
    ) -> Result<RgbaImage> {
        let config = config::parse(self.config)?;
        Windowless::new().render_in(mode, size, |window, cx| {
            // Without motion a picture is the settled state.
            cx.set_reduce_motion(true);
            cx.set_global(config);
            readiness::pretend(self.readiness(), cx);
            // Known from the start, or the window would change size.
            if self.back {
                setup::pretend_asked(cx);
            }
            let view = view(window, cx);
            cx.new(|cx| gpui_kit::base::Root::new(view, window, cx))
        })
    }
}

/// A state's pictures, by file name. `name`: up to the mode.
pub fn shots(
    name: &str,
    modes: Modes,
    draw: impl Fn(Mode) -> Result<RgbaImage>,
) -> Result<Vec<Shot>> {
    let shot = |&(suffix, mode): &(&str, Mode)| {
        let name = format!("{name}{suffix}.png");
        let image = draw(mode).with_context(|| name.clone())?;
        Ok((name, image))
    };
    modes.iter().map(shot).collect()
}

/// Runs `--settings-check` or `--settings-accept`, if asked to, on what
/// `shots` draw. The app itself must not start then.
pub fn command(shots: &[fn() -> Result<Vec<Shot>>]) -> Option<Result<()>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let run = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--settings-check"] => Baselines::check,
        ["--settings-accept"] => Baselines::accept,
        ref args if args.contains(&"--settings-check") || args.contains(&"--settings-accept") => {
            let why = "--settings-check and --settings-accept take no other arguments";
            return Some(Err(anyhow!(why)));
        }
        _ => return None,
    };
    let all = || {
        let mut all = Vec::new();
        for shots in shots {
            all.extend(shots()?);
        }
        run(&BASELINES, &all)
    };
    Some(all())
}
