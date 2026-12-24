//! The window that installs or removes the app.

use crate::setup::{Place, VERSION, missing_tools};
use crate::{SetupStage, SetupWindow, quit};
use slint::ComponentHandle;
use std::process::Command;
use std::rc::Rc;

/// `removing` is true when it was opened with "Remove Glimpi" in the menu.
pub fn run(removing: bool) -> Result<(), slint::PlatformError> {
    let window = SetupWindow::new()?;
    slint::set_xdg_app_id("in.drhost.glimpi")?;
    window.on_dismiss(quit);
    window.set_version(VERSION.into());

    let missing = missing_tools();
    match Place::in_home() {
        None => fail(&window, "This computer has no home folder for you."),
        Some(_) if !removing && !missing.is_empty() => {
            fail(
                &window,
                &format!("This computer does not have: {}.", missing.join(", ")),
            );
        }
        Some(place) => {
            window.set_installed_version(place.installed_version().unwrap_or_default().into());
            window.set_stage(if removing {
                SetupStage::OfferRemove
            } else if place.is_installed() {
                SetupStage::OfferUpdate
            } else {
                SetupStage::OfferInstall
            });
            connect(&window, Rc::new(place));
        }
    }
    window.run()
}

fn connect(window: &SetupWindow, place: Rc<Place>) {
    let (weak, here) = (window.as_weak(), place.clone());
    window.on_install(move || {
        let window = weak.unwrap();
        match std::env::current_exe().and_then(|program| here.install(&program)) {
            Ok(()) => window.set_stage(SetupStage::Installed),
            Err(error) => fail(&window, &format!("It could not be installed: {error}.")),
        }
    });

    let (weak, here) = (window.as_weak(), place.clone());
    window.on_remove(move || {
        let window = weak.unwrap();
        match here.remove() {
            Ok(()) => window.set_stage(SetupStage::Removed),
            Err(error) => fail(&window, &format!("It could not be removed: {error}.")),
        }
    });

    let weak = window.as_weak();
    window.on_open_app(move || match Command::new(place.program()).spawn() {
        Ok(_) => quit(),
        Err(error) => fail(&weak.unwrap(), &format!("It could not be opened: {error}.")),
    });
}

fn fail(window: &SetupWindow, problem: &str) {
    eprintln!("glimpi: {problem}");
    window.set_problem(problem.into());
    window.set_stage(SetupStage::Failed);
}
