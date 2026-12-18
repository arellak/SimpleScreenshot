//! A Windows global shortcut is one virtual key with zero or more modifiers.
//! Recording is local to the focused shortcut dialog.
use crate::storage::Mode;
use serde::{Deserialize, Serialize};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

pub const MODIFIERS: [(u32, &str); 4] = [
    (MOD_CONTROL.0, "Ctrl"),
    (MOD_ALT.0, "Alt"),
    (MOD_SHIFT.0, "Shift"),
    (MOD_WIN.0, "Win"),
];
const MASK: u32 = MOD_CONTROL.0 | MOD_ALT.0 | MOD_SHIFT.0 | MOD_WIN.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Shortcut {
    pub modifiers: u32,
    pub key: u16,
}

impl Shortcut {
    pub fn valid(self) -> bool {
        self.modifiers & !MASK == 0
            && (VK_BACK.0..=254).contains(&self.key)
            && modifier(VIRTUAL_KEY(self.key)).is_none()
            && !matches!(VIRTUAL_KEY(self.key), VK_PACKET | VK_PROCESSKEY)
    }

    pub fn parts(self) -> Vec<String> {
        let mut parts = modifier_names(self.modifiers);
        parts.push(key_name(self.key));
        parts
    }

    pub fn label(self) -> String {
        self.parts().join(" + ")
    }
}

pub fn modifier(vk: VIRTUAL_KEY) -> Option<u32> {
    Some(match vk {
        VK_CONTROL | VK_LCONTROL | VK_RCONTROL => MOD_CONTROL.0,
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT => MOD_SHIFT.0,
        VK_MENU | VK_LMENU | VK_RMENU => MOD_ALT.0,
        VK_LWIN | VK_RWIN => MOD_WIN.0,
        _ => return None,
    })
}

pub fn held_modifiers(down: impl Fn(VIRTUAL_KEY) -> bool) -> u32 {
    (u32::from(down(VK_CONTROL)) * MOD_CONTROL.0)
        | (u32::from(down(VK_MENU)) * MOD_ALT.0)
        | (u32::from(down(VK_SHIFT)) * MOD_SHIFT.0)
        | (u32::from(down(VK_LWIN) || down(VK_RWIN)) * MOD_WIN.0)
}

pub fn modifier_names(flags: u32) -> Vec<String> {
    MODIFIERS
        .iter()
        .filter(|(mask, _)| flags & mask != 0)
        .map(|(_, label)| (*label).into())
        .collect()
}

pub fn key_name(vk: u16) -> String {
    match VIRTUAL_KEY(vk) {
        VK_SNAPSHOT => "PrtSc",
        VK_CANCEL => "Break",
        VK_ESCAPE => "Esc",
        VK_DELETE => "Delete",
        VK_INSERT => "Insert",
        VK_PRIOR => "PgUp",
        VK_NEXT => "PgDn",
        VK_HOME => "Home",
        VK_END => "End",
        VK_PAUSE => "Pause",
        VK_SCROLL => "Scroll Lock",
        VK_NUMLOCK => "Num Lock",
        VK_RETURN => "Enter",
        VK_SPACE => "Space",
        VK_BACK => "Backspace",
        VK_TAB => "Tab",
        VK_CAPITAL => "Caps Lock",
        VK_APPS => "Menu",
        VK_LEFT => "Left",
        VK_RIGHT => "Right",
        VK_UP => "Up",
        VK_DOWN => "Down",
        VK_ADD => "Num +",
        VK_SUBTRACT => "Num −",
        VK_DIVIDE => "Num /",
        VK_MULTIPLY => "Num *",
        VK_DECIMAL => "Num .",
        _ if (VK_A.0..=VK_Z.0).contains(&vk) || (VK_0.0..=VK_9.0).contains(&vk) => {
            return char::from(vk as u8).to_string();
        }
        _ if (VK_F1.0..=VK_F24.0).contains(&vk) => return format!("F{}", vk - VK_F1.0 + 1),
        _ if (VK_NUMPAD0.0..=VK_NUMPAD9.0).contains(&vk) => {
            return format!("Num {}", vk - VK_NUMPAD0.0);
        }
        _ => {
            // OEM punctuation is layout-dependent. Use the user's installed
            // layout and preserve extended scan codes for navigation/media keys.
            let mut buf = [0; 64];
            let scan = unsafe { MapVirtualKeyW(vk.into(), MAPVK_VK_TO_VSC_EX) };
            let lp = ((scan & 0xff) << 16) | (u32::from(scan & 0xff00 == 0xe000) << 24);
            let n = unsafe { GetKeyNameTextW(lp as i32, &mut buf) };
            return if scan != 0 && n > 0 {
                String::from_utf16_lossy(&buf[..n as usize])
            } else {
                format!("VK {vk:02X}")
            };
        }
    }
    .to_owned()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(try_from = "Stored")]
