# SimpleScreenshot

A small Rust screenshot app for Windows. Capture a region, one window, a display or the entire desktop. Redact and draw before saving. Screenshots are saved locally as PNGs. There is no uploader, account or telemetry.

![Dark capture panel with editable shortcuts](docs/panel.png)

## Get started

1. Run `simple-screenshot.exe` on 64-bit Windows. The portable build needs no installer. **Upgrading?** Right-click the old tray icon and choose **Quit SimpleScreenshot** first. A second launch brings the running instance to the front.
2. Press **Ctrl + Shift + 1**. The desktop freezes and the editing toolbar appears immediately.
3. Drag a region. Press **B** and drag over anything private, or choose another tool. Press **Enter** to save. **Esc** discards the capture.

Close the panel to leave the app in the system tray. Left-click the icon to reopen it. Right-click for capture modes, saving options, shortcuts, settings, statistics and **Quit SimpleScreenshot**.

## Region capture

![Region preview showing a redacted email address and a drawn rectangle on a sample calendar](docs/selection.png)

You can also **edit first**. Choose Safe blur, line, rectangle or pen as soon as the toolbar appears. When you are ready, choose **Select** or press **V**, then drag to frame the result. The image stays on the desktop throughout. Only the pixels inside the final crop are exported.

- **Adjust the crop** with Select. Drag inside to move it, drag a handle to resize, or start a new region outside the current one. Annotations stay on the original screen coordinates. You can select across displays.
- **Move the toolbar** by its dotted grip, or press **H** to hide or show it. The toolbar disappears while you drag. Guides, handles and the toolbar stay out of the saved image.
- **Save on release** is optional. Enable **Settings → Save region on release** to annotate first and save the instant you release a new selection. Drawing a stroke does not save. Leave it off for a chance to edit and resize after selecting.
- **No region selected?** Enter returns to Select. Use **Ctrl + A** to deliberately select the entire virtual desktop.

## Global shortcuts

Click any set of keys on **Capture**, or open **Shortcuts** and pick a row. Each mode has an independent global binding.

![Shortcut recorder showing an example Alt and F9 combination](docs/shortcut-record.png)

Press your preferred combination and choose **Apply**. You can also click Ctrl, Alt, Shift and Win in any combination and use **Choose key**. This is useful for Print Screen, a key intercepted by Windows, or a key your keyboard lacks. **Clear** disables just that mode. **Use default** previews its original binding. **Esc** cancels the change.

Each shortcut uses one key with any combination of the four modifiers, including none. A plain letter will trigger a capture whenever you type that letter in another app. Windows and other programs can reserve combinations. SimpleScreenshot flags unavailable shortcuts and keeps the previous setting if a replacement fails. Global capture keys pause while you record or edit, so the editor can use its local shortcuts.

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

The executable is `target\release\simple-screenshot.exe`. The app uses Win32 for the tray and shortcuts, GDI for screen copies, Windows Graphics Capture for individual windows and Direct2D for the interface.

From a repository checkout, run `.\scripts\package.ps1` to build the x64 ZIP in `target`. It includes the executable, guide, source and license notices.

Two additional tests are opt-in. The first uses a separate, noninteractive [Windows window station](https://learn.microsoft.com/en-us/windows/win32/winstation/window-stations) to isolate the clipboard. The second briefly opens the test UI, checks its own window, and saves generated samples in a temporary directory.

```powershell
cargo test --locked shell::clipboard_test::isolated_clipboard -- --ignored --nocapture
cargo test --locked app::smoke::desktop_roundtrip -- --ignored --nocapture --test-threads=1
```

Set `SIMPLE_SCREENSHOT_PREVIEWS=1` when running the UI tests to render sample views into `target\previews`.
