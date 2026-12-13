use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

use pz_protocol::{ByteReader, ByteWriter, PacketEnvelope, PacketId, ProtocolError};

const MAX_REQUESTS: usize = 128;
const MAX_CHUNK_SIZE: usize = 196 * 1024;
const PART_SIZE: usize = 1000;

#[derive(Debug, Default)]
pub(super) struct Terrain {
    compressed: HashMap<(i32, i32), Vec<u8>>,
    save_map: Option<PathBuf>,
}

impl Terrain {
    pub(super) fn read(
        directory: &Path,
        read_chunk: impl Fn(&Path, usize) -> io::Result<Vec<u8>>,
    ) -> io::Result<Self> {
        if !directory.is_dir() {
            return Ok(Self::default());
        }
        let mut compressed = HashMap::new();
        let mut total = 0;
        for file in fs::read_dir(directory)? {
            let file = file?;
            let path = file.path();
            let Some((x, y)) = path
                .file_stem()
                .and_then(|v| v.to_str())
                .and_then(|v| v.split_once('_'))
                .and_then(|(x, y)| Some((x.parse::<i32>().ok()?, y.parse::<i32>().ok()?)))
            else {
                continue;
            };
            let data = read_chunk(&path, MAX_CHUNK_SIZE)?;
            total += data.len();
            if total > 64 * 1024 * 1024 || compressed.len() >= 4096 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "terrain fixture limit exceeded",
                ));
            }
            compressed.insert((x, y), data);
        }
        Ok(Self {
            compressed,
            save_map: None,
        })
    }

    pub(super) fn use_save_map(&mut self, path: &Path) -> io::Result<()> {
        if !path.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "save map directory not found",
            ));
        }
        self.save_map = Some(path.to_path_buf());
        Ok(())
    }

    fn saved_chunk(&self, x: i32, y: i32) -> Option<Vec<u8>> {
        let path = self
            .save_map
            .as_ref()?
            .join(x.to_string())
            .join(format!("{y}.bin"));
        let mut file = File::open(path).ok()?.take(MAX_CHUNK_SIZE as u64 + 1);
        let mut raw = Vec::new();
        file.read_to_end(&mut raw).ok()?;
        // B42.22.2 saved chunks declare their total length at bytes 5..9.
        let size = i32::from_be_bytes(raw.get(5..9)?.try_into().ok()?);
        if raw.len() > MAX_CHUNK_SIZE || usize::try_from(size).ok()? != raw.len() {
            return None;
        }
        Some(zlib_stored(&raw))
    }

    pub(super) fn respond(
        &self,
        request: &[u8],
    ) -> Result<(Vec<PacketEnvelope>, usize), ProtocolError> {
        let mut r = ByteReader::new(request);
        let count = usize::try_from(r.read_i32()?)
            .map_err(|_| ProtocolError::InvalidFieldValue("chunk count"))?;
        if count > MAX_REQUESTS || r.remaining() != 20 * count {
            return Err(ProtocolError::InvalidFieldValue("chunk request length"));
        }
        let mut replies = Vec::new();
        let mut missing = 0;
        for _ in 0..count {
            let serial = r.read_i32()?;
            let x = r.read_i32()?;
            let y = r.read_i32()?;
            let _client_checksum = r.read_i64()?;
            if let Some(bytes) = self.compressed.get(&(x, y)) {
                append_chunk(&mut replies, serial, bytes);
            } else if let Some(bytes) = self.saved_chunk(x, y) {
                append_chunk(&mut replies, serial, &bytes);
            } else {
                missing += 1;
            }
        }
        Ok((replies, missing))
    }
}

