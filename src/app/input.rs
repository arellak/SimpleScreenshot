use super::{App, ESCAPE_HOTKEY, Stage};
use crate::{
    editor::Tool,
    frame::Point,
    native::{self, key_down},
    paint::Pos,
    shell::{RECORD_SHORTCUT, TRAY_MESSAGE},
    shortcuts::{held_modifiers, modifier},
    storage::Mode,
    ui::{Action, Page},
};
use anyhow::Result;
use windows::Win32::{
    Foundation::*,
    UI::{
        Input::KeyboardAndMouse::*,
        Shell::{NIN_BALLOONUSERCLICK, NIN_SELECT},
        WindowsAndMessaging::*,
    },
};

impl App {
    pub fn handle(
        &mut self,
        hwnd: HWND,
        message: u32,
        wp: WPARAM,
        lp: LPARAM,
    ) -> Result<Option<LRESULT>> {
        let panel = self.windows.panel;
        if message == crate::resident::TRAY_CHANGED && hwnd == panel {
            self.tray_ready = wp.0 != 0;
            if !self.tray_ready {
                self.show();
            }
            return Ok(Some(LRESULT(0)));
        }
        match message {
            WM_PAINT => self.draw(hwnd)?,
            WM_CLOSE if hwnd == panel && matches!(self.stage, Stage::Idle) => {
                self.cancel_recording();
                if self.tray_ready {
                    self.hide_panel();
                } else {
                    self.command(Action::Quit)?;
                }
            }
            WM_CLOSE => self.cancel(),
            WM_DISPLAYCHANGE if hwnd == self.windows.picker => {
                if matches!(self.stage, Stage::Picking(_)) {
                    self.cancel();
                }
            }
            WM_KILLFOCUS if hwnd == panel => self.cancel_recording(),
            RECORD_SHORTCUT if hwnd == panel => {
                if let Some(recording) = &mut self.recording {
                    self.controls.focus = None;
                    recording.record(wp.0 as u16, lp.0 as u32);
                    native::redraw(panel);
                }
            }
            WM_KILLFOCUS if hwnd == self.windows.picker => self.cancel(),
            WM_TIMECHANGE if hwnd == panel => native::redraw(panel),
            native::SHOW_PANEL => self.show(),
            WM_TIMER if hwnd == panel => self.tick(wp.0)?,
            WM_HOTKEY if wp.0 == ESCAPE_HOTKEY as usize => {
                if matches!(self.stage, Stage::Waiting(_)) {
                    self.cancel();
                }
            }
            WM_HOTKEY
                if (1..=Mode::ALL.len()).contains(&wp.0) && self.hotkeys.registered[wp.0 - 1] =>
            {
                self.request_capture(Mode::ALL[wp.0 - 1])?
            }
            TRAY_MESSAGE => {
                // In NOTIFYICON_VERSION_4 the event is LOWORD(lParam) and
                // the popup anchor (with signed screen coordinates) is wParam.
                match (lp.0 & 0xffff) as u32 {
                    NIN_SELECT | 0x401 | WM_LBUTTONUP => self.show(),
                    WM_CONTEXTMENU => self.tray_menu(native::unpack(wp.0 as isize))?,
                    NIN_BALLOONUSERCLICK => self.command(Action::OpenFolder)?,
                    _ => {}
                }
            }
            WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP
                if hwnd == panel && self.recording.is_some() =>
            {
                self.record_key(message, VIRTUAL_KEY(wp.0 as u16), lp.0 & (1 << 30) != 0)?;
            }
            WM_SYSCHAR if self.recording.is_some() => {}
            WM_KEYDOWN | WM_KEYUP if hwnd == self.windows.picker && wp.0 == VK_SHIFT.0 as usize => {
                if let Stage::Picking(picker) = &mut self.stage
                    && picker
                        .set_precision(message == WM_KEYDOWN && self.controls.pressed.is_none())
                {
                    native::redraw(hwnd);
                }
            }
            WM_KEYDOWN => self.key(hwnd, VIRTUAL_KEY(wp.0 as u16), lp.0 & (1 << 30) != 0)?,
            WM_RBUTTONDOWN if hwnd == self.windows.picker => self.cancel(),
            WM_LBUTTONDOWN | WM_MBUTTONDOWN => {
                self.down(hwnd, native::unpack(lp.0), message == WM_MBUTTONDOWN)?
            }
            WM_LBUTTONUP | WM_MBUTTONUP => {
                self.up(hwnd, native::unpack(lp.0), message == WM_MBUTTONUP)?
            }
            WM_MOUSEMOVE => self.motion(hwnd, native::unpack(lp.0), wp.0 & native::MK_SHIFT != 0),
            native::MOUSE_LEAVE => {
                if self.controls.hover.take().is_some() {
                    native::redraw(hwnd);
                }
            }
            WM_CAPTURECHANGED => {
                self.controls.pressed = None;
                if let Stage::Editing(review) = &mut self.stage {
                    review.end();
                }
                if let Stage::Picking(picker) = &mut self.stage {
                    picker.cancel_drag();
                }
                native::redraw(hwnd);
            }
            WM_MOUSEWHEEL if hwnd == panel && matches!(self.page, Page::License(_)) => {
                let delta = (wp.0 >> 16) as i16;
                self.command(Action::ScrollLicense(-3 * i32::from(delta.signum())))?;
            }
            WM_MOUSEWHEEL if hwnd == self.windows.editor => {
                let pos = self.logical(hwnd, native::mouse(hwnd)?);
                if let Stage::Editing(review) = &mut self.stage {
                    let delta = (wp.0 >> 16) as i16;
                    review.zoom(delta.signum() as i8, Some(pos));
                    native::redraw(hwnd);
                }
            }
            WM_SETCURSOR if lp.0 as u16 == HTCLIENT as u16 => {
                let point = self.pointer_position(hwnd, native::mouse(hwnd).unwrap_or_default());
                let pos = self.logical(hwnd, point);
                let cursor = match &self.stage {
                    _ if self.controls.hit(pos) == Some(Action::MoveToolbar) => IDC_SIZEALL,
                    _ if self.controls.hit(pos).is_some() => IDC_HAND,
                    Stage::Picking(picker) => picker.cursor(point),
                    Stage::Editing(review) if review.over_image(pos) => {
                        if key_down(VK_SPACE) {
                            IDC_SIZEALL
                        } else {
                            IDC_CROSS
                        }
                    }
                    _ => IDC_ARROW,
                };
                native::set_cursor(cursor);
                return Ok(Some(LRESULT(1)));
            }
            _ => return Ok(None),
        }
        Ok(Some(LRESULT(0)))
    }

