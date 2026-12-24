//! The open windows, and pictures of them.

#[cfg(target_os = "linux")]
pub use crate::wayland::{capture, list, supported};
#[cfg(not(target_os = "linux"))]
pub use elsewhere::{capture, list, supported};

use crate::picture::Picture;

pub struct OpenWindow {
    /// The desktop's own name for the window, the same until it is closed.
    pub id: String,
    pub title: String,
    /// `None` if the desktop gave no picture of it.
    pub preview: Option<Picture>,
}

/// Plain pictures instead of windows, to work on the app without a Pi.
#[cfg(not(target_os = "linux"))]
mod elsewhere {
    use super::OpenWindow;
    use crate::picture::{Picture, Room};
    use std::time::Duration;

    pub fn supported() -> bool {
        true
    }

    pub fn list(room: Room) -> Result<Vec<OpenWindow>, String> {
        let window = |number: u8| OpenWindow {
            id: number.to_string(),
            title: format!("Example window {number}"),
            preview: Some(example(number).fit(room)),
        };
        Ok((1..=8).map(window).collect())
    }

    pub fn capture(id: &str, wait: Duration) -> Result<Picture, String> {
        std::thread::sleep(wait);
        Ok(example(id.parse().unwrap_or(0)))
    }

    fn example(number: u8) -> Picture {
        let (width, height) = (640, 300 + usize::from(number) * 30);
        let rgb = [number * 30, 140, 150].repeat(width * height);
        Picture { width, height, rgb }
    }
}
