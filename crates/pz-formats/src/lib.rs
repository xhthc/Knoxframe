use std::fmt;

mod lotpack;
pub use lotpack::{LotPack, LotSquare};

/// Magic header for Project Zomboid `.lotheader` files.
pub const LOTHEADER_MAGIC: [u8; 4] = *b"LOTH";
/// Magic header for Project Zomboid `.lotpack` files.
pub const LOTPACK_MAGIC: [u8; 4] = *b"LOTP";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormatError {
    UnexpectedEof,
    InvalidMagic([u8; 4]),
    InvalidUtf8,
    UnsupportedVersion(i32),
    InvalidLotLayout,
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEof => write!(f, "unexpected end of world format file"),
            Self::InvalidMagic(m) => write!(f, "invalid world file magic: {m:02X?}"),
            Self::InvalidUtf8 => write!(f, "invalid UTF-8 line in world file"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported world file version: {v}"),
            Self::InvalidLotLayout => write!(f, "invalid Build 42 lot pack layout"),
        }
    }
}

impl std::error::Error for FormatError {}

/// Parsed Build 42 `.lotheader` metadata prefix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LotHeaderInfo {
    version: i32,
    tile_names: Vec<String>,
    chunk_width: i32,
    chunk_height: i32,
    min_level: i32,
    max_level: i32,
}

impl LotHeaderInfo {
    #[must_use]
    pub fn version(&self) -> i32 {
        self.version
    }

    #[must_use]
    pub fn tile_names(&self) -> &[String] {
        &self.tile_names
    }

    #[must_use]
    pub fn chunk_width(&self) -> i32 {
        self.chunk_width
    }

    #[must_use]
    pub fn chunk_height(&self) -> i32 {
        self.chunk_height
    }

    #[must_use]
    pub fn min_level(&self) -> i32 {
        self.min_level
    }

    #[must_use]
    pub fn max_level(&self) -> i32 {
        self.max_level
    }

    /// Parses a `.lotheader` file prefix (`LOTH` magic or legacy version-first header).
    pub fn parse(bytes: &[u8]) -> Result<Self, FormatError> {
        let mut cursor = 0;
        let version = if bytes.get(0..4) == Some(&LOTHEADER_MAGIC) {
            cursor = 4;
            read_i32_le(bytes, &mut cursor)?
        } else {
            read_i32_le(bytes, &mut cursor)?
        };
        if !(0..=1).contains(&version) {
            return Err(FormatError::UnsupportedVersion(version));
        }

        let tile_count = read_i32_le(bytes, &mut cursor)?;
        if tile_count < 0 {
            return Err(FormatError::UnexpectedEof);
        }
        let mut tile_names = Vec::with_capacity(usize::try_from(tile_count).unwrap_or(0).min(8192));
        for _ in 0..tile_count {
            tile_names.push(read_line(bytes, &mut cursor)?);
        }

        if version == 0 {
            let _reserved = read_u8(bytes, &mut cursor)?;
        }
        let chunk_width = read_i32_le(bytes, &mut cursor)?;
        let chunk_height = read_i32_le(bytes, &mut cursor)?;
        let (min_level, max_level) = if version == 0 {
            (0, read_i32_le(bytes, &mut cursor)?)
        } else {
            (
                read_i32_le(bytes, &mut cursor)?,
                read_i32_le(bytes, &mut cursor)?,
            )
        };

        Ok(Self {
            version,
            tile_names,
            chunk_width,
            chunk_height,
            min_level,
            max_level,
        })
    }
}

/// Parsed `.lotpack` file header (`LOTP` magic + format version + chunk count).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LotPackHeader {
    version: i32,
    chunk_count: i32,
}

impl LotPackHeader {
    #[must_use]
    pub fn version(&self) -> i32 {
        self.version
    }

    #[must_use]
    pub fn chunk_count(&self) -> i32 {
        self.chunk_count
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, FormatError> {
        let mut cursor = 0;
        let magic: [u8; 4] = bytes
            .get(0..4)
            .ok_or(FormatError::UnexpectedEof)?
            .try_into()
            .map_err(|_| FormatError::UnexpectedEof)?;
        if magic != LOTPACK_MAGIC {
            return Err(FormatError::InvalidMagic(magic));
        }
        cursor += 4;
        let version = read_i32_le(bytes, &mut cursor)?;
        if !(0..=1).contains(&version) {
            return Err(FormatError::UnsupportedVersion(version));
        }
        let chunk_count = read_i32_le(bytes, &mut cursor)?;
        Ok(Self {
            version,
            chunk_count,
        })
    }
}

fn read_u8(bytes: &[u8], cursor: &mut usize) -> Result<u8, FormatError> {
    let b = *bytes.get(*cursor).ok_or(FormatError::UnexpectedEof)?;
    *cursor += 1;
    Ok(b)
}

fn read_i32_le(bytes: &[u8], cursor: &mut usize) -> Result<i32, FormatError> {
    let end = cursor.checked_add(4).ok_or(FormatError::UnexpectedEof)?;
    let slice = bytes.get(*cursor..end).ok_or(FormatError::UnexpectedEof)?;
    *cursor = end;
    let arr: [u8; 4] = slice.try_into().map_err(|_| FormatError::UnexpectedEof)?;
    Ok(i32::from_le_bytes(arr))
}

fn read_line(bytes: &[u8], cursor: &mut usize) -> Result<String, FormatError> {
    let start = *cursor;
    while *cursor < bytes.len() && bytes[*cursor] != b'\n' {
        *cursor += 1;
    }
    if *cursor >= bytes.len() {
        return Err(FormatError::UnexpectedEof);
    }
    let mut end = *cursor;
    *cursor += 1;
    if end > start && bytes[end - 1] == b'\r' {
        end -= 1;
    }
    let text = std::str::from_utf8(&bytes[start..end]).map_err(|_| FormatError::InvalidUtf8)?;
    Ok(text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_b42_lotheader_v1() {
        let mut raw = Vec::new();
        raw.extend_from_slice(&LOTHEADER_MAGIC);
        raw.extend_from_slice(&1i32.to_le_bytes());
        raw.extend_from_slice(&2i32.to_le_bytes());
        raw.extend_from_slice(b"floors_exterior_natural_01_0\n");
        raw.extend_from_slice(b"walls_exterior_house_01_0\n");
        raw.extend_from_slice(&8i32.to_le_bytes());
        raw.extend_from_slice(&8i32.to_le_bytes());
        raw.extend_from_slice(&(-32i32).to_le_bytes());
        raw.extend_from_slice(&31i32.to_le_bytes());

        let parsed = LotHeaderInfo::parse(&raw).unwrap();
        assert_eq!(parsed.version(), 1);
        assert_eq!(parsed.tile_names().len(), 2);
        assert_eq!(parsed.chunk_width(), 8);
        assert_eq!(parsed.min_level(), -32);
        assert_eq!(parsed.max_level(), 31);
    }

    #[test]
    fn parses_b42_lotpack_header() {
        let mut raw = Vec::new();
        raw.extend_from_slice(&LOTPACK_MAGIC);
        raw.extend_from_slice(&1i32.to_le_bytes());
        raw.extend_from_slice(&1024i32.to_le_bytes());

        let parsed = LotPackHeader::parse(&raw).unwrap();
        assert_eq!(parsed.version(), 1);
        assert_eq!(parsed.chunk_count(), 1024);
    }
}