    fn logical(&self, hwnd: HWND, point: Point) -> Pos {
        let scale = self.windows.scale(hwnd);
        (point.x as f32 / scale, point.y as f32 / scale)
    }

    fn pointer_position(&self, hwnd: HWND, point: Point) -> Point {
        if hwnd == self.windows.picker
            && let Stage::Picking(picker) = &self.stage
        {
            return picker.pointer_position(point);
        }
        point
    }

    fn down(&mut self, hwnd: HWND, point: Point, middle: bool) -> Result<()> {
        let point = self.pointer_position(hwnd, point);
        self.controls.focus = None;
        let pos = self.logical(hwnd, point);
        let hit = self.controls.hit(pos);
        if let Some(action) = hit
            && action != Action::MoveToolbar
        {
            if middle {
                return Ok(());
            }
            self.controls.pressed = Some(action);
        } else if let Stage::Picking(picker) = &mut self.stage {
            if middle || !picker.begin(point, hit == Some(Action::MoveToolbar)) {
                return Ok(());
            }
        } else if let Stage::Editing(review) = &mut self.stage {
            if !review.begin(pos, middle || key_down(VK_SPACE)) {
                return Ok(());
            }
        } else {
            return Ok(());
        }
        unsafe {
            SetCapture(hwnd);
        }
        native::redraw(hwnd);
        Ok(())
    }

    fn motion(&mut self, hwnd: HWND, mut point: Point, shift: bool) {
        if hwnd == self.windows.picker
            && let Stage::Picking(picker) = &mut self.stage
        {
            if picker.set_precision(shift && self.controls.pressed.is_none()) {
                native::redraw(hwnd);
            }
            let target = picker.pointer_motion(point);
            if target != point {
                if native::position_pointer(hwnd, target).is_ok() {
                    point = target;
                } else {
                    picker.set_precision(false);
                }
            }
        }
        let pos = self.logical(hwnd, point);
        let hover = self.controls.hit(pos);
        if self.controls.hover != hover {
            self.controls.hover = hover;
            native::track_mouse(hwnd);
            native::redraw(hwnd);
        }
        match &mut self.stage {
            Stage::Picking(picker) => {
                if picker.move_to(point) {
                    native::redraw(hwnd);
                }
            }
            Stage::Editing(review) => {
                if review.motion(pos) {
                    native::redraw(hwnd);
                }
            }
            _ => {}
        }
    }

    fn up(&mut self, hwnd: HWND, point: Point, middle: bool) -> Result<()> {
        if unsafe { GetCapture() } != hwnd {
            return Ok(());
        }
        let point = self.pointer_position(hwnd, point);
        native::release_mouse();
        let pos = self.logical(hwnd, point);
        if let Some(action) = self.controls.pressed.take() {
            if !middle && self.controls.hit(pos) == Some(action) {
                self.command(action)?;
            }
        } else if let Stage::Picking(picker) = &mut self.stage {
            if !middle && picker.end(point) {
                self.confirm(false)?;
            }
        } else if let Stage::Editing(review) = &mut self.stage {
            review.motion(pos);
            review.end();
        }
        native::redraw(hwnd);
        Ok(())
    }

