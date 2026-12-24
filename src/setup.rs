//! Installs, updates and removes the app. Needs no password: everything goes
//! into the home folder of the person who runs it.

use crate::settings;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const ICON: &str = include_str!("../ui/icons/app.svg");
const APP_ENTRY: &str = include_str!("../pi/in.drhost.glimpi.desktop");
const REMOVE_ENTRY: &str = include_str!("../pi/in.drhost.glimpi-remove.desktop");

/// This version of the app.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Programs the app can't do without.
const TOOLS: [&str; 5] = ["grim", "slurp", "gio", "xdg-open", "xdg-user-dir"];

/// Where the app's files live on this computer.
pub struct Place {
    folder: PathBuf,
    menu: PathBuf,
    settings: Option<PathBuf>,
}

impl Place {
    pub fn in_home() -> Option<Self> {
        std::env::home_dir().map(|home| Self::under(&home, settings::file()))
    }

    fn under(home: &Path, settings: Option<PathBuf>) -> Self {
        Self {
            folder: home.join(".local/share/glimpi"),
            menu: home.join(".local/share/applications"),
            settings,
        }
    }

    pub fn program(&self) -> PathBuf {
        self.folder.join("glimpi")
    }

    fn icon(&self) -> PathBuf {
        self.folder.join("app.svg")
    }

    /// A file with the installed version in it.
    fn version(&self) -> PathBuf {
        self.folder.join("version.txt")
    }

    /// The menu entries, and what goes in them.
    fn entries(&self) -> [(PathBuf, &'static str); 2] {
        [
            (self.menu.join("in.drhost.glimpi.desktop"), APP_ENTRY),
            (
                self.menu.join("in.drhost.glimpi-remove.desktop"),
                REMOVE_ENTRY,
            ),
        ]
    }

    pub fn is_installed(&self) -> bool {
        self.program().exists()
    }

    pub fn installed_version(&self) -> Option<String> {
        let text = fs::read_to_string(self.version()).ok()?;
        Some(text.trim().to_owned())
    }

    /// Copies `program` into place and adds the menu entries.
    pub fn install(&self, program: &Path) -> io::Result<()> {
        fs::create_dir_all(&self.folder)?;
        fs::create_dir_all(&self.menu)?;
        // An open app can't be overwritten, only replaced.
        let new = self.folder.join("glimpi.new");
        fs::copy(program, &new)?;
        make_runnable(&new)?;
        fs::rename(&new, self.program())?;

        fs::write(self.icon(), ICON)?;
        fs::write(self.version(), VERSION)?;
        for (path, text) in self.entries() {
            fs::write(
                path,
                text.replace("@FOLDER@", &self.folder.to_string_lossy()),
            )?;
        }
        Ok(())
    }

    /// Leaves the pictures alone.
    pub fn remove(&self) -> io::Result<()> {
        for (path, _) in self.entries() {
            delete(&path)?;
        }
        delete(&self.icon())?;
        delete(&self.version())?;
        if let Some(settings) = &self.settings {
            delete(settings)?;
            // Only goes if nothing else is in it.
            let _ = settings.parent().map(fs::remove_dir);
        }
        delete(&self.program())?;
        // Stays if someone keeps files of their own in it.
        if let Err(error) = fs::remove_dir(&self.folder) {
            eprintln!("{}: {error}", self.folder.display());
        }
        Ok(())
    }
}

/// Already gone is fine too.
fn delete(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(unix)]
fn make_runnable(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn make_runnable(_path: &Path) -> io::Result<()> {
    Ok(())
}

pub fn missing_tools() -> Vec<&'static str> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let folders: Vec<PathBuf> = std::env::split_paths(&path).collect();
    TOOLS
        .into_iter()
        .filter(|tool| !folders.iter().any(|folder| folder.join(tool).is_file()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installing_updating_and_removing() {
        let home = std::env::temp_dir().join(format!("glimpi-setup-{}", std::process::id()));
        fs::create_dir_all(home.join("Pictures/Screenshots")).expect("can make a home");
        let picture = home.join("Pictures/Screenshots/mine.png");
        fs::write(&picture, "picture").expect("can write");
        let program = home.join("from-the-stick");
        fs::write(&program, "one").expect("can write");

        let settings = home.join(".config/glimpi/settings.txt");
        fs::create_dir_all(home.join(".config/glimpi")).expect("can make a folder");
        fs::write(&settings, "wait=5").expect("can write");

        let place = Place::under(&home, Some(settings.clone()));
        assert!(!place.is_installed());
        assert_eq!(place.installed_version(), None);
        place.install(&program).expect("installs");
        assert!(place.is_installed());
        for (path, _) in place.entries() {
            let entry = fs::read_to_string(path).expect("has a menu entry");
            assert!(entry.contains(&*place.folder.to_string_lossy()));
            assert!(!entry.contains('@'));
        }

        fs::write(&program, "two").expect("can write");
        fs::write(place.version(), "0.0.1\n").expect("can write");
        assert_eq!(place.installed_version().as_deref(), Some("0.0.1"));
        place.install(&program).expect("updates");
        assert_eq!(place.installed_version().as_deref(), Some(VERSION));
        assert!(settings.exists());
        assert_eq!(
            fs::read_to_string(place.program()).expect("is there"),
            "two"
        );

        place.remove().expect("removes");
        assert!(!place.is_installed());
        assert!(!place.folder.exists());
        assert!(!home.join(".config/glimpi").exists());
        assert!(home.join(".config").exists());
        assert!(place.entries().iter().all(|(path, _)| !path.exists()));
        assert!(picture.exists());
        place.remove().expect("removing twice does no harm");
        fs::remove_dir_all(&home).expect("can clean up");
    }
}
