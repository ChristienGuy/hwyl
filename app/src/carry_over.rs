//! First launch after the rename: brings the settings over from Helm, this
//! app's old name. Best effort: a failure is logged and never stops a launch.
//!
//! The old file stays where it is, and a config already at the new path is
//! never touched. Settings kept elsewhere (dotfiles) stay there: when the old
//! file or its folder is a symlink, the new config links to the same file.

use std::ffi::OsStr;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::config;

const OLD_CONFIG: &str = ".config/helm/config.toml";

#[derive(Debug, PartialEq)]
enum CarriedOver {
    Copied,
    Linked(PathBuf),
}

/// Call before the config is loaded.
pub fn run() {
    let Some(home) = std::env::var_os("HOME") else {
        return;
    };
    match carry_over(Path::new(&home), config::explicit_path().as_deref()) {
        Ok(None) => {}
        Ok(Some(CarriedOver::Copied)) => log::info!("settings copied from ~/{OLD_CONFIG}"),
        Ok(Some(CarriedOver::Linked(target))) => {
            log::info!("settings linked to {}, as Helm's were", target.display());
        }
        Err(err) => log::warn!("couldn't carry over ~/{OLD_CONFIG}: {err}"),
    }
}

/// `None`: nothing to do. `explicit` is a config path the user chose.
fn carry_over(home: &Path, explicit: Option<&OsStr>) -> io::Result<Option<CarriedOver>> {
    let old = home.join(OLD_CONFIG);
    let new = config::default_path(home);
    // A link counts even when what it points at is missing.
    if explicit.is_some() || is_there(&new)? || !is_there(&old)? {
        return Ok(None);
    }
    let linked = [Some(old.as_path()), old.parent()]
        .into_iter()
        .flatten()
        .any(Path::is_symlink);
    // Read first: a failure leaves nothing behind.
    let text = std::fs::read(&old)?;
    if let Some(dir) = new.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if linked {
        // Resolved: a relative link needn't mean the same from the new folder.
        let target = std::fs::canonicalize(&old)?;
        std::os::unix::fs::symlink(&target, &new)?;
        return Ok(Some(CarriedOver::Linked(target)));
    }
    // Like `symlink`, fails if a config has appeared since the check.
    let mut file = std::fs::File::create_new(&new)?;
    file.write_all(&text).inspect_err(|_| {
        // Half a config would stop the next launch trying again.
        let _ = std::fs::remove_file(&new);
    })?;
    Ok(Some(CarriedOver::Copied))
}

fn is_there(path: &Path) -> io::Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(err),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;

    use super::*;

    const SETTINGS: &str = "# mine\ngap = 4\n";

    /// A home folder under the system temp folder, removed on drop.
    struct Home(PathBuf);

    impl Home {
        fn new(tag: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("hwyl-carry-over-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            // Resolved: the temp folder is itself behind a link.
            Self(fs::canonicalize(dir).unwrap())
        }

        fn with_old_config(tag: &str) -> Self {
            let home = Self::new(tag);
            home.write(OLD_CONFIG, SETTINGS);
            home
        }

        fn write(&self, path: &str, text: &str) -> PathBuf {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
            path
        }

        fn old(&self) -> PathBuf {
            self.0.join(OLD_CONFIG)
        }

        fn new_config(&self) -> PathBuf {
            config::default_path(&self.0)
        }

        fn carry_over(&self) -> io::Result<Option<CarriedOver>> {
            carry_over(&self.0, None)
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_plain_file_is_copied_once() {
        let home = Home::with_old_config("plain");
        assert_eq!(home.carry_over().unwrap(), Some(CarriedOver::Copied));
        assert_eq!(fs::read_to_string(home.new_config()).unwrap(), SETTINGS);
        assert!(!home.new_config().is_symlink());
        assert_eq!(fs::read_to_string(home.old()).unwrap(), SETTINGS);
        assert_eq!(home.carry_over().unwrap(), None);
    }

    #[test]
    fn no_old_config_leaves_nothing_behind() {
        let home = Home::new("none");
        assert_eq!(home.carry_over().unwrap(), None);
        assert!(!home.new_config().parent().unwrap().exists());
    }

    #[test]
    fn a_new_config_is_never_touched() {
        let home = Home::with_old_config("exists");
        home.write(".config/hwyl/config.toml", "gap = 9\n");
        assert_eq!(home.carry_over().unwrap(), None);
        assert_eq!(fs::read_to_string(home.new_config()).unwrap(), "gap = 9\n");
    }

    #[test]
    fn a_new_config_linked_to_a_missing_file_is_never_touched() {
        let home = Home::with_old_config("dangling-new");
        fs::create_dir_all(home.new_config().parent().unwrap()).unwrap();
        symlink("later.toml", home.new_config()).unwrap();
        assert_eq!(home.carry_over().unwrap(), None);
        assert_eq!(
            fs::read_link(home.new_config()).unwrap(),
            Path::new("later.toml")
        );
    }

    #[test]
    fn an_explicit_config_skips_it() {
        let home = Home::with_old_config("explicit");
        let explicit = OsStr::new("/elsewhere.toml");
        assert_eq!(carry_over(&home.0, Some(explicit)).unwrap(), None);
        assert!(!home.new_config().exists());
    }

    #[test]
    fn a_linked_file_stays_linked() {
        let home = Home::new("linked-file");
        let real = home.write("dotfiles/helm.toml", SETTINGS);
        fs::create_dir_all(home.old().parent().unwrap()).unwrap();
        symlink("../../dotfiles/helm.toml", home.old()).unwrap();

        assert_eq!(
            home.carry_over().unwrap(),
            Some(CarriedOver::Linked(real.clone()))
        );
        assert!(home.new_config().is_symlink());
        assert!(home.old().is_symlink());
        // A write through the new path, as Hwyl's are, lands in the dotfiles.
        fs::write(home.new_config(), "[bindings]\ncentre = \"none\"\n").unwrap();
        assert!(home.new_config().is_symlink());
        assert!(fs::read_to_string(real).unwrap().contains("centre"));
    }

    #[test]
    fn a_file_in_a_linked_folder_is_linked() {
        let home = Home::new("linked-folder");
        let real = home.write("dotfiles/helm/config.toml", SETTINGS);
        fs::create_dir_all(home.0.join(".config")).unwrap();
        symlink("../dotfiles/helm", home.0.join(".config/helm")).unwrap();

        assert_eq!(
            home.carry_over().unwrap(),
            Some(CarriedOver::Linked(real.clone()))
        );
        assert_eq!(fs::read_link(home.new_config()).unwrap(), real);
    }

    #[test]
    fn an_old_link_to_a_missing_file_is_an_error_and_tried_again() {
        let home = Home::new("dangling-old");
        fs::create_dir_all(home.old().parent().unwrap()).unwrap();
        symlink("../../dotfiles/helm.toml", home.old()).unwrap();
        assert!(home.carry_over().is_err());
        assert!(!home.new_config().is_symlink());

        home.write("dotfiles/helm.toml", SETTINGS);
        assert!(matches!(
            home.carry_over(),
            Ok(Some(CarriedOver::Linked(_)))
        ));
    }

    #[test]
    fn an_unwritable_folder_is_an_error_not_a_panic() {
        let home = Home::with_old_config("unwritable");
        // A file where the new folder goes.
        home.write(".config/hwyl", "");
        assert!(home.carry_over().is_err());
        assert_eq!(fs::read_to_string(home.old()).unwrap(), SETTINGS);
    }
}
