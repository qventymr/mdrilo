use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt},
    path::{Path, PathBuf},
    process,
    sync::atomic::{AtomicUsize, Ordering},
};
use windows::{
    Win32::{
        Foundation::ERROR_UNABLE_TO_MOVE_REPLACEMENT_2,
        Storage::FileSystem::{
            FILE_SHARE_DELETE, FILE_SHARE_READ, MoveFileW, REPLACE_FILE_FLAGS, ReplaceFileW,
        },
    },
    core::{HRESULT, PCWSTR},
};

#[derive(Clone, Copy)]
enum Encoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
}

impl Encoding {
    fn bom(self) -> &'static [u8] {
        match self {
            Self::Utf8 => &[],
            Self::Utf8Bom => &[0xef, 0xbb, 0xbf],
            Self::Utf16Le => &[0xff, 0xfe],
            Self::Utf16Be => &[0xfe, 0xff],
        }
    }
}

pub struct MarkdownSource {
    pub text: String,
    encoding: Encoding,
}

#[derive(Debug)]
pub enum SaveError {
    Io(io::Error),
    Changed,
    Backup(PathBuf),
}

impl From<io::Error> for SaveError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl MarkdownSource {
    pub fn read(path: &Path) -> io::Result<Self> {
        let mut bytes = fs::read(path)?;
        let encoding = [Encoding::Utf16Le, Encoding::Utf16Be, Encoding::Utf8Bom]
            .into_iter()
            .find(|encoding| bytes.starts_with(encoding.bom()))
            .unwrap_or(Encoding::Utf8);
        let bom_length = encoding.bom().len();
        let text = match encoding {
            Encoding::Utf16Le => decode_utf16(&bytes[bom_length..], u16::from_le_bytes)?,
            Encoding::Utf16Be => decode_utf16(&bytes[bom_length..], u16::from_be_bytes)?,
            Encoding::Utf8 | Encoding::Utf8Bom => {
                bytes.drain(..bom_length);
                String::from_utf8(bytes)
                    .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?
            }
        };
        Ok(Self { text, encoding })
    }

    fn encode(&self) -> Vec<u8> {
        let mut bytes = self.encoding.bom().to_vec();
        match self.encoding {
            Encoding::Utf8 | Encoding::Utf8Bom => bytes.extend(self.text.as_bytes()),
            Encoding::Utf16Le => bytes.extend(self.text.encode_utf16().flat_map(u16::to_le_bytes)),
            Encoding::Utf16Be => bytes.extend(self.text.encode_utf16().flat_map(u16::to_be_bytes)),
        }
        bytes
    }

    pub fn save(&self, path: &Path, text: String) -> Result<Option<Self>, SaveError> {
        if self.text == text {
            return Ok(None);
        }
        let path = fs::canonicalize(path)?;
        let directory = path
            .parent()
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        let staged = SaveFolder::new(directory)?;
        let draft = staged.0.join("draft");
        let next = Self {
            text,
            encoding: self.encoding,
        };
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&draft)?;
        file.write_all(&next.encode())?;
        file.sync_all()?;
        drop(file);

        // Keep ordinary writers out between checking the original and replacing it.
        let mut original = OpenOptions::new()
            .read(true)
            .share_mode((FILE_SHARE_READ | FILE_SHARE_DELETE).0)
            .open(&path)?;
        if original.metadata()?.permissions().readonly() {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied).into());
        }
        let mut bytes = Vec::new();
        original.read_to_end(&mut bytes)?;
        if bytes != self.encode() {
            return Err(SaveError::Changed);
        }
        replace(&path, &draft, &staged.0.join("original"))?;
        Ok(Some(next))
    }
}

fn decode_utf16(bytes: &[u8], decode: fn([u8; 2]) -> u16) -> io::Result<String> {
    let (chunks, remainder) = bytes.as_chunks::<2>();
    if !remainder.is_empty() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    char::decode_utf16(chunks.iter().copied().map(decode))
        .collect::<Result<String, _>>()
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

struct SaveFolder(PathBuf);

impl SaveFolder {
    fn new(parent: &Path) -> io::Result<Self> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        loop {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!(".mdrilo-{}-{id}.tmp", process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => (),
                Err(error) => return Err(error),
            }
        }
    }
}

impl Drop for SaveFolder {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join("draft"));
        let _ = fs::remove_dir(&self.0);
    }
}

fn replace(path: &Path, draft: &Path, backup: &Path) -> Result<(), SaveError> {
    let wide = |path: &Path| {
        path.as_os_str()
            .encode_wide()
            .chain([0])
            .collect::<Vec<_>>()
    };
    let (path_wide, draft_wide, backup_wide) = (wide(path), wide(draft), wide(backup));
    let target = PCWSTR(path_wide.as_ptr());
    let original = PCWSTR(backup_wide.as_ptr());
    let result = unsafe {
        ReplaceFileW(
            target,
            PCWSTR(draft_wide.as_ptr()),
            original,
            REPLACE_FILE_FLAGS(0),
            None,
            None,
        )
    };
    if let Err(error) = result {
        // This failure can leave the original at the backup path.
        if error.code() == HRESULT::from_win32(ERROR_UNABLE_TO_MOVE_REPLACEMENT_2.0)
            && unsafe { MoveFileW(original, target) }.is_err()
        {
            return Err(SaveError::Backup(backup.to_owned()));
        }
        return Err(io::Error::from_raw_os_error(error.code().0 & 0xffff).into());
    }
    let _ = fs::remove_file(backup);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_markdown_with_its_original_encoding_and_line_endings() {
        let scratch = SaveFolder::new(&std::env::temp_dir()).unwrap();
        let path = scratch.0.join("draft");
        for encoding in [
            Encoding::Utf8,
            Encoding::Utf8Bom,
            Encoding::Utf16Le,
            Encoding::Utf16Be,
        ] {
            let source = MarkdownSource {
                text: "# Привет 🌱\r\n\nText\r".into(),
                encoding,
            };
            fs::write(&path, source.encode()).unwrap();
            let opened = MarkdownSource::read(&path).unwrap();
            assert_eq!(opened.text, source.text);
            let edited = opened
                .save(&path, opened.text.replace("Text", "Правка"))
                .unwrap()
                .unwrap();
            let bytes = fs::read(&path).unwrap();
            assert!(bytes.starts_with(encoding.bom()));
            assert_eq!(bytes, edited.encode());
            assert_eq!(
                MarkdownSource::read(&path).unwrap().text,
                "# Привет 🌱\r\n\nПравка\r"
            );
        }
    }

    #[test]
    fn leaves_external_changes_in_place() {
        let scratch = SaveFolder::new(&std::env::temp_dir()).unwrap();
        let path = scratch.0.join("draft");
        fs::write(&path, "# Original").unwrap();
        let source = MarkdownSource::read(&path).unwrap();
        fs::write(&path, "# External edit").unwrap();
        assert!(source.save(&path, source.text.clone()).unwrap().is_none());
        assert!(matches!(
            source.save(&path, "# My edit".into()),
            Err(SaveError::Changed)
        ));
        assert_eq!(fs::read_to_string(path).unwrap(), "# External edit");
    }
}
