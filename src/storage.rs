use crate::frame::Frame;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{BufWriter, ErrorKind, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use windows::Win32::System::SystemInformation::GetLocalTime;

pub const APP_NAME: &str = "SimpleScreenshot";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Region,
    Window,
    Screen,
    All,
}

impl Mode {
    pub const ALL: [Self; 4] = [Self::Region, Self::Window, Self::Screen, Self::All];

    pub fn label(self) -> &'static str {
        match self {
            Self::Region => "Region",
            Self::Window => "Window",
            Self::Screen => "Full screen",
            Self::All => "All screens",
        }
    }

    pub fn number(self) -> u32 {
        self as u32 + 1
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shortcuts {
    #[default]
    CtrlShift,
    CtrlAlt,
    AltShift,
    Off,
}

impl Shortcuts {
    pub const ALL: [Self; 4] = [Self::CtrlShift, Self::CtrlAlt, Self::AltShift, Self::Off];

    pub fn label(self) -> &'static str {
        match self {
            Self::CtrlShift => "Ctrl + Shift",
            Self::CtrlAlt => "Ctrl + Alt",
            Self::AltShift => "Alt + Shift",
            Self::Off => "Off",
        }
    }

    pub fn combination(self, mode: Mode) -> String {
        if self == Self::Off {
            return String::new();
        }
        format!("{} + {}", self.label(), mode.number())
    }
}

#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Statistics {
    pub saved: u64,
    pub copied: u64,
    pub protected: u64,
    pub bytes: u64,
    pub by_mode: [u64; 4],
    day: String,
    today: u64,
}

impl Statistics {
    pub fn today(&self, date: &str) -> u64 {
        if self.day == date { self.today } else { 0 }
    }

    pub fn record(&mut self, mode: Mode, saved: &Saved, copied: bool, protected: bool) {
        self.today = self.today(&saved.date).saturating_add(1);
        self.day.clone_from(&saved.date);
        self.saved = self.saved.saturating_add(1);
        self.bytes = self.bytes.saturating_add(saved.bytes);
        self.copied = self.copied.saturating_add(u64::from(copied));
        self.protected = self.protected.saturating_add(u64::from(protected));
        let n = &mut self.by_mode[mode as usize];
        *n = n.saturating_add(1);
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Settings {
    pub folder: Option<PathBuf>,
    pub clipboard: bool,
    pub edit: bool,
    pub shortcuts: Shortcuts,
    pub stats: Statistics,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            folder: None,
            clipboard: false,
            edit: true,
            shortcuts: Shortcuts::default(),
            stats: Statistics::default(),
        }
    }
}

impl Settings {
    pub fn file() -> Result<PathBuf> {
        Ok(dirs::data_local_dir()
            .context("Windows could not locate Local AppData")?
            .join(APP_NAME)
            .join("settings.json"))
    }

    pub fn destination(&self) -> Result<PathBuf> {
        if let Some(folder) = &self.folder {
            ensure!(folder.is_absolute(), "Choose an absolute save folder");
            return Ok(folder.clone());
        }
        Ok(dirs::document_dir()
            .context("Windows could not locate Documents. Choose another save folder.")?
            .join(APP_NAME))
    }

    pub fn load(file: &Path) -> Result<Self> {
        match fs::read(file) {
            Ok(data) => serde_json::from_slice(&data)
                .with_context(|| format!("Invalid settings in {}", file.display())),
            Err(err) if err.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(err) => Err(err).with_context(|| format!("Cannot read {}", file.display())),
        }
    }

    pub fn store(&self, file: &Path) -> Result<()> {
        let dir = file.parent().context("Missing settings directory")?;
        fs::create_dir_all(dir)?;
        let mut tmp = NamedTempFile::new_in(dir)?;
        tmp.write_all(&serde_json::to_vec_pretty(self)?)?;
        tmp.as_file().sync_all()?;
        tmp.persist(file)
            .with_context(|| format!("Cannot replace {}", file.display()))?;
        Ok(())
    }
}

pub struct Saved {
    pub path: PathBuf,
    pub bytes: u64,
    date: String,
}

pub fn timestamp() -> (String, String) {
    let now = unsafe { GetLocalTime() };
    (
        format!("{:04}-{:02}-{:02}", now.wYear, now.wMonth, now.wDay),
        format!(
            "{:02}-{:02}-{:02}.{:03}",
            now.wHour, now.wMinute, now.wSecond, now.wMilliseconds
        ),
    )
}

pub fn save_png(frame: &Frame, folder: &Path) -> Result<Saved> {
    let (date, time) = timestamp();
    save_at(frame, folder, date, time)
        .with_context(|| format!("Could not save a PNG in {}", folder.display()))
}

