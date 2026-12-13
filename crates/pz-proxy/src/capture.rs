use std::fs::File;
use std::io::{self, BufWriter, Read, Write};
use std::path::Path;

const CAPTURE_MAGIC: [u8; 4] = *b"PZDM";
const CAPTURE_VERSION: u16 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Direction {
    ClientToServer = 0,
    ServerToClient = 1,
}

impl Direction {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::ClientToServer => "C->S",
            Self::ServerToClient => "S->C",
        }
    }

    fn from_u8(v: u8) -> io::Result<Self> {
        match v {
            0 => Ok(Self::ClientToServer),
            1 => Ok(Self::ServerToClient),
            other => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("invalid capture direction byte: {other}"),
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureRecord {
    timestamp_ms: u64,
    direction: Direction,
    payload: Vec<u8>,
}

impl CaptureRecord {
    #[must_use]
    pub fn new(timestamp_ms: u64, direction: Direction, payload: Vec<u8>) -> Self {
        Self {
            timestamp_ms,
            direction,
            payload,
        }
    }

    #[must_use]
    pub fn timestamp_ms(&self) -> u64 {
        self.timestamp_ms
    }

    #[must_use]
    pub fn direction(&self) -> Direction {
        self.direction
    }

    #[must_use]
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }
}

pub struct CaptureWriter {
    out: BufWriter<File>,
}

impl CaptureWriter {
    pub fn create(path: &Path) -> io::Result<Self> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let mut out = BufWriter::new(File::create(path)?);
        out.write_all(&CAPTURE_MAGIC)?;
        out.write_all(&CAPTURE_VERSION.to_le_bytes())?;
        out.flush()?;
        Ok(Self { out })
    }

    pub fn write_record(&mut self, record: &CaptureRecord) -> io::Result<()> {
        let len = u32::try_from(record.payload.len()).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidInput, "capture payload exceeds u32")
        })?;
        self.out.write_all(&record.timestamp_ms.to_le_bytes())?;
        self.out.write_all(&[record.direction as u8])?;
        self.out.write_all(&len.to_le_bytes())?;
        self.out.write_all(&record.payload)?;
        self.out.flush()
    }
}

pub fn read_capture_file(path: &Path) -> io::Result<Vec<CaptureRecord>> {
    let mut file = File::open(path)?;
    let mut header = [0u8; 6];
    file.read_exact(&mut header)?;
    if header[0..4] != CAPTURE_MAGIC {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid .pzdump magic header",
        ));
    }
    let version = u16::from_le_bytes([header[4], header[5]]);
    if version != CAPTURE_VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("unsupported .pzdump version: {version}"),
        ));
    }

    let mut records = Vec::new();
    let mut meta = [0u8; 13];
    loop {
        match file.read_exact(&mut meta) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::UnexpectedEof => break,
            Err(err) => return Err(err),
        }
        let timestamp_ms = u64::from_le_bytes(meta[0..8].try_into().unwrap_or([0; 8]));
        let direction = Direction::from_u8(meta[8])?;
        let len = u32::from_le_bytes(meta[9..13].try_into().unwrap_or([0; 4])) as usize;
        let mut payload = vec![0u8; len];
        file.read_exact(&mut payload)?;
        records.push(CaptureRecord::new(timestamp_ms, direction, payload));
    }

    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_pzdump_records() {
        let mut path = std::env::temp_dir();
        path.push(format!("pz_capture_test_{}.pzdump", std::process::id()));

        {
            let mut writer = CaptureWriter::create(&path).unwrap();
            writer
                .write_record(&CaptureRecord::new(
                    10,
                    Direction::ClientToServer,
                    vec![1, 2, 3],
                ))
                .unwrap();
            writer
                .write_record(&CaptureRecord::new(
                    25,
                    Direction::ServerToClient,
                    vec![4, 5],
                ))
                .unwrap();
        }

        let loaded = read_capture_file(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].direction(), Direction::ClientToServer);
        assert_eq!(loaded[0].payload(), &[1, 2, 3]);
        assert_eq!(loaded[1].timestamp_ms(), 25);
        assert_eq!(loaded[1].payload(), &[4, 5]);
    }
}