    fn record_key(&mut self, message: u32, key: VIRTUAL_KEY, repeated: bool) -> Result<()> {
        let Some(r) = &mut self.recording else {
            return Ok(());
        };
        let down = matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN);
        if let Some(mask) = modifier(key) {
            r.hold(mask, down);
        } else if (down && !repeated) || (!down && key == VK_SNAPSHOT) {
            // Print Screen can arrive as a lone key-up. Also consult the
            // message queue for modifiers already held when recording began.
            let flags = held_modifiers(key_down);
            let mods = flags | r.held();
            if key == VK_ESCAPE && mods == 0 {
                return self.command(Action::Cancel);
            }
            if key == VK_TAB && mods & !MOD_SHIFT.0 == 0 {
                self.controls.tab(mods != 0);
            } else if matches!(key, VK_RETURN | VK_SPACE)
                && mods == 0
                && let Some(action) = self.controls.focus
            {
                return self.command(action);
            } else if key == VK_RETURN && mods == 0 && r.candidate.is_some() {
                return self.command(Action::ApplyShortcut);
            } else {
                self.controls.focus = None;
                r.record(key.0, flags);
            }
        }
        native::redraw(self.windows.panel);
        Ok(())
    }

    fn key(&mut self, hwnd: HWND, key: VIRTUAL_KEY, repeated: bool) -> Result<()> {
        let shift = key_down(VK_SHIFT);
        let ctrl = key_down(VK_CONTROL);
        if key == VK_ESCAPE && !repeated {
            match &mut self.stage {
                Stage::Editing(review) if review.editor.is_drawing() => {
                    review.editor.cancel_mark();
                    native::release_mouse();
                    native::redraw(hwnd);
                }
                Stage::Picking(picker) if picker.dragging() => {
                    picker.cancel_drag();
                    native::release_mouse();
                    native::redraw(hwnd);
                }
                Stage::Idle if self.page != Page::Capture => self.command(Action::Back)?,
                Stage::Idle if self.tray_ready => self.hide_panel(),
                _ => self.cancel(),
            }
            return Ok(());
        }
        if let Stage::Picking(picker) = &mut self.stage {
            if picker.mode == Mode::Region && key == VK_M && !ctrl && !repeated {
                picker.toggle_lens();
                native::redraw(hwnd);
                return Ok(());
            }
            if picker.dragging() {
                return Ok(());
            }
            if picker.mode == Mode::Window {
                if key == VK_RETURN && !repeated {
                    self.choose_window()?;
                }
                return Ok(());
            }
            let step = if shift { 10 } else { 1 };
            let delta = match key {
                VK_LEFT => Some((-step, 0)),
                VK_RIGHT => Some((step, 0)),
                VK_UP => Some((0, -step)),
                VK_DOWN => Some((0, step)),
                _ => None,
            };
            if let Some((dx, dy)) = delta {
                picker.nudge(dx, dy);
                native::redraw(hwnd);
                return Ok(());
            }
        }
        if hwnd == self.windows.panel && matches!(self.page, Page::License(_)) {
            let delta = match key {
                VK_UP => Some(-1),
                VK_DOWN => Some(1),
                VK_PRIOR | VK_LEFT => Some(-Page::LICENSE_STEP),
                VK_NEXT | VK_RIGHT => Some(Page::LICENSE_STEP),
                VK_HOME => Some(i32::MIN),
                VK_END => Some(i32::MAX),
                _ => None,
            };
            if let Some(lines) = delta {
                return self.command(Action::ScrollLicense(lines));
            }
        }
        if key == VK_TAB {
            self.controls.tab(shift);
            native::redraw(hwnd);
            return Ok(());
        }
        if matches!(key, VK_RETURN | VK_SPACE)
            && !repeated
            && let Some(action) = self.controls.focus
        {
            return self.command(action);
        }
        if repeated && !matches!(key, VK_ADD | VK_OEM_PLUS | VK_SUBTRACT | VK_OEM_MINUS) {
            return Ok(());
        }
        if matches!(self.stage, Stage::Idle) {
            if !ctrl && !shift && (VK_1.0..=VK_4.0).contains(&key.0) {
                self.request_capture(Mode::ALL[(key.0 - VK_1.0) as usize])?;
            } else if key == VK_RETURN && self.page == Page::Capture {
                self.request_capture(Mode::Region)?;
            }
        } else if matches!(self.stage, Stage::Editing(_) | Stage::Picking(_)) {
            let action = match key {
                VK_RETURN => Action::Save,
                VK_S if ctrl => Action::Save,
                VK_C if ctrl => Action::SaveCopy,
                VK_Z if ctrl && !shift => Action::Undo,
                VK_Y | VK_Z if ctrl => Action::Redo,
                VK_B if !ctrl => Action::Tool(Tool::SafeBlur),
                VK_L if !ctrl => Action::Tool(Tool::Line),
                VK_R if !ctrl => Action::Tool(Tool::Rectangle),
                VK_P if !ctrl => Action::Tool(Tool::Pen),
                VK_V | VK_S if !ctrl => Action::Select,
                VK_H if !ctrl => Action::ToggleToolbar,
                VK_A if ctrl => Action::SelectAll,
                VK_DELETE => Action::ClearSelection,
                VK_ADD | VK_OEM_PLUS => Action::Zoom(1),
                VK_SUBTRACT | VK_OEM_MINUS => Action::Zoom(-1),
                VK_0 | VK_NUMPAD0 => Action::Fit,
                _ => return Ok(()),
            };
            self.controls.focus = None;
            self.command(action)?;
        }
        Ok(())
    }
}
