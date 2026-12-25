# Using Glimpi

![The settings: folder, starting mode, wait, pointer and the version](settings.png)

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

Older versions of Raspberry Pi OS can't run it: the app needs glibc 2.39. Tested on a Raspberry Pi 3B+ and 4.

## Update and remove

To update, download the newer ZIP, extract it and double-click **Install Glimpi** again. Then click **Update**, even while Glimpi is open. The installer shows the version you have and the new one. To remove Glimpi, choose **Remove Glimpi** in the menu under Preferences. That also removes its settings. Pictures are always kept.

Everything goes into your own home folder: the app in `~/.local/share/glimpi`, two menu entries in `~/.local/share/applications`, and the settings in `~/.config/glimpi/settings.txt`. A USB stick with an apostrophe in its name may not work.