fn save_at(frame: &Frame, folder: &Path, date: String, time: String) -> Result<Saved> {
    fs::create_dir_all(folder)?;
    let mut tmp = NamedTempFile::new_in(folder)?;
    {
        let mut output = BufWriter::new(&mut tmp);
        let mut encoder = png::Encoder::new(&mut output, frame.width(), frame.height());
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&frame.rgb())?;
        writer.finish()?;
        output.flush()?;
    }
    tmp.as_file().sync_all()?;
    let bytes = tmp.as_file().metadata()?.len();
    // Publish only the completed, flattened file. Try a suffix atomically in
    // case another capture already used the same millisecond.
    let mut n = 1;
    loop {
        let suffix = if n == 1 {
            String::new()
        } else {
            format!(" ({n})")
        };
        let path = folder.join(format!("Screenshot {date} {time}{suffix}.png"));
        match tmp.persist_noclobber(&path) {
            Ok(_) => return Ok(Saved { path, bytes, date }),
            Err(err) if err.error.kind() == ErrorKind::AlreadyExists => {
                tmp = err.file;
                n += 1;
            }
            Err(err) => return Err(err.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{editor::Editor, frame::Point};
    use std::io::Cursor;

    #[test]
    fn default_save_location_uses_the_windows_documents_folder() {
        let settings = Settings::default();
        assert_eq!(
            settings.destination().unwrap(),
            dirs::document_dir().unwrap().join("SimpleScreenshot")
        );
        let relative = Settings {
            folder: Some("relative".into()),
            ..settings
        };
        assert!(relative.destination().is_err());
    }

    #[test]
    fn settings_survive_restarts_and_dont_store_screenshots() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("local/settings.json");
        let mut prefs = Settings::load(&file).unwrap();
        assert!(prefs.edit);
        assert!(!prefs.clipboard);
        prefs.store(&file).unwrap();
        prefs.clipboard = true;
        prefs.shortcuts = Shortcuts::CtrlAlt;
        prefs.folder = Some(dir.path().join("Bilder – 📷"));
        prefs.stats.saved = 7;
        prefs.store(&file).unwrap();
        assert_eq!(Settings::load(&file).unwrap(), prefs);
        assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 1);
        fs::write(&file, "{").unwrap();
        assert!(Settings::load(&file).is_err());
    }

    #[test]
    fn png_is_opaque_and_content_independent_and_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("My screenshots");
        let save = |value| {
            let frame = Frame::from_bgra(16, 8, vec![value; 16 * 8 * 4]).unwrap();
            let mut editor = Editor::new(frame);
            editor.begin(Point::new(0, 0), 2);
            editor.extend(Point::new(15, 7));
            editor.commit();
            let saved = save_at(
                editor.image(),
                &folder,
                "2026-03-16".into(),
                "11-22-33.100".into(),
            )
            .unwrap();
            let bytes = fs::read(&saved.path).unwrap();
            let mut reader = png::Decoder::new(Cursor::new(&bytes)).read_info().unwrap();
            let mut buf = vec![0; reader.output_buffer_size().unwrap()];
            let info = reader.next_frame(&mut buf).unwrap();
            assert_eq!(info.color_type, png::ColorType::Rgb);
            assert_eq!(buf, editor.image().rgb());
            assert_eq!(bytes.len() as u64, saved.bytes);
            (saved.path, bytes)
        };
        let first = save(12);
        let second = save(127);
        assert_ne!(first.0, second.0);
        assert_eq!(first.1, second.1);
        assert_eq!(fs::read_dir(folder).unwrap().count(), 2);
    }

    #[test]
    fn stats_count_saved_images_and_roll_over_at_local_midnight() {
        let mut stats = Statistics::default();
        let mut saved = Saved {
            path: PathBuf::new(),
            date: "2026-04-04".into(),
            bytes: 42,
        };
        stats.record(Mode::Region, &saved, true, true);
        stats.record(Mode::Region, &saved, false, false);
        assert_eq!(stats.today("2026-04-04"), 2);
        assert_eq!(stats.today("2026-04-05"), 0);
        saved.date = "2026-04-05".into();
        stats.record(Mode::Screen, &saved, true, false);
        assert_eq!(stats.today("2026-04-05"), 1);
        assert_eq!(
            (stats.saved, stats.copied, stats.protected, stats.bytes),
            (3, 2, 1, 126)
        );
        assert_eq!(stats.by_mode, [2, 0, 1, 0]);
    }

    #[test]
    fn failed_save_does_not_replace_an_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("not a folder");
        fs::write(&file, b"keep").unwrap();
        let frame = Frame::from_bgra(1, 1, vec![1, 2, 3, 4]).unwrap();
        assert!(save_png(&frame, &file).is_err());
        assert_eq!(fs::read(file).unwrap(), b"keep");
    }
}
