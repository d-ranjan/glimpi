//! What the app remembers: where pictures go, and what the panel starts with.
//! Kept as lines of "name=value" in ~/.config/glimpi/settings.txt.

use crate::{CaptureMode, capture};
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub folder: PathBuf,
    pub mode: CaptureMode,
    pub delay_seconds: i32,
    pub pointer: bool,
}

impl Settings {
    /// Anything missing or unreadable gets its normal value.
    pub fn load() -> Self {
        let text = file().and_then(|file| fs::read_to_string(file).ok());
        Self::from_text(&text.unwrap_or_default(), capture::usual_folder())
    }

    pub fn save(&self) -> Result<(), String> {
        let write = || -> io::Result<()> {
            let file = file().ok_or(io::ErrorKind::NotFound)?;
            if let Some(folder) = file.parent() {
                fs::create_dir_all(folder)?;
            }
            fs::write(file, self.to_text(&capture::usual_folder()))
        };
        write().map_err(|error| {
            eprintln!("settings: {error}");
            "Could not save the settings".to_owned()
        })
    }

    fn from_text(text: &str, usual_folder: PathBuf) -> Self {
        let mut settings = Self {
            folder: usual_folder,
            mode: CaptureMode::Area,
            delay_seconds: 0,
            pointer: false,
        };
        for (name, value) in text.lines().filter_map(|line| line.split_once('=')) {
            match (name, value) {
                ("folder", folder) if Path::new(folder).is_absolute() => {
                    settings.folder = folder.into();
                }
                ("mode", "window") => settings.mode = CaptureMode::Window,
                ("mode", "screen") => settings.mode = CaptureMode::Screen,
                ("wait", "5") => settings.delay_seconds = 5,
                ("wait", "10") => settings.delay_seconds = 10,
                ("pointer", "on") => settings.pointer = true,
                _ => {}
            }
        }
        settings
    }

    fn to_text(&self, usual_folder: &Path) -> String {
        let mode = match self.mode {
            CaptureMode::Area => "area",
            CaptureMode::Window => "window",
            CaptureMode::Screen => "screen",
        };
        let pointer = if self.pointer { "on" } else { "off" };
        let mut text = format!(
            "mode={mode}\nwait={}\npointer={pointer}\n",
            self.delay_seconds
        );
        // Left out, so it follows the Pictures folder if that ever moves.
        if self.folder != usual_folder {
            text += &format!("folder={}\n", self.folder.display());
        }
        text
    }
}

/// Where the settings are kept.
pub fn file() -> Option<PathBuf> {
    let folder = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .or_else(|| Some(std::env::home_dir()?.join(".config")))?;
    Some(folder.join("glimpi/settings.txt"))
}

/// A folder the way people say it: "Pictures / Screenshots".
pub fn spoken(folder: &Path) -> String {
    let home = std::env::home_dir().unwrap_or_default();
    let short = match folder.strip_prefix(&home) {
        Ok(inside) if inside.as_os_str().is_empty() => return "Home folder".to_owned(),
        Ok(inside) => inside,
        Err(_) => folder,
    };
    let parts = short.components().filter_map(|part| match part {
        Component::Normal(name) => Some(name.to_string_lossy()),
        _ => None,
    });
    parts.collect::<Vec<_>>().join(" / ")
}

/// Asks for a folder. `None` if the person changed their mind. Blocks until done.
pub fn choose_folder(now: &Path) -> Result<Option<PathBuf>, String> {
    let output = Command::new("zenity")
        .args(["--file-selection", "--directory"])
        .arg("--title=Where should pictures go?")
        .arg(format!("--filename={}/", now.display()))
        .output()
        .map_err(|error| capture::explain("zenity", &error))?;
    match output.status.code() {
        Some(0) => {}
        Some(1) => return Ok(None),
        _ => {
            eprintln!("zenity: {}", String::from_utf8_lossy(&output.stderr));
            return Err("Could not choose a folder".to_owned());
        }
    }
    // The settings are text, and one line each.
    let folder = String::from_utf8(output.stdout).unwrap_or_default();
    let folder = folder.strip_suffix('\n').unwrap_or(&folder);
    if folder.is_empty() || folder.contains('\n') {
        return Err("That folder's name can't be used".to_owned());
    }
    let folder = PathBuf::from(folder);
    check(&folder)?;
    Ok(Some(folder))
}

/// Tries it, because that is the only sure way to know.
fn check(folder: &Path) -> Result<(), String> {
    let trial = folder.join(format!(".glimpi-{}", std::process::id()));
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&trial)
        .and_then(|_| fs::remove_file(&trial))
        .map_err(|error| {
            eprintln!("{}: {error}", folder.display());
            "Pictures can't be saved in that folder".to_owned()
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usual() -> PathBuf {
        std::env::temp_dir().join("Screenshots")
    }

    #[test]
    fn settings_come_back_the_same() {
        let settings = Settings {
            folder: std::env::temp_dir().join("a = b, ünï"),
            mode: CaptureMode::Screen,
            delay_seconds: 10,
            pointer: true,
        };
        let text = settings.to_text(&usual());
        assert_eq!(Settings::from_text(&text, usual()), settings);
    }

    #[test]
    fn the_usual_folder_is_not_written_down() {
        let settings = Settings::from_text("", usual());
        assert_eq!(settings.folder, usual());
        assert!(!settings.to_text(&usual()).contains("folder"));
    }

    #[test]
    fn nonsense_is_ignored() {
        let text = "mode=sideways\nwait=-3\npointer\nfolder=not/whole\n\u{0}=\u{0}";
        assert_eq!(
            Settings::from_text(text, usual()),
            Settings::from_text("", usual())
        );
    }

    #[test]
    fn folders_are_shown_the_way_people_say_them() {
        let home = std::env::home_dir().expect("has a home");
        assert_eq!(
            spoken(&home.join("Pictures").join("Screenshots")),
            "Pictures / Screenshots"
        );
        assert_eq!(spoken(&home), "Home folder");
        assert_eq!(spoken(Path::new("/media/pi/STICK")), "media / pi / STICK");
    }

    #[test]
    fn a_folder_that_is_not_there_is_refused() {
        assert!(check(&std::env::temp_dir()).is_ok());
        assert!(check(&usual().join("nothing here")).is_err());
    }
}
