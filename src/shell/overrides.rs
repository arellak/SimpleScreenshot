//! RegisterHotKey cannot reliably take precedence over shell shortcuts.
//! The tray and panel each own one message loop, and transfer ownership
//! before installing bindings. Keep the callback independent of app borrows.
use crate::shortcuts::{Shortcut, Shortcuts, held_modifiers};
use std::cell::{Cell, RefCell};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub const RECORD_SHORTCUT: u32 = WM_APP + 6;

pub fn supported(s: &Shortcut) -> bool {
    s.valid()
        && (s.key == VK_SNAPSHOT.0 || s.modifiers & MOD_WIN.0 != 0)
        && !(s.key == VK_L.0 && s.modifiers == MOD_WIN.0)
}

#[derive(Clone, Copy)]
struct Target {
    owner: HWND,
    // None previews a chord in the foreground recorder without firing it.
    bindings: Option<Shortcuts>,
}

thread_local! {
    static TARGET: Cell<Option<Target>> = const { Cell::new(None) };
    static SWALLOWED: RefCell<[bool; 256]> = const { RefCell::new([false; 256]) };
}

pub struct Hook(HHOOK);

impl Hook {
    pub fn install(owner: HWND, bindings: Option<Shortcuts>) -> windows::core::Result<Self> {
        let handle = unsafe {
            SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(callback),
                Some(GetModuleHandleW(None)?.into()),
                0,
            )?
        };
        TARGET.set(Some(Target { owner, bindings }));
        Ok(Self(handle))
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        TARGET.set(None);
        unsafe {
            let _ = UnhookWindowsHookEx(self.0);
        }
        SWALLOWED.with_borrow_mut(|keys| keys.fill(false));
    }
}

impl Target {
    fn message(self, chord: Shortcut) -> Option<(u32, WPARAM, LPARAM)> {
        if !supported(&chord) {
            return None;
        }
        if let Some(bindings) = self.bindings {
            let index = bindings.0.iter().position(|&s| s == Some(chord))?;
            let data = (u32::from(chord.key) << 16) | chord.modifiers;
            Some((WM_HOTKEY, WPARAM(index + 1), LPARAM(data as isize)))
        } else {
            Some((
                RECORD_SHORTCUT,
                WPARAM(chord.key.into()),
                LPARAM(chord.modifiers as isize),
            ))
        }
    }

    fn dispatch(self, key: u16) -> bool {
        if let Some(bindings) = self.bindings {
            if !bindings.0.iter().flatten().any(|s| s.key == key) {
                return false;
            }
        } else if unsafe { GetForegroundWindow() } != self.owner {
            return false;
        }
        let chord = Shortcut {
            key,
            // The foreground app's modifiers may differ from our message queue.
            modifiers: held_modifiers(|vk| unsafe { GetAsyncKeyState(vk.0.into()) < 0 }),
        };
        let Some((msg, wp, lp)) = self.message(chord) else {
            return false;
        };
        unsafe { PostMessageW(Some(self.owner), msg, wp, lp).is_ok() }
    }
}

// Consume repeats and the matching release even if modifiers were released first.
fn intercept(key: u8, up: bool, post: impl FnOnce() -> bool) -> bool {
    let index = key as usize;
    if SWALLOWED.with_borrow(|keys| keys[index]) {
        if up {
            SWALLOWED.with_borrow_mut(|keys| keys[index] = false);
        }
        return true;
    }
    if !up && post() {
        SWALLOWED.with_borrow_mut(|keys| keys[index] = true);
        return true;
    }
    false
}

unsafe extern "system" fn callback(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32
        && let Some(target) = TARGET.get()
    {
        let event = unsafe { &*(lp.0 as *const KBDLLHOOKSTRUCT) };
        if let Ok(key) = u8::try_from(event.vkCode)
            && intercept(key, event.flags.contains(LLKHF_UP), || {
                target.dispatch(key.into())
            })
        {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{shell::Hotkeys, storage::Mode};

    const SNIP: Shortcut = Shortcut {
        key: VK_S.0,
        modifiers: MOD_WIN.0 | MOD_SHIFT.0,
    };

    #[test]
    fn exact_match_dispatches_selected_mode_or_previews() {
        let mut target = Target {
            owner: HWND::default(),
            bindings: None,
        };
        assert_eq!(
            target.message(SNIP),
            Some((
                RECORD_SHORTCUT,
                WPARAM(VK_S.0.into()),
                LPARAM(SNIP.modifiers as isize)
            ))
        );
        for mode in Mode::ALL {
            let mut bindings = Shortcuts([None; 4]);
            bindings.0[mode as usize] = Some(SNIP);
            target.bindings = Some(bindings);
            assert_eq!(
                target.message(SNIP),
                Some((WM_HOTKEY, WPARAM(mode.number() as usize), LPARAM(0x53000c)))
            );
            for modifiers in [
                0,
                MOD_WIN.0,
                MOD_SHIFT.0,
                SNIP.modifiers | MOD_CONTROL.0,
                SNIP.modifiers | MOD_ALT.0,
            ] {
                assert!(target.message(Shortcut { modifiers, ..SNIP }).is_none());
            }
            assert!(
                target
                    .message(Shortcut {
                        key: VK_R.0,
                        ..SNIP
                    })
                    .is_none()
            );
        }
    }

    #[test]
    fn only_a_successful_post_consumes_the_press_and_release() {
        let key = VK_S.0 as u8;
        assert!(!intercept(key, false, || false));
        assert!(!intercept(key, true, || unreachable!()));
        assert!(intercept(key, false, || true));
        assert!(intercept(key, false, || unreachable!()));
        assert!(!intercept(VK_A.0 as u8, false, || false));
        assert!(intercept(key, true, || unreachable!()));
        assert!(!intercept(key, false, || false));
    }

    #[test]
    fn override_scope() {
        assert!(supported(&SNIP));
        assert!(supported(&Shortcut {
            key: VK_SNAPSHOT.0,
            modifiers: 0
        }));
        assert!(!supported(&Shortcut {
            key: VK_L.0,
            modifiers: MOD_WIN.0
        }));
        assert!(!supported(&Shortcut {
            key: VK_F22.0,
            modifiers: MOD_ALT.0
        }));
        assert!(!supported(&Shortcut {
            key: VK_LSHIFT.0,
            ..SNIP
        }));
    }

    #[test]
    fn hook_lifetime_follows_registration() {
        let mut hotkeys = Hotkeys::new(HWND::default());
        hotkeys.set(Shortcuts([Some(SNIP), None, None, None]));
        assert!(hotkeys.overrides.is_some());
        assert_eq!(hotkeys.registered, [true, false, false, false]);
        assert_eq!(hotkeys.native, [false; 4]);
        hotkeys.clear();
        assert!(TARGET.get().is_none());
        hotkeys.record();
        assert!(TARGET.get().unwrap().bindings.is_none());
        drop(hotkeys);
        assert!(TARGET.get().is_none());
    }
}
