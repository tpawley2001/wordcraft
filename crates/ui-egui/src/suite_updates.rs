//! Check for Updates in an app of Jolly Roger Office: the launcher looks for new versions and
//! installs them for the whole suite, so an app only opens the launcher's update window. The app
//! itself never goes online for it.
//!
//! One file, the same in every app; the original is `bundle/shared/suite_updates.rs`, copied by
//! `bundle/sync-themes.sh`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The launcher of the bundle that `app` (an app's program file) belongs to: the apps are in
/// `apps/`, and the launcher is beside that folder.
fn launcher_of(app: &Path) -> Option<PathBuf> {
    let name = if cfg!(windows) { "jolly-roger-office.exe" } else { "jolly-roger-office" };
    let apps = app.parent().filter(|d| d.file_name().is_some_and(|n| n == "apps"))?;
    Some(apps.parent()?.join(name)).filter(|p| p.is_file())
}

/// Open the launcher's update window. `false` when this app isn't in a bundle with a launcher, or
/// the launcher can't be started.
pub(crate) fn open_update_window() -> bool {
    let Some(launcher) = std::env::current_exe().ok().and_then(|exe| launcher_of(&exe)) else { return false };
    let mut command = Command::new(launcher);
    command.arg("--check-updates").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let Ok(mut child) = command.spawn() else { return false };
    // Reaped when it ends, so it doesn't stay behind as a zombie.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_launcher_is_found_beside_the_apps_folder_only() {
        let root = std::env::temp_dir().join(format!("jro-suite-updates-{}", std::process::id()));
        let apps = root.join("apps");
        std::fs::create_dir_all(&apps).unwrap();
        let launcher = root.join(if cfg!(windows) { "jolly-roger-office.exe" } else { "jolly-roger-office" });
        assert_eq!(launcher_of(&apps.join("app")), None, "no launcher there");
        std::fs::write(&launcher, "").unwrap();
        assert_eq!(launcher_of(&apps.join("app")), Some(launcher));
        assert_eq!(launcher_of(&root.join("other/app")), None);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_test_run_starts_nothing() {
        assert!(!open_update_window());
    }
}
