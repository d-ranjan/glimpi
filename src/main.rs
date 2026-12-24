//! A small screenshot app for the Raspberry Pi desktop.

mod capture;
mod picture;
mod settings;
mod setup;
mod setup_window;
#[cfg(target_os = "linux")]
mod wayland;
mod windows;

use capture::{Options, Outcome, Target};
use picture::{Picture, Room};
use settings::Settings;
use slint::{ComponentHandle, Image, ModelRc, Rgb8Pixel, SharedPixelBuffer, VecModel, Weak};
use std::ffi::OsStr;
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use windows::OpenWindow;

slint::include_modules!();

/// Where new versions are.
const WEBSITE: &str = "https://glimpi.drhost.in";

fn main() -> Result<(), slint::PlatformError> {
    match std::env::args().nth(1).as_deref() {
        Some("--setup") => return setup_window::run(false),
        Some("--remove") => return setup_window::run(true),
        Some("--version") => {
            println!("Glimpi {}", setup::VERSION);
            return Ok(());
        }
        _ => {}
    }

    // Held until the program ends, so a second click on the icon does nothing.
    let lock = claim();
    if matches!(lock, Err(TryLockError::WouldBlock)) {
        return Ok(());
    }

    let panel = Panel::new()?;
    let chooser = ChooserWindow::new()?;
    let result = ResultWindow::new()?;
    let settings = SettingsWindow::new()?;
    // The same as the .desktop file's name, so the taskbar shows its icon.
    // Slint only accepts it once a window exists.
    slint::set_xdg_app_id("in.drhost.glimpi")?;

    let can_take_windows = windows::supported();
    panel.set_can_take_windows(can_take_windows);
    settings.set_can_take_windows(can_take_windows);
    settings.set_version(setup::VERSION.into());
    show_settings(&Settings::load(), &settings);
    use_settings(&settings, &panel);
    panel.on_dismiss(quit);
    result.on_dismiss(quit);

    let app = App {
        panel: panel.as_weak(),
        chooser: chooser.as_weak(),
        result: result.as_weak(),
        settings: settings.as_weak(),
    };
    connect_settings(&app);
    let starting = app.clone();
    panel.on_take_picture(move || match starting.panel.unwrap().get_mode() {
        CaptureMode::Area => take_picture(&starting, Target::Area),
        CaptureMode::Window => choose_window(&starting),
        CaptureMode::Screen => take_picture(&starting, Target::Screen),
    });

    let choosing = app.clone();
    chooser.on_chosen(move |id| {
        close_chooser(&choosing.chooser.unwrap());
        take_picture(&choosing, Target::Window(id.into()));
    });
    let closing = app.clone();
    chooser.on_dismiss(move || {
        close_chooser(&closing.chooser.unwrap());
        report(closing.panel.unwrap().show());
    });

    let (panel_weak, result_weak) = (panel.as_weak(), result.as_weak());
    result.on_take_another(move || back_to_panel(&panel_weak, &result_weak));

    result.on_open_folder(move || {
        let folder = app.settings.unwrap().get_folder();
        if let Err(problem) = open(folder.as_str()) {
            app.result.unwrap().set_message(problem.into());
        }
    });

    let (panel_weak, result_weak) = (panel.as_weak(), result.as_weak());
    result.on_delete(move || {
        let result = result_weak.unwrap();
        match capture::trash(Path::new(result.get_path().as_str())) {
            Ok(()) => back_to_panel(&panel_weak, &result_weak),
            Err(problem) => {
                result.set_confirming(false);
                result.set_message(problem.into());
            }
        }
    });

    panel.show()?;
    // All windows are hidden while the picture is taken; that must not end the app.
    slint::run_event_loop_until_quit()
}

#[derive(Clone)]
struct App {
    panel: Weak<Panel>,
    chooser: Weak<ChooserWindow>,
    result: Weak<ResultWindow>,
    /// Also holds the settings while the app runs.
    settings: Weak<SettingsWindow>,
}

fn claim() -> Result<File, TryLockError> {
    let folder = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let file = File::create(folder.join("glimpi.lock")).map_err(TryLockError::Error)?;
    file.try_lock()?;
    Ok(file)
}

fn quit() {
    report(slint::quit_event_loop());
}

/// Opens a folder or a web page with the program that is meant for it.
fn open(what: impl AsRef<OsStr>) -> Result<(), String> {
    let mut opener = Command::new("xdg-open")
        .arg(what)
        .spawn()
        .map_err(|error| capture::explain("xdg-open", &error))?;
    // Waiting for it to end keeps finished processes from piling up.
    std::thread::spawn(move || report(opener.wait().map(drop)));
    Ok(())
}

fn connect_settings(app: &App) {
    let (panel, settings) = (app.panel.unwrap(), app.settings.unwrap());

    let opening = app.clone();
    panel.on_open_settings(move || {
        report(opening.panel.unwrap().hide());
        report(opening.settings.unwrap().show());
    });

    let closing = app.clone();
    settings.on_dismiss(move || {
        let settings = closing.settings.unwrap();
        report(settings.hide());
        settings.set_message("".into());
        report(closing.panel.unwrap().show());
    });

    let changing = app.clone();
    settings.on_changed(move || {
        let settings = changing.settings.unwrap();
        use_settings(&settings, &changing.panel.unwrap());
        let saved = read_settings(&settings).save();
        settings.set_message(saved.err().unwrap_or_default().into());
    });

    let choosing = app.clone();
    settings.on_choose_folder(move || {
        let settings = choosing.settings.unwrap();
        settings.set_choosing(true);
        let now = PathBuf::from(settings.get_folder().as_str());
        let settings = choosing.settings.clone();
        std::thread::spawn(move || {
            let chosen = settings::choose_folder(&now);
            report(slint::invoke_from_event_loop(move || {
                let settings = settings.unwrap();
                settings.set_choosing(false);
                match chosen {
                    Ok(Some(folder)) => {
                        set_folder(&settings, &folder);
                        settings.invoke_changed();
                    }
                    Ok(None) => settings.set_message("".into()),
                    Err(problem) => settings.set_message(problem.into()),
                }
            }));
        });
    });

    let looking = app.settings.clone();
    settings.on_open_website(move || {
        if let Err(problem) = open(WEBSITE) {
            looking.unwrap().set_message(problem.into());
        }
    });
}