pub struct Shortcuts(pub [Option<Shortcut>; 4]);

#[derive(Deserialize)]
#[serde(untagged)]
enum Stored {
    Custom([Option<Shortcut>; 4]),
    Preset(String),
}

impl TryFrom<Stored> for Shortcuts {
    type Error = &'static str;

    fn try_from(value: Stored) -> Result<Self, Self::Error> {
        match value {
            Stored::Custom(bindings) => {
                if bindings.iter().flatten().all(|s| s.valid()) {
                    Ok(Self(bindings))
                } else {
                    Err("Invalid keyboard shortcut")
                }
            }
            // Preserve each 0.1 profile, including disabled registrations.
            Stored::Preset(name) => match name.as_str() {
                "CtrlShift" => Ok(Self::default()),
                "CtrlAlt" => Ok(Self::numbered(MOD_CONTROL.0 | MOD_ALT.0)),
                "AltShift" => Ok(Self::numbered(MOD_ALT.0 | MOD_SHIFT.0)),
                "Off" => Ok(Self([None; 4])),
                _ => Err("Unknown shortcut preset"),
            },
        }
    }
}

impl Default for Shortcuts {
    fn default() -> Self {
        Self::numbered(MOD_CONTROL.0 | MOD_SHIFT.0)
    }
}

impl Shortcuts {
    fn numbered(modifiers: u32) -> Self {
        Self(Mode::ALL.map(|mode| {
            Some(Shortcut {
                modifiers,
                key: VK_1.0 + mode as u16,
            })
        }))
    }

    pub fn get(self, mode: Mode) -> Option<Shortcut> {
        self.0[mode as usize]
    }

    pub fn conflict(self, mode: Mode, shortcut: Shortcut) -> Option<Mode> {
        Mode::ALL
            .into_iter()
            .find(|&m| m != mode && self.get(m) == Some(shortcut))
    }
}

/// A preview stays separate from the persisted binding until Apply. The
/// on-screen modifiers let people enter keys that the shell intercepts.
pub struct Recording {
    pub mode: Mode,
    pub candidate: Option<Shortcut>,
    pub error: String,
    held: u32,
    pinned: u32,
}

impl Recording {
    pub fn new(mode: Mode) -> Self {
        Self {
            mode,
            candidate: None,
            error: String::new(),
            held: 0,
            pinned: 0,
        }
    }

    pub fn modifiers(&self) -> u32 {
        self.pinned | self.held
    }

    pub fn held(&self) -> u32 {
        self.held
    }

    pub fn hold(&mut self, mask: u32, down: bool) {
        if down {
            self.held |= mask;
        } else {
            self.held &= !mask;
        }
    }

    pub fn toggle(&mut self, mask: u32) {
        self.error.clear();
        // Start from what's shown, so clicking Shift after typing Ctrl+K
        // changes the preview to Ctrl+Shift+K.
        self.pinned = self.preview_modifiers() ^ mask;
        if let Some(key) = &mut self.candidate {
            key.modifiers = self.pinned;
        }
    }

