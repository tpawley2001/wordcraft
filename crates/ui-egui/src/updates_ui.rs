//! Help › Check for Updates opens the suite launcher's update window (`suite_updates`), which
//! updates all of Jolly Roger Office. The app has no updater of its own: upstream's craft-update is
//! not a dependency, so it never contacts an update server and can never replace itself with an
//! upstream build. Without the launcher the command says where new versions come from.

use crate::WordApp;

/// What Check for Updates shows when the launcher isn't there.
pub(crate) fn message() -> String {
    crate::i18n::fmt(
        tl!("{app} is updated together with {suite}, which wasn't found beside it. Get the newest version from {page}."),
        &[("app", crate::brand::APP_NAME), ("suite", crate::brand::SUITE_NAME), ("page", "hillyard-tech.com/jolly-roger")],
    )
}

#[derive(Default)]
pub(crate) struct Runtime {
    pub(crate) manual_window_open: bool,
}

impl WordApp {
    /// Upstream turns its self-update off for a process started with another program's AppImage
    /// variables (#5653). This build has no self-update, so there is nothing to turn off.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn disable_self_update(&mut self) {}

    /// Upstream starts a downloaded update's installer here as the app exits. This build never
    /// downloads one, so there is nothing to start.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn start_pending_update(&mut self) {}
}

pub(crate) fn check(app: &mut WordApp) {
    #[cfg(not(target_arch = "wasm32"))]
    if crate::suite_updates::open_update_window() {
        app.status(crate::i18n::fmt(tl!("{suite} is checking for updates."), &[("suite", crate::brand::SUITE_NAME)]));
        return;
    }
    app.updates_rt.manual_window_open = true;
    app.status(message());
}

pub(crate) fn tick(app: &mut WordApp, ctx: &egui::Context) {
    let _ = (app, ctx);
}

pub(crate) fn show(app: &mut WordApp, ctx: &egui::Context) {
    if !app.updates_rt.manual_window_open {
        return;
    }
    let mut open = true;
    let mut close = false;
    egui::Window::new(tl!("Check for Updates"))
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.label(message());
            ui.add_space(6.0);
            close = ui.button(tl!("Close")).clicked();
        });
    if !open || close {
        app.updates_rt.manual_window_open = false;
    }
}

#[cfg(test)]
mod tests {
    /// The updater can't come back by accident: no crate in the workspace depends on craft-update.
    #[test]
    fn no_self_updater_in_the_build() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for manifest in ["Cargo.toml", "crates/ui-egui/Cargo.toml", "apps/wordcraft/Cargo.toml"] {
            let text = std::fs::read_to_string(root.join(manifest)).unwrap();
            assert!(!text.contains("craft-update"), "{manifest} depends on craft-update");
        }
        assert!(super::message().contains("hillyard-tech.com/jolly-roger"));
    }
}