fn show_settings(settings: &Settings, window: &SettingsWindow) {
    set_folder(window, &settings.folder);
    window.set_mode(match settings.mode {
        CaptureMode::Window if !window.get_can_take_windows() => CaptureMode::Area,
        mode => mode,
    });
    window.set_delay_seconds(settings.delay_seconds);
    window.set_pointer(settings.pointer);
}

fn set_folder(window: &SettingsWindow, folder: &Path) {
    window.set_folder(folder.to_string_lossy().as_ref().into());
    window.set_folder_label(settings::spoken(folder).into());
}

fn read_settings(window: &SettingsWindow) -> Settings {
    Settings {
        folder: window.get_folder().as_str().into(),
        mode: window.get_mode(),
        delay_seconds: window.get_delay_seconds(),
        pointer: window.get_pointer(),
    }
}

/// Makes the panel start with what was chosen in the settings.
fn use_settings(settings: &SettingsWindow, panel: &Panel) {
    panel.set_mode(settings.get_mode());
    panel.set_delay_seconds(settings.get_delay_seconds());
    panel.set_pointer(settings.get_pointer());
}

/// The room for a preview, in the screen's own pixels.
fn room(width: f32, height: f32, window: &slint::Window) -> Room {
    let pixels = |length: f32| (length * window.scale_factor()).round() as usize;
    (pixels(width), pixels(height))
}

/// Asks which window, unless there is only one.
fn choose_window(app: &App) {
    let (panel, chooser) = (app.panel.unwrap(), app.chooser.unwrap());
    let room = room(
        chooser.get_preview_width(),
        chooser.get_preview_height(),
        panel.window(),
    );
    report(panel.hide());
    let app = app.clone();
    std::thread::spawn(move || {
        let open = windows::list(room);
        report(slint::invoke_from_event_loop(move || match open {
            Ok(mut open) if open.len() == 1 => {
                take_picture(&app, Target::Window(open.remove(0).id));
            }
            Ok(open) if !open.is_empty() => {
                let chooser = app.chooser.unwrap();
                let choices: VecModel<_> = open.into_iter().map(choice).collect();
                chooser.set_windows(ModelRc::new(choices));
                report(chooser.show());
            }
            Ok(_) => show_problem(&app.panel.unwrap(), "No other window is open"),
            Err(problem) => show_problem(&app.panel.unwrap(), &problem),
        }));
    });
}

fn choice(window: OpenWindow) -> WindowChoice {
    WindowChoice {
        id: window.id.into(),
        title: window.title.into(),
        picture: window.preview.as_ref().map(image).unwrap_or_default(),
    }
}

fn image(picture: &Picture) -> Image {
    let (width, height) = (picture.width.try_into(), picture.height.try_into());
    let (Ok(width), Ok(height)) = (width, height) else {
        return Image::default();
    };
    Image::from_rgb8(SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(
        &picture.rgb,
        width,
        height,
    ))
}

fn close_chooser(chooser: &ChooserWindow) {
    report(chooser.hide());
    // Frees the pictures' memory.
    chooser.set_windows(ModelRc::default());
}

fn take_picture(app: &App, target: Target) {
    let (panel, result) = (app.panel.unwrap(), app.result.unwrap());
    let options = Options {
        target,
        delay: Duration::from_secs(panel.get_delay_seconds().try_into().unwrap_or(0)),
        pointer: panel.get_pointer(),
        folder: app.settings.unwrap().get_folder().as_str().into(),
        room: room(
            result.get_preview_width(),
            result.get_preview_height(),
            panel.window(),
        ),
    };
    report(panel.hide());

    let app = app.clone();
    std::thread::spawn(move || {
        let outcome = capture::take(&options);
        report(slint::invoke_from_event_loop(move || {
            finish(outcome, &app);
        }));
    });
}

fn finish(outcome: Outcome, app: &App) {
    let (panel, result) = (app.panel.unwrap(), app.result.unwrap());
    panel.set_message("".into());
    match outcome {
        Outcome::Saved(path, preview) => {
            result.set_message(match preview {
                Some(_) => "".into(),
                None => "Saved, but the preview did not load".into(),
            });
            result.set_picture(preview.as_ref().map(image).unwrap_or_default());
            result.set_folder(app.settings.unwrap().get_folder_label());
            result.set_path(path.to_string_lossy().as_ref().into());
            result.set_confirming(false);
            report(result.show());
        }
        Outcome::Cancelled => report(panel.show()),
        Outcome::Failed(problem) => show_problem(&panel, &problem),
    }
}

fn show_problem(panel: &Panel, problem: &str) {
    panel.set_message(problem.into());
    report(panel.show());
}

fn back_to_panel(panel_weak: &Weak<Panel>, result_weak: &Weak<ResultWindow>) {
    let result = result_weak.unwrap();
    report(result.hide());
    // Frees the picture's memory.
    result.set_picture(Image::default());
    report(panel_weak.unwrap().show());
}

fn report<E: std::fmt::Display>(outcome: Result<(), E>) {
    if let Err(error) = outcome {
        eprintln!("glimpi: {error}");
    }
}
