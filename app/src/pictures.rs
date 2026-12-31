//! Pictures of the settings window and onboarding (`--features snapshot`): each lists its states,
//! which are drawn with no window on screen and compared with their PNGs in `app/screenshots/`.
//!
//! ```sh
//! just settings-check    # every state against its pictures
//! just settings-accept   # keep the new renders
//! ```
//!
//! A state says everything its picture shows, and is drawn in an app of its own, so nothing is left
//! over from another. Nothing is read from this Mac but its fonts and keyboard layout.

use anyhow::{Result, anyhow};
use kit::snapshot::Baselines;

use crate::{onboarding, settings};

const BASELINES: Baselines = Baselines {
    name: "settings",
    folder: concat!(env!("CARGO_MANIFEST_DIR"), "/screenshots"),
    ours: |name| name.ends_with(".png"),
};

/// Runs `--settings-check` or `--settings-accept`, if asked to. The app itself
/// must not start then.
pub fn command() -> Option<Result<()>> {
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
        let mut all = settings::shots()?;
        all.extend(onboarding::shots()?);
        run(&BASELINES, &all)
    };
    Some(all())
}
