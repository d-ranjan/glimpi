# Glimpi

A small, friendly screenshot app for Raspberry Pi OS: [glimpi.drhost.in](https://glimpi.drhost.in). It fits small screens (800×480 and up) and installs with a double-click, without a password.

| Take a picture | See the result | Set it up your way |
|---|---|---|
| ![The panel with Area, Window, Whole screen, delay and pointer buttons](docs/panel.png) | ![The result with Take another, Open folder and Delete](docs/result.png) | ![The settings: folder, starting mode, wait, pointer and the version](docs/settings.png) |

- **Area:** press the round button, then drag a box. Escape or a plain click cancels.
- **Window:** press the round button, then pick one of the open windows. Glimpi brings it to the front and takes what is inside it, without the title bar. If only one is open, it takes that one.
- **Whole screen:** press the round button.
- **Clock:** choose from a list to wait 0, 5 or 10 seconds first, for example to open a menu or a game.
- **Arrow:** include the mouse pointer in the picture. Not for a window, where the desktop leaves it out.
- **Settings**, top right: where pictures are saved, and what the panel starts with. It also shows the version, with a button that opens the website for updates.
- Enter takes the picture. Escape closes an open list, goes back from the settings, or closes the app.

Pictures are saved in `Pictures/Screenshots`, unless you choose another folder, and are named by date and time. **Delete** moves a picture to the trash.

## What it needs

The 64-bit Raspberry Pi OS, version Trixie (Debian 13), with its normal desktop (labwc on Wayland), and these tools: `grim`, `slurp`, `gio`, `xdg-open` and `xdg-user-dir`. The installer says so if one is missing. Choosing another folder also needs `zenity`, which Raspberry Pi OS has.

Older versions of Raspberry Pi OS can't run it: the app needs glibc 2.39. Tested on a Raspberry Pi 4.

## Install, update and remove

1. Get `Glimpi-<version>.zip` onto the Pi, right-click it in the file manager and choose **Extract Here**.
2. Open the new `Glimpi` folder and double-click **Install Glimpi**. If the Pi asks what to do with the file, choose **Execute**.
3. Click **Install**. Glimpi is then in the menu under Accessories.

To update, do the same with a newer folder and click **Update**, even while Glimpi is open. The installer shows the version you have and the new one. To remove Glimpi, choose **Remove Glimpi** in the menu under Preferences. That also removes its settings. Pictures are always kept.

Everything goes into your own home folder: the app in `~/.local/share/glimpi`, two menu entries in `~/.local/share/applications`, and the settings in `~/.config/glimpi/settings.txt`. A USB stick with an apostrophe in its name may not work.

## Build

Glimpi is written in Rust with [Slint](https://slint.dev), and is built on Windows for the Pi. One-time setup, besides Rust itself:

```
rustup target add aarch64-unknown-linux-gnu
winget install --id zig.zig -e
cargo install --locked cargo-zigbuild
```

- `make-installer.ps1` builds the app and makes `installer\Glimpi` and `installer\Glimpi-<version>.zip`, the file to give to people. Right-click it and choose "Run with PowerShell".
- `cargo clippy --all-targets` and `cargo test` check the code.

The app opens on Windows too, but can't take pictures there.

### Files

- `ui/app.slint`: all the windows. Colours are in `Theme` at the top.
- `src/main.rs`: connects the buttons to the work.
- `src/capture.rs`: runs `grim` and `slurp`, picks file names, moves pictures to the trash.
- `src/picture.rs`: a picture in memory: loading, saving and shrinking it for the previews.
- `src/settings.rs`: reads, checks and saves the settings, and asks for a folder with `zenity`.
- `src/windows.rs`: the open windows. On Windows it makes example windows, to work on the design.
- `src/wayland.rs`: asks the desktop for its open windows and their pictures. It needs `ext-foreign-toplevel-list`, `ext-foreign-toplevel-image-capture-source` and `ext-image-copy-capture`; without them the Window button is hidden.
- `src/setup.rs`: installs, updates and removes the app.
- `src/setup_window.rs`: the installer's window (`--setup` and `--remove`). `--version` prints the version.
- `pi/*.desktop`: the two menu entries. `@FOLDER@` becomes the app's folder. Their names start with the app's ID, `in.drhost.glimpi`, which must match `set_xdg_app_id` in the code or the taskbar shows no icon.
- `pi/stick/`: what goes in the installer besides the app. `Install Glimpi` starts `files/start.sh`, which runs the app with `--setup`.

### The website

`website/` is glimpi.drhost.in: plain HTML and CSS with no build step, laid out like wireferry.drhost.in. It is set up to be published the same way: on every push to `master` that changes `website/`, the **Website branch** Action copies it to the `site` branch, which Hostinger deploys. Keep the links to `style.css`, `menu.js` and `logo.svg` plain, because the Action adds a version to them.

For a new version, change the number in `Cargo.toml` and everywhere in `website/index.html`, and attach the ZIP to the GitHub release `v<version>`.

The pictures are real ones from a Pi, with `docs/scene.svg` full screen behind the app. `docs/share-card.html` is the source of `website/share/home.png`, shown when someone shares the link.

### Notes

- Glimpi draws its windows with the processor. On a Pi 4 that opens almost twice as fast as with the graphics chip, and needs a quarter of the memory.
- `vendor/softbuffer` is [softbuffer](https://github.com/rust-windowing/softbuffer) 0.4.8, which Slint uses to put the drawing on the screen, under its own licence (MIT or Apache 2.0). One thing is changed, in `src/backends/wayland/buffer.rs`: `Xrgb8888` became `Argb8888`. Without it the round corners are black. If an update of Slint needs another version, Cargo warns that the patch was not used: copy the new version there and make the same change.
- `fontique` in `Cargo.toml` must stay the version that Slint uses. If it doesn't match after an update, the Pi build stops at `yeslogic-fontconfig-sys`; `cargo tree -i fontique --target aarch64-unknown-linux-gnu` shows the right one.

## Licence

Glimpi is free software under the [GNU General Public License, version 3](LICENSE). Made with [Slint](https://slint.dev).

Raspberry Pi is a trademark of Raspberry Pi Ltd. Glimpi is not made or endorsed by them.
