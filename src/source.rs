use std::{fs, io, path::Path};

pub fn read(path: &Path) -> io::Result<String> {
    let bytes = fs::read(path)?;
    if let Some(wide) = bytes.strip_prefix(&[0xff, 0xfe]) {
        decode_utf16(wide, u16::from_le_bytes)
    } else if let Some(wide) = bytes.strip_prefix(&[0xfe, 0xff]) {
        decode_utf16(wide, u16::from_be_bytes)
    } else {
        String::from_utf8(bytes).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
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
