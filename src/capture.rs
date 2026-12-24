//! Takes the picture and saves it. `grim` takes it, after `slurp` has asked for
//! an area; `windows` does it for a single window.

use crate::picture::{Picture, Room};
use crate::windows;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// Time for our own window to disappear from the screen. A Pi 4 at its slowest
/// needs between 100 and 150 ms.
const HIDE_TIME: Duration = Duration::from_millis(200);

/// A box smaller than this is a click, not a drag.
const MIN_AREA: u32 = 5;

pub enum Target {
    Area,
    /// The window with this ID, from `windows::list`.
    Window(String),
    Screen,
}

pub struct Options {
    pub target: Target,
    pub delay: Duration,
    /// Not used for a window, where the desktop never shows the pointer.
    pub pointer: bool,
    /// Where the picture is saved. Made if it isn't there.
    pub folder: PathBuf,
    /// How big the preview may be.
    pub room: Room,
}

pub enum Outcome {
    /// The file, and a small copy to show; `None` if that didn't work.
    Saved(PathBuf, Option<Picture>),
    /// No area was chosen.
    Cancelled,
    Failed(String),
}

/// Waits, asks for the area if needed, and saves the picture. Blocks until done.
pub fn take(options: &Options) -> Outcome {
    let wait = HIDE_TIME + options.delay;
    let saved = match &options.target {
        Target::Window(id) => save_window(id, wait, options),
        Target::Screen => {
            std::thread::sleep(wait);
            save(None, options)
        }
        Target::Area => {
            std::thread::sleep(wait);
            match choose_area() {
                Ok(Some(area)) => save(Some(&area), options),
                Ok(None) => return Outcome::Cancelled,
                Err(problem) => Err(problem),
            }
        }
    };
    match saved {
        Ok((path, preview)) => Outcome::Saved(path, preview),
        Err(problem) => Outcome::Failed(problem),
    }
}

type Saved = (PathBuf, Option<Picture>);

fn save_window(id: &str, wait: Duration, options: &Options) -> Result<Saved, String> {
    let picture = windows::capture(id, wait)?;
    let path = new_path(&options.folder)?;
    picture.save(&path).map_err(|error| {
        eprintln!("{}: {error}", path.display());
        "Could not save the picture".to_owned()
    })?;
    Ok((path, Some(picture.fit(options.room))))
}

/// `None` if the person pressed Escape or only clicked.
fn choose_area() -> Result<Option<String>, String> {
    let mut slurp = Command::new("slurp");
    // Dim the screen, keep the chosen area clear, with a white edge.
    slurp.args([
        "-b", "00000080", "-s", "00000000", "-c", "ffffffff", "-w", "2",
    ]);
    let output = slurp.output().map_err(|error| explain("slurp", &error))?;
    if output.status.success() {
        let area = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        return Ok(is_big_enough(&area).then_some(area));
    }
    let problem = String::from_utf8_lossy(&output.stderr);
    if problem.contains("cancelled") {
        Ok(None)
    } else {
        eprintln!("slurp: {problem}");
        Err("Could not choose an area".to_owned())
    }
}

/// `slurp` answers "x,y WIDTHxHEIGHT".
fn is_big_enough(area: &str) -> bool {
    let size = area.split_whitespace().nth(1).and_then(|size| {
        let (width, height) = size.split_once('x')?;
        Some((width.parse::<u32>().ok()?, height.parse::<u32>().ok()?))
    });
    size.is_some_and(|(width, height)| width >= MIN_AREA && height >= MIN_AREA)
}

/// The new picture's file, in a folder that exists.
fn new_path(folder: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(folder).map_err(|error| {
        eprintln!("{}: {error}", folder.display());
        "The folder is not there. Check it in Settings".to_owned()
    })?;
    let time = chrono::Local::now().format("%Y-%m-%d %H-%M-%S").to_string();
    Ok(free_name(folder, &time))
}

fn save(area: Option<&str>, options: &Options) -> Result<Saved, String> {
    let path = new_path(&options.folder)?;
    let mut grim = Command::new("grim");
    // Light compression: 0.3 s instead of 1 s on a Pi 4, for a file 20% bigger.
    grim.args(["-l", "1"]);
    if options.pointer {
        grim.arg("-c");
    }
    if let Some(area) = area {
        grim.args(["-g", area]);
    }
    let output = grim
        .arg(&path)
        .output()
        .map_err(|error| explain("grim", &error))?;
    if output.status.success() {
        let preview = Picture::load(&path).map(|picture| picture.fit(options.room));
        Ok((path, preview))
    } else {
        eprintln!("grim: {}", String::from_utf8_lossy(&output.stderr));
        Err("Could not take the picture".to_owned())
    }
}

/// Pictures/Screenshots, wherever this desktop keeps its Pictures folder.
pub fn usual_folder() -> PathBuf {
    let told = Command::new("xdg-user-dir").arg("PICTURES").output();
    let pictures = told
        .ok()
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| Some(std::env::home_dir()?.join("Pictures")));
    pictures.unwrap_or_default().join("Screenshots")
}

/// Never overwrites a picture taken in the same second.
fn free_name(folder: &Path, time: &str) -> PathBuf {
    let first = folder.join(format!("Screenshot {time}.png"));
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|number| folder.join(format!("Screenshot {time} ({number}).png")))
        .find(|path| !path.exists())
        .expect("some number is free")
}

/// Moves the picture to the desktop's trash, so a mistake can be undone.
pub fn trash(path: &Path) -> Result<(), String> {
    let output = Command::new("gio")
        .arg("trash")
        .arg(path)
        .output()
        .map_err(|error| explain("gio", &error))?;
    if output.status.success() {
        Ok(())
    } else {
        eprintln!("gio: {}", String::from_utf8_lossy(&output.stderr));
        Err("Could not delete the picture".to_owned())
    }
}

/// Why a program did not start, for the person.
pub fn explain(program: &str, error: &std::io::Error) -> String {
    eprintln!("{program}: {error}");
    if error.kind() == ErrorKind::NotFound {
        format!("\"{program}\" is not installed on this computer")
    } else {
        format!("Could not start \"{program}\"")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dragged_box_is_an_area() {
        assert!(is_big_enough("10,20 300x200"));
        assert!(is_big_enough("-800,0 5x5"));
    }

    #[test]
    fn a_click_or_nonsense_is_not() {
        assert!(!is_big_enough("10,20 1x1"));
        assert!(!is_big_enough("10,20 300x2"));
        assert!(!is_big_enough("10,20"));
        assert!(!is_big_enough(""));
    }

    #[test]
    fn a_second_picture_in_the_same_second_gets_its_own_name() {
        let folder = std::env::temp_dir().join(format!("glimpi-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("can make a folder");
        let first = free_name(&folder, "now");
        assert_eq!(first, folder.join("Screenshot now.png"));
        std::fs::write(&first, "").expect("can write");
        assert_eq!(
            free_name(&folder, "now"),
            folder.join("Screenshot now (2).png")
        );
        std::fs::remove_dir_all(&folder).expect("can clean up");
    }
}
