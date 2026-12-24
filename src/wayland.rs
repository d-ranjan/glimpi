//! Asks the desktop for its open windows and for a picture of one of them.
//! `grim` 1.4, the version on Raspberry Pi OS, can't do that.
//!
//! The pictures come without the title bar, because the desktop draws that itself.

use crate::picture::{Picture, Room};
use crate::windows::OpenWindow;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fs::{MemfdFlags, memfd_create};
use std::fmt::Display;
use std::fs::File;
use std::io::{Read, Seek};
use std::os::fd::AsFd;
use std::time::{Duration, Instant};
use wayland_client::globals::{GlobalList, GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_shm::{Format, WlShm};
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum, event_created_child,
};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_handle_v1::{
    self as window_events, ExtForeignToplevelHandleV1 as Window,
};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_list_v1::{
    self as list_events, ExtForeignToplevelListV1 as WindowList,
};
use wayland_protocols::ext::image_capture_source::v1::client::ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1 as Sources;
use wayland_protocols::ext::image_capture_source::v1::client::ext_image_capture_source_v1::ExtImageCaptureSourceV1 as Source;
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_frame_v1::{
    self as frame_events, ExtImageCopyCaptureFrameV1 as Frame,
};
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_manager_v1::{
    ExtImageCopyCaptureManagerV1 as Copier, Options,
};
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_session_v1::{
    self as session_events, ExtImageCopyCaptureSessionV1 as Session,
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_handle_v1::{
    self as control_events, ZwlrForeignToplevelHandleV1 as Control,
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_manager_v1::{
    self as controls_events, ZwlrForeignToplevelManagerV1 as Controls,
};

/// The app's ID, to leave our own windows out of the list.
const OURSELVES: &str = "in.drhost.glimpi";

/// A window that gives no preview in this time is shown without one.
const PREVIEW_TIME: Duration = Duration::from_millis(500);
const CAPTURE_TIME: Duration = Duration::from_secs(3);

/// Whether this desktop can take a picture of one window.
pub fn supported() -> bool {
    Desktop::connect().is_ok()
}

/// All open windows except our own, each with a picture that fits in `room`.
pub fn list(room: Room) -> Result<Vec<OpenWindow>, String> {
    let mut desktop = Desktop::connect()?;
    let windows = desktop.windows()?;
    let open = windows.into_iter().map(|window| OpenWindow {
        preview: desktop
            .picture(&window.handle, PREVIEW_TIME)
            .map(|picture| picture.fit(room))
            .ok(),
        title: if window.title.is_empty() {
            window.app
        } else {
            window.title
        },
        id: window.id,
    });
    Ok(open.collect())
}

/// Brings the window to the front, waits, and takes its picture. In the
/// background most windows look faded.
pub fn capture(id: &str, wait: Duration) -> Result<Picture, String> {
    let mut desktop = Desktop::connect()?;
    let windows = desktop.windows()?;
    let gone = || "That window is not open any more".to_owned();
    let chosen = windows
        .iter()
        .position(|window| window.id == id)
        .ok_or_else(gone)?;
    desktop.bring_to_front(&windows, chosen)?;
    std::thread::sleep(wait);
    desktop
        .queue
        .roundtrip(&mut desktop.told)
        .map_err(problem)?;
    if !desktop.told.windows.iter().any(|window| window.id == id) {
        return Err(gone());
    }
    desktop.picture(&windows[chosen].handle, CAPTURE_TIME)
}

#[derive(Clone)]
struct Listed {
    handle: Window,
    id: String,
    title: String,
    app: String,
}

struct Controlled {
    handle: Control,
    title: String,
    app: String,
}

/// What the desktop has told us so far.
#[derive(Default)]
struct Told {
    windows: Vec<Listed>,
    controls: Vec<Controlled>,
    /// Which picture is being taken; answers about earlier ones are ignored.
    number: u32,
    size: (u32, u32),
    formats: Vec<Format>,
    ready: bool,
    taken: Option<bool>,
}

struct Desktop {
    queue: EventQueue<Told>,
    globals: GlobalList,
    told: Told,
    sources: Sources,
    copier: Copier,
    memory: WlShm,
}

impl Desktop {
    fn connect() -> Result<Self, String> {
        let connection = Connection::connect_to_env().map_err(problem)?;
        let (globals, queue) = registry_queue_init(&connection).map_err(problem)?;
        let handle = queue.handle();
        let desktop = Self {
            sources: globals.bind(&handle, 1..=1, ()).map_err(problem)?,
            copier: globals.bind(&handle, 1..=1, ()).map_err(problem)?,
            memory: globals.bind(&handle, 1..=1, ()).map_err(problem)?,
            told: Told::default(),
            globals,
            queue,
        };
        let _: WindowList = desktop.globals.bind(&handle, 1..=1, ()).map_err(problem)?;
        Ok(desktop)
    }

    fn windows(&mut self) -> Result<Vec<Listed>, String> {
        // The first answer names the windows, the second describes them.
        self.queue.roundtrip(&mut self.told).map_err(problem)?;
        self.queue.roundtrip(&mut self.told).map_err(problem)?;
        let windows = self.told.windows.iter();
        Ok(windows
            .filter(|window| window.app != OURSELVES)
            .cloned()
            .collect())
    }

    /// Another part of the desktop does this, with its own list of the windows.
    fn bring_to_front(&mut self, windows: &[Listed], chosen: usize) -> Result<(), String> {
        let handle = self.queue.handle();
        let controls = self.globals.bind::<Controls, _, _>(&handle, 1..=1, ());
        let seat = self.globals.bind::<WlSeat, _, _>(&handle, 1..=1, ());
        let (Ok(_), Ok(seat)) = (controls, seat) else {
            return Ok(());
        };
        self.queue.roundtrip(&mut self.told).map_err(problem)?;
        self.queue.roundtrip(&mut self.told).map_err(problem)?;

        // The lists have only names in common. Windows with the same name are
        // told apart by their order, which is the same in both.
        let window = &windows[chosen];
        let earlier = windows[..chosen]
            .iter()
            .filter(|other| other.title == window.title && other.app == window.app)
            .count();
        let mut same = (self.told.controls.iter())
            .filter(|control| control.title == window.title && control.app == window.app);
        if let Some(control) = same.nth(earlier) {
            control.handle.unset_minimized();
            control.handle.activate(&seat);
        }
        self.queue.roundtrip(&mut self.told).map_err(problem)?;
        Ok(())
    }

    fn picture(&mut self, window: &Window, time: Duration) -> Result<Picture, String> {
        let end = Instant::now() + time;
        let handle = self.queue.handle();
        let number = self.told.number + 1;
        self.told.number = number;
        self.told.formats.clear();
        (self.told.ready, self.told.taken) = (false, None);

        // The mouse pointer is never in it: labwc ignores that option for windows.
        let source = self.sources.create_source(window, &handle, ());
        let session = self
            .copier
            .create_session(&source, Options::empty(), &handle, number);
        let picture = self.copy(&session, number, end);
        session.destroy();
        source.destroy();
        picture
    }

    fn copy(&mut self, session: &Session, number: u32, end: Instant) -> Result<Picture, String> {
        self.wait(end, |told| told.ready || told.taken.is_some())?;
        let (width, height) = self.told.size;
        let format = self
            .told
            .formats
            .iter()
            .copied()
            .find(|&format| order(format).is_some());
        let (Some(format), Ok(across), Ok(down), Ok(row), Ok(bytes)) = (
            format,
            i32::try_from(width),
            i32::try_from(height),
            i32::try_from(u64::from(width) * 4),
            i32::try_from(u64::from(width) * u64::from(height) * 4),
        ) else {
            return Err(problem("no usable picture format or size"));
        };

        // The desktop draws the picture into memory that we share with it.
        let mut file = File::from(memfd_create("glimpi", MemfdFlags::CLOEXEC).map_err(problem)?);
        file.set_len(bytes.unsigned_abs().into()).map_err(problem)?;
        let handle = self.queue.handle();
        let pool = self.memory.create_pool(file.as_fd(), bytes, &handle, ());
        let buffer = pool.create_buffer(0, across, down, row, format, &handle, ());
        let frame = session.create_frame(&handle, number);
        frame.attach_buffer(&buffer);
        frame.damage_buffer(0, 0, across, down);
        frame.capture();
        let waited = self.wait(end, |told| told.taken.is_some());
        frame.destroy();
        buffer.destroy();
        pool.destroy();
        waited?;
        if self.told.taken != Some(true) {
            return Err(problem("the desktop refused the picture"));
        }

        let mut pixels = Vec::new();
        file.rewind().map_err(problem)?;
        file.read_to_end(&mut pixels).map_err(problem)?;
        let [red, green, blue] = order(format).unwrap_or_default();
        Ok(Picture {
            width: across.unsigned_abs() as usize,
            height: down.unsigned_abs() as usize,
            rgb: (pixels.as_chunks::<4>().0.iter())
                .flat_map(|pixel| [pixel[red], pixel[green], pixel[blue]])
                .collect(),
        })
    }

    /// Handles the desktop's answers until `done`, or fails when the time is up.
    fn wait(&mut self, end: Instant, done: impl Fn(&Told) -> bool) -> Result<(), String> {
        loop {
            self.queue
                .dispatch_pending(&mut self.told)
                .map_err(problem)?;
            if done(&self.told) {
                return Ok(());
            }
            self.queue.flush().map_err(problem)?;
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(problem("the desktop did not answer in time"));
            }
            let Some(reader) = self.queue.prepare_read() else {
                continue;
            };
            let left = Timespec::try_from(left).map_err(problem)?;
            let socket = reader.connection_fd();
            let answers = poll(&mut [PollFd::new(&socket, PollFlags::IN)], Some(&left));
            if answers.map_err(problem)? > 0 {
                reader.read().map_err(problem)?;
            }
        }
    }
}

/// Where red, green and blue are in a pixel of four bytes.
fn order(format: Format) -> Option<[usize; 3]> {
    match format {
        Format::Xbgr8888 | Format::Abgr8888 => Some([0, 1, 2]),
        Format::Xrgb8888 | Format::Argb8888 => Some([2, 1, 0]),
        _ => None,
    }
}

fn problem(error: impl Display) -> String {
    eprintln!("window picture: {error}");
    "Could not take a picture of the window".to_owned()
}

impl Dispatch<WindowList, ()> for Told {
    fn event(
        told: &mut Self,
        _: &WindowList,
        event: list_events::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let list_events::Event::Toplevel { toplevel } = event {
            told.windows.push(Listed {
                handle: toplevel,
                id: String::new(),
                title: String::new(),
                app: String::new(),
            });
        }
    }

    event_created_child!(Told, WindowList, [list_events::EVT_TOPLEVEL_OPCODE => (Window, ())]);
}

impl Dispatch<Window, ()> for Told {
    fn event(
        told: &mut Self,
        handle: &Window,
        event: window_events::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let window_events::Event::Closed = event {
            told.windows.retain(|window| window.handle != *handle);
            return;
        }
        let Some(window) = told
            .windows
            .iter_mut()
            .find(|window| window.handle == *handle)
        else {
            return;
        };
        match event {
            window_events::Event::Identifier { identifier } => window.id = identifier,
            window_events::Event::Title { title } => window.title = title,
            window_events::Event::AppId { app_id } => window.app = app_id,
            _ => {}
        }
    }
}

impl Dispatch<Controls, ()> for Told {
    fn event(
        told: &mut Self,
        _: &Controls,
        event: controls_events::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let controls_events::Event::Toplevel { toplevel } = event {
            told.controls.push(Controlled {
                handle: toplevel,
                title: String::new(),
                app: String::new(),
            });
        }
    }

    event_created_child!(Told, Controls, [controls_events::EVT_TOPLEVEL_OPCODE => (Control, ())]);
}

impl Dispatch<Control, ()> for Told {
    fn event(
        told: &mut Self,
        handle: &Control,
        event: control_events::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(control) = told
            .controls
            .iter_mut()
            .find(|control| control.handle == *handle)
        else {
            return;
        };
        match event {
            control_events::Event::Title { title } => control.title = title,
            control_events::Event::AppId { app_id } => control.app = app_id,
            _ => {}
        }
    }
}

impl Dispatch<Session, u32> for Told {
    fn event(
        told: &mut Self,
        _: &Session,
        event: session_events::Event,
        number: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if *number != told.number {
            return;
        }
        match event {
            session_events::Event::BufferSize { width, height } => told.size = (width, height),
            session_events::Event::ShmFormat {
                format: WEnum::Value(format),
            } => {
                told.formats.push(format);
            }
            session_events::Event::Done => told.ready = true,
            session_events::Event::Stopped => told.taken = Some(false),
            _ => {}
        }
    }
}

impl Dispatch<Frame, u32> for Told {
    fn event(
        told: &mut Self,
        _: &Frame,
        event: frame_events::Event,
        number: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if *number != told.number {
            return;
        }
        match event {
            frame_events::Event::Ready => told.taken = Some(true),
            frame_events::Event::Failed { .. } => told.taken = Some(false),
            _ => {}
        }
    }
}

/// These have nothing to say that matters here.
macro_rules! ignore_events {
    ($($object:ty: $data:ty),* $(,)?) => {
        $(impl Dispatch<$object, $data> for Told {
            fn event(
                _: &mut Self,
                _: &$object,
                _: <$object as Proxy>::Event,
                _: &$data,
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        })*
    };
}

ignore_events!(
    WlRegistry: GlobalListContents,
    WlSeat: (),
    WlShm: (),
    WlShmPool: (),
    WlBuffer: (),
    Sources: (),
    Source: (),
    Copier: (),
);