/// A standard zlib stream with DEFLATE stored blocks; does not need a compression crate.
fn zlib_stored(raw: &[u8]) -> Vec<u8> {
    const MAX_BLOCK: usize = u16::MAX as usize;
    let (mut a, mut b) = (1u32, 0u32);
    let mut wrapped = Vec::with_capacity(raw.len() + 32);
    wrapped.extend_from_slice(&[0x78, 0x01]);
    for (index, block) in raw.chunks(MAX_BLOCK).enumerate() {
        let last = (index + 1) * MAX_BLOCK >= raw.len();
        wrapped.push(u8::from(last));
        let length = block.len() as u16;
        wrapped.extend_from_slice(&length.to_le_bytes());
        wrapped.extend_from_slice(&(!length).to_le_bytes());
        wrapped.extend_from_slice(block);
        for &byte in block {
            a = (a + u32::from(byte)) % 65_521;
            b = (b + a) % 65_521;
        }
    }
    if raw.is_empty() {
        wrapped.extend_from_slice(&[1, 0, 0, 255, 255]);
    }
    wrapped.extend_from_slice(&((b << 16) | a).to_be_bytes());
    wrapped
}

fn append_chunk(out: &mut Vec<PacketEnvelope>, serial: i32, bytes: &[u8]) {
    let count = bytes.len().div_ceil(PART_SIZE) as i32;
    for (index, part) in bytes.chunks(PART_SIZE).enumerate() {
        let mut w = ByteWriter::with_capacity(24 + part.len());
        w.write_i32(serial);
        w.write_i32(count);
        w.write_i32(index as i32);
        w.write_i32(bytes.len() as i32);
        w.write_i32((index * PART_SIZE) as i32);
        w.write_i32(part.len() as i32);
        w.write_bytes(part);
        out.push(PacketEnvelope::new(PacketId::SENT_CHUNK, w.into_vec()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_valid_zlib_stored_blocks() {
        assert_eq!(
            zlib_stored(b"hello"),
            [
                0x78, 1, 1, 5, 0, 250, 255, 104, 101, 108, 108, 111, 6, 44, 2, 21
            ],
        );
        let multi = zlib_stored(&vec![42; 65_536]);
        assert_eq!(&multi[2..7], &[0, 255, 255, 0, 0]);
        assert_eq!(&multi[65_542..65_547], &[1, 1, 0, 254, 255]);
    }

    #[test]
    #[ignore = "requires the local reference save map from the dedicated server"]
    fn streams_an_unrecorded_chunk_from_the_save() {
        let map = std::path::PathBuf::from(std::env::var_os("PZ_TEST_SAVE_MAP").unwrap());
        let mut terrain = Terrain::default();
        terrain.use_save_map(&map).unwrap();
        let mut w = ByteWriter::new();
        for word in [1, 901, 1328, 1272] {
            w.write_i32(word);
        }
        w.write_i64(0);
        let (packets, missing) = terrain.respond(&w.into_vec()).unwrap();
        assert_eq!(missing, 0);
        let first = &packets[0];
        assert_eq!(first.id(), PacketId::SENT_CHUNK);
        let mut r = ByteReader::new(first.payload());
        assert_eq!(r.read_i32().unwrap(), 901);
        assert_eq!(&first.payload()[24..26], &[0x78, 0x01]);
    }

    #[test]
    fn serializes_only_known_chunks_under_the_current_client_request_id() {
        let terrain = Terrain {
            compressed: HashMap::from([((2, 3), vec![7; 1008])]),
            save_map: None,
        };
        let mut w = ByteWriter::new();
        w.write_i32(2);
        for (serial, x) in [(9, 2), (10, 5)] {
            w.write_i32(serial);
            w.write_i32(x);
            w.write_i32(3);
            w.write_i64(0);
        }
        let request = w.into_vec();
        let (packets, missing) = terrain.respond(&request).unwrap();
        assert_eq!(missing, 1);
        assert_eq!(packets.len(), 2);
        let mut r = ByteReader::new(packets[1].payload());
        assert_eq!(
            (0..6).map(|_| r.read_i32().unwrap()).collect::<Vec<_>>(),
            [9, 2, 1, 1008, 1000, 8],
        );
        assert_eq!(r.read_remaining(), &[7; 8]);
        assert!(terrain.respond(&request[..request.len() - 1]).is_err());
    }
}
