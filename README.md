# SimpleScreenshot

[![Latest release](https://img.shields.io/github/v/release/arellak/SimpleScreenshot?logo=github&label=Release)](https://github.com/arellak/SimpleScreenshot/releases/latest)
[![Idle RAM on Windows 11](https://img.shields.io/badge/Idle%20RAM-1.1%20MiB-ffcf68)](#benchmarks)
[![GitHub stars](https://img.shields.io/github/stars/arellak/SimpleScreenshot?style=flat&logo=github&label=Stars)](https://github.com/arellak/SimpleScreenshot/stargazers)
[![Open issues](https://img.shields.io/github/issues/arellak/SimpleScreenshot?label=Issues)](https://github.com/arellak/SimpleScreenshot/issues)
[![License](https://img.shields.io/github/license/arellak/SimpleScreenshot?label=License)](LICENSE)

SimpleScreenshot is a portable screenshot app for Windows, written in Rust. Capture a region, window, display or the entire desktop. Draw or redact directly on the frozen screen, then save a local PNG. The app has no uploader, accounts or telemetry.

**[Download for Windows x64](https://github.com/arellak/SimpleScreenshot/releases/latest)** · [Get started](#get-started) · [Benchmarks](#benchmarks) · [Shortcuts](#global-shortcuts)

![Dark capture panel with editable shortcuts](docs/panel.png)

## Get started

1. Run `simple-screenshot.exe` on 64-bit Windows. It starts in the system tray and needs no installer. **Upgrading?** Right-click the old tray icon and choose **Quit SimpleScreenshot** first.
2. Press **Ctrl + Shift + 1**. The desktop freezes and the editing toolbar appears.
3. Drag a region. Press **B** and drag over anything private, or choose another tool. Press **Enter** to save. **Esc** discards the capture.

Left-click the tray icon or run the executable again to open the panel. If the icon is hidden, expand the notification area next to the clock. Right-click the icon for capture modes, saving options, shortcuts, settings, statistics and **Quit SimpleScreenshot**.

Closing the panel leaves just the tray icon and global shortcuts running. A second process from the same executable handles menus, captures and editing on demand. It exits when you return to the tray, after any pending save finishes. If Windows cannot create the tray icon, the panel opens on startup and closing it quits the app.

## Benchmarks

After closing the panel, SimpleScreenshot 0.3.1 used **1.10 MiB of private RAM**, down from 7.64 MiB in 0.2.1. That’s **85.6% less** while the tray icon and global shortcuts stay active.

[![Private RAM on Windows 11. In the tray, v0.3.1 used 1.10 MiB versus 7.64 MiB in v0.2.1. With the panel open, it used 5.26 MiB versus 7.64 MiB.](docs/benchmarks.svg)](docs/benchmarks.svg)

<details>
<summary>Measurements and test method</summary>

| Memory usage | v0.2.1 | v0.3.1 | Reduction |
| --- | ---: | ---: | ---: |
| Private RAM in the tray | 7.64 MiB | 1.10 MiB | 85.6% |
| Private RAM with the panel open | 7.64 MiB | 5.26 MiB | 31.2% |
| Private commit in the tray | 14.38 MiB | 1.54 MiB | 89.3% |
| Total working set in the tray | 27.65 MiB | 9.97 MiB | 63.9% |

These are medians of five launches per version on one Windows 11 x64 PC (build 26300) on 18 December 2026. Both versions were built in release mode with Rust 1.100.1, with an isolated instance ID and the same temporary settings. Both used Ctrl + F21 through Ctrl + F24, so the optional Windows-key override was inactive. Runs alternated between versions.

We measured the private working set one second after the panel appeared, counting both processes in 0.3.1. We closed the panel, waited for the UI process to exit in 0.3.1 and took the tray measurements five seconds later. In 0.2.1 the panel stayed in memory. Percentages use unrounded values.

Private RAM counts physical pages exclusive to the app. The total working set includes shared pages too. Private commit includes allocations that may be outside physical RAM. The rows overlap, so don’t add them together.

Memory use varies by machine. These figures exclude capture and editing, where image size and the number of displays matter. Run the [tray test](#build-and-test) to check your own PC.

</details>

## Region capture

![Region selector with a magnified pixel grid beside the crosshair](docs/magnifier.png)

With **Select** active, a magnifier follows the pointer. The gold square marks the exact pixel under the crosshair. The lens shows a 15 × 15 pixel area at full brightness, including any edits. It flips at screen edges and shows the crop dimensions while you drag. Press **M** to hide or show it for this capture.

**Hold Shift** while the magnifier is visible to move at a quarter of normal speed. A gold border appears around the lens. You can press or release Shift mid-drag to fine-tune a corner, move the crop or resize it. Releasing Shift restores normal speed.

![Region preview showing a redacted email address and a drawn rectangle on a sample calendar](docs/selection.png)

You can also **edit first**. Choose Safe blur, line, rectangle or pen as soon as the toolbar appears. When you are ready, choose **Select** or press **V**, then drag to frame the result. The image stays on the desktop throughout. Only the pixels inside the final crop are exported.

- **Adjust the crop** with Select. Drag inside to move it, drag a handle to resize, or start a new region outside the current one. Annotations stay on the original screen coordinates. You can select across displays.
- **Move the toolbar** by its dotted grip, or press **H** to hide or show it. The toolbar disappears while you drag. The magnifier, guides, handles and toolbar stay out of the saved image and clipboard.
- **Save on release** is optional. Enable **Settings → Save region on release** to annotate first and save the instant you release a new selection. Drawing a stroke does not save. Leave it off for a chance to edit and resize after selecting.
- **No region selected?** Enter returns to Select. Use **Ctrl + A** to deliberately select the entire virtual desktop.

## Global shortcuts

Click any set of keys on **Capture**, or open **Shortcuts** and pick a row. Each mode has an independent global binding.

![Shortcut recorder showing an example Alt and F9 combination](docs/shortcut-record.png)

Press your preferred combination and choose **Apply**. You can also click Ctrl, Alt, Shift and Win in any combination and use **Choose key**. This is useful for Print Screen, a key intercepted by Windows, or a key your keyboard lacks. **Clear** disables just that mode. **Use default** previews its original binding. **Esc** cancels the change.

To use **Win + Shift + S** for region captures, open **Shortcuts → Region**, press **Win + Shift + S** and choose **Apply**. If Windows opens Snipping Tool while recording, click **Win** and **Shift**, then **Choose key → Letters → S**. The override works from the tray too. Clear or change the binding, or quit SimpleScreenshot, to restore the Windows shortcut.

SimpleScreenshot uses a keyboard hook while recording and for active Windows-key or Print Screen bindings. Only exact matches trigger captures. Some system shortcuts, including **Win + L**, remain reserved. Other bindings use standard Windows hotkey registration. SimpleScreenshot flags unavailable shortcuts and keeps the previous setting if a replacement fails.

Each shortcut uses one key with any combination of the four modifiers, including none. A plain letter will trigger a capture whenever you type that letter in another app. Global capture keys pause while you record or edit, so the editor can use its local shortcuts.

| Default | Mode | Result |
| --- | --- | --- |
| Ctrl + Shift + 1 | Region | Select and annotate directly on the frozen desktop. |
| Ctrl + Shift + 2 | Window | Point to a visible window, then click or press Enter to capture the whole window. |
| Ctrl + Shift + 3 | Full screen | Capture the display under the pointer. |
| Ctrl + Shift + 4 | All screens | Combine displays in their desktop arrangement. |

With the panel focused, 1–4 also start captures. Use **Tab**, **Shift + Tab** and **Space** to operate controls. The timer offers a 3, 5 or 10 second delay until you change it or quit. Press **Esc** during the delay or cancel from the tray.

Window mode captures the chosen window at the time you select it. It requires the [Windows window capture API](https://learn.microsoft.com/en-us/windows/win32/api/windows.graphics.capture.interop/nf-windows-graphics-capture-interop-igraphicscaptureiteminterop-createforwindow) available from Windows 10 version 1903. Minimized windows are skipped. Protected content and some applications can appear blank or unavailable. The app exports 8-bit SDR images.

## Editing shortcuts

| Key | Action |
| --- | --- |
| B, L, R, P | Safe blur, line, rectangle, pen |
| V or S | Select or adjust a region |
| M | Hide or show the magnifier for the current region capture |
| Hold Shift while moving the mouse | Move at quarter speed when the magnifier is visible |
| Arrow keys, Shift + arrows | Move the crop 1 or 10 pixels |
| Delete | Clear the crop and keep the annotations |
| Ctrl + A | Select all screens in the region preview |
| H | Hide or show the region toolbar |
| Ctrl + Z | Undo |
| Ctrl + Y or Ctrl + Shift + Z | Redo |
| Enter or Ctrl + S | Save with the current clipboard preference |
| Ctrl + C | Save and copy once |
| Esc | Cancel the current drag or discard the capture |

**Review window and screen captures** opens the [resizable editor](docs/editor.png) by default for the other three modes. Scroll or press **+ / −** to zoom, hold **Space** and drag to pan, or use the middle mouse button. **0** fits the image to the window. Turn review off for immediate saves in those modes.

## Saving and privacy

Open **[Settings](docs/settings.png)** to change the destination, toggle copying, choose how captures finish or switch to the [light theme](docs/panel-light.png). Dark mode is the default.

- **Save folder** defaults to **Documents\SimpleScreenshot** using the Windows Documents location, including redirected folders. Select **Change…** for another folder or **Open folder** for Explorer. The app creates the folder on first save, names files automatically and adds a suffix if a name is taken.
- **Safe blur** replaces every pixel in the marked area and a small margin with an opaque frosted texture generated from coordinates. No original colors are sampled for the mask. Check that you covered the entire sensitive detail. The original is held in memory for undo during editing. Only the flattened result is saved or copied, with no hidden original layer, alpha channel or undo history.
- **Copy to clipboard** is off by default. Turn it on for every save, or use **Ctrl + C** once. If a folder is unavailable, the finished image stays open for retry. A clipboard failure leaves the PNG intact. Check your Windows clipboard history and folder sync preferences when working with private material.
- **[Statistics](docs/statistics.png)** includes today's saves, lifetime saves, PNG bytes written, counts by capture mode and saves that included Safe blur or a clipboard copy. Counts include successful saves across all folders. Moving or deleting files does not change them.

Preferences and counters live in `%LOCALAPPDATA%\SimpleScreenshot\settings.json`. The app imports the shortcut preset, settings and counters from version 0.1. Once saved, the new independent bindings require version 0.2 or newer.

## About and licensing

Open **Settings → [About](docs/about.png)** to check the installed version, open the [GitHub repository](https://github.com/arellak/SimpleScreenshot) in your browser, or read the full license offline. Scroll with the mouse wheel or arrow keys, use **Page Up** and **Page Down** to move a page at a time, and press **Esc** to go back.

SimpleScreenshot is distributed under the [GNU General Public License, version 3 only](LICENSE) (`GPL-3.0-only`), without warranty. The portable ZIP includes the source code, the project license and `THIRD-PARTY-NOTICES.txt` for dependencies.

## Build and test

Use stable Rust for Windows MSVC with the Visual Studio C++ build tools and Windows SDK installed. Run these commands from the repository root or the `source` directory in the portable ZIP.

```powershell
cargo build --locked --release
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

The executable is `target\release\simple-screenshot.exe`. The app uses Win32 for the tray and shortcuts, GDI for screen copies and text, Windows Graphics Capture for individual windows and Direct2D for the interface graphics.

From a repository checkout, run `.\scripts\package.ps1` to build the x64 ZIP in `target`. It includes the executable, guide, source and license notices.

Three additional tests are opt-in. The first uses a separate, noninteractive [Windows window station](https://learn.microsoft.com/en-us/windows/win32/winstation/window-stations) to isolate the clipboard. The second briefly opens the test UI, checks its own window, and saves generated samples in a temporary directory.

```powershell
cargo test --locked shell::clipboard_test::isolated_clipboard -- --ignored --nocapture
cargo test --locked app::smoke::desktop_roundtrip -- --ignored --nocapture --test-threads=1
```

For the tray test, quit any running copy of SimpleScreenshot first. This test starts the release executable, opens and closes several UI sessions and reports memory use in MiB. Compare the tray's private working set (RAM used exclusively by that process) before and after each session. The total working set also counts shared pages. The test uses the current shortcut preferences without changing them or taking screenshots.

```powershell
cargo test --locked --release --test tray -- --ignored --nocapture --test-threads=1
```

Set `SIMPLE_SCREENSHOT_PREVIEWS=1` when running the UI tests to render sample views into `target\previews`.