    pub fn preview_modifiers(&self) -> u32 {
        self.candidate.map_or(self.modifiers(), |s| s.modifiers)
    }

    pub fn record(&mut self, key: u16, held: u32) {
        let candidate = Shortcut {
            key,
            modifiers: held | self.modifiers(),
        };
        if candidate.valid() {
            self.error.clear();
            self.candidate = Some(candidate);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{Settings, Theme};

    #[test]
    fn old_presets_migrate_and_preserve_preferences_and_counts() {
        for (old, expected) in [
            ("CtrlShift", Some("Ctrl + Shift + 3")),
            ("CtrlAlt", Some("Ctrl + Alt + 3")),
            ("AltShift", Some("Alt + Shift + 3")),
            ("Off", None),
        ] {
            let settings: Settings = serde_json::from_value(serde_json::json!({
                "shortcuts": old, "clipboard": true, "edit": false, "stats": {"saved": 92}
            }))
            .unwrap();
            assert!(settings.clipboard && !settings.edit);
            assert_eq!(settings.theme, Theme::Dark);
            assert_eq!(settings.stats.saved, 92);
            assert_eq!(
                settings
                    .shortcuts
                    .get(Mode::Screen)
                    .map(Shortcut::label)
                    .as_deref(),
                expected
            );
            let migrated = serde_json::to_string(&settings).unwrap();
            assert_eq!(
                serde_json::from_str::<Settings>(&migrated).unwrap(),
                settings
            );
        }
    }

    #[test]
    fn arbitrary_independent_bindings_and_clear_roundtrip() {
        let mut saved = Shortcuts::default();
        for (i, (key, modifiers, expected)) in [
            (VK_SNAPSHOT, 0, "PrtSc"),
            (VK_NUMPAD0, MOD_ALT.0, "Alt + Num 0"),
            (VK_F24, MOD_SHIFT.0 | MOD_WIN.0, "Shift + Win + F24"),
            (VK_Z, MASK, "Ctrl + Alt + Shift + Win + Z"),
        ]
        .into_iter()
        .enumerate()
        {
            let s = Shortcut {
                key: key.0,
                modifiers,
            };
            assert!(s.valid());
            assert_eq!(s.label(), expected);
            saved.0[i] = Some(s);
        }
        assert_eq!(
            saved.conflict(Mode::Region, saved.get(Mode::Window).unwrap()),
            Some(Mode::Window)
        );
        assert_eq!(
            saved.conflict(Mode::Region, saved.get(Mode::Region).unwrap()),
            None
        );
        saved.0[1] = None;
        let json = serde_json::to_string(&saved).unwrap();
        assert_eq!(serde_json::from_str::<Shortcuts>(&json).unwrap(), saved);
        for key in [
            VK_LWIN,
            VK_CONTROL,
            VK_RMENU,
            VK_SHIFT,
            VK_PACKET,
            VIRTUAL_KEY(0),
        ] {
            assert!(
                !Shortcut {
                    key: key.0,
                    modifiers: 0
                }
                .valid()
            );
        }
    }

    #[test]
    fn recording_tracks_physical_and_clicked_modifiers_without_modifier_only_chords() {
        let mut recording = Recording::new(Mode::Screen);
        recording.hold(MOD_CONTROL.0, true);
        recording.record(VK_CONTROL.0, 0);
        assert!(recording.candidate.is_none());
        recording.record(VK_K.0, 0);
        recording.hold(MOD_CONTROL.0, false);
        assert_eq!(recording.candidate.unwrap().label(), "Ctrl + K");
        recording.toggle(MOD_SHIFT.0);
        assert_eq!(recording.candidate.unwrap().label(), "Ctrl + Shift + K");
        recording.toggle(MOD_CONTROL.0);
        recording.record(VK_F9.0, 0);
        assert_eq!(recording.candidate.unwrap().label(), "Shift + F9");
    }
}
