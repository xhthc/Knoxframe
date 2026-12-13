//! Build 42 cell layout and tile stacks from the installed world map.
use crate::{FormatError, LotHeaderInfo, LotPackHeader, read_i32_le};

const CHUNKS_PER_CELL: i32 = 32;
const CHUNK_WIDTH: usize = 8;
const SQUARES_PER_LAYER: usize = CHUNK_WIDTH * CHUNK_WIDTH;
const INDEX_START: usize = 12;
const INDEX_STRIDE: usize = 8;

#[derive(Debug)]
pub struct LotPack<'a> {
    file: &'a [u8],
    starts: Vec<usize>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct LotSquare {
    pos: (usize, usize, i32),
    room: Option<i32>,
    tiles: Vec<usize>,
}

impl LotSquare {
    #[must_use]
    pub fn position(&self) -> (usize, usize, i32) {
        self.pos
    }

    #[must_use]
    pub fn room_id(&self) -> Option<i32> {
        self.room
    }

    #[must_use]
    pub fn tile_indices(&self) -> &[usize] {
        &self.tiles
    }
}

impl<'a> LotPack<'a> {
    pub fn parse(file: &'a [u8]) -> Result<Self, FormatError> {
        let head = LotPackHeader::parse(file)?;
        if head.version() != 1 || head.chunk_count() != CHUNKS_PER_CELL.pow(2) {
            return Err(FormatError::InvalidLotLayout);
        }
        let end = INDEX_START + INDEX_STRIDE * head.chunk_count() as usize;
        let table = file
            .get(INDEX_START..end)
            .ok_or(FormatError::UnexpectedEof)?;
        let mut starts = Vec::with_capacity(head.chunk_count() as usize + 1);
        let mut previous = end;
        for item in table.chunks_exact(INDEX_STRIDE) {
            let raw = i32::from_le_bytes(
                item[..4]
                    .try_into()
                    .map_err(|_| FormatError::UnexpectedEof)?,
            );
            let offset = usize::try_from(raw).map_err(|_| FormatError::InvalidLotLayout)?;
            if item[4..] != [0; 4] || offset < previous || offset > file.len() || offset % 4 != 0 {
                return Err(FormatError::InvalidLotLayout);
            }
            starts.push(offset);
            previous = offset;
        }
        starts.push(file.len());
        Ok(Self { file, starts })
    }

    /// Return the cell filename coordinates for a global chunk coordinate.
    #[must_use]
    pub fn cell_for(chunk_x: i32, chunk_y: i32) -> (i32, i32) {
        (
            chunk_x.div_euclid(CHUNKS_PER_CELL),
            chunk_y.div_euclid(CHUNKS_PER_CELL),
        )
    }

    /// Return the packed square stream in the already selected cell.
    #[must_use]
    pub fn chunk_record(&self, chunk_x: i32, chunk_y: i32) -> &'a [u8] {
        let col = chunk_x.rem_euclid(CHUNKS_PER_CELL);
        let row = chunk_y.rem_euclid(CHUNKS_PER_CELL);
        let index = (col * CHUNKS_PER_CELL + row) as usize;
        &self.file[self.starts[index]..self.starts[index + 1]]
    }

    /// Decode the static square stack for the selected global chunk.
    /// This is map data, not the serialized live chunk used by `SentChunk`.
    pub fn squares(
        &self,
        chunk_x: i32,
        chunk_y: i32,
        header: &LotHeaderInfo,
    ) -> Result<Vec<LotSquare>, FormatError> {
        if header.chunk_width() != CHUNK_WIDTH as i32 || header.chunk_height() != CHUNK_WIDTH as i32
        {
            return Err(FormatError::InvalidLotLayout);
        }
        let layers = header
            .max_level()
            .checked_sub(header.min_level())
            .and_then(|delta| delta.checked_add(1))
            .filter(|n| (1..=128).contains(n))
            .ok_or(FormatError::InvalidLotLayout)? as usize;
        parse_squares(
            self.chunk_record(chunk_x, chunk_y),
            header,
            layers * SQUARES_PER_LAYER,
        )
    }
}

fn parse_squares(
    bytes: &[u8],
    header: &LotHeaderInfo,
    max_squares: usize,
) -> Result<Vec<LotSquare>, FormatError> {
    let mut squares = Vec::new();
    let mut cursor = 0;
    let mut square = 0;
    while cursor < bytes.len() {
        let count = read_i32_le(bytes, &mut cursor)?;
        if count == -1 {
            let skip = usize::try_from(read_i32_le(bytes, &mut cursor)?)
                .map_err(|_| FormatError::InvalidLotLayout)?;
            if skip == 0 || skip > max_squares.saturating_sub(square) {
                return Err(FormatError::InvalidLotLayout);
            }
            square += skip;
            continue;
        }
        if count < 0 || square >= max_squares {
            return Err(FormatError::InvalidLotLayout);
        }
        if count > 1 {
            let room = read_i32_le(bytes, &mut cursor)?;
            let mut tiles = Vec::new();
            for _ in 1..count {
                let tile = usize::try_from(read_i32_le(bytes, &mut cursor)?)
                    .map_err(|_| FormatError::InvalidLotLayout)?;
                if tile >= header.tile_names().len() {
                    return Err(FormatError::InvalidLotLayout);
                }
                tiles.push(tile);
            }
            let col = square % SQUARES_PER_LAYER / CHUNK_WIDTH;
            let row = square % CHUNK_WIDTH;
            let level = header.min_level() + (square / SQUARES_PER_LAYER) as i32;
            squares.push(LotSquare {
                pos: (col, row, level),
                room: (room >= 0).then_some(room),
                tiles,
            });
        }
        square += 1;
    }
    Ok(squares)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn indexed_cell() -> Vec<u8> {
        let mut bytes = b"LOTP\x01\x00\x00\x00\x00\x04\x00\x00".to_vec();
        let base = 8204u32;
        for slot in 0..1024 {
            let offset = if slot >= 34 { base + 20 } else { base };
            bytes.extend(offset.to_le_bytes());
            bytes.extend(0u32.to_le_bytes());
        }
        for value in [-1i32, 9, 2, -1, 0] {
            bytes.extend(value.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn indexes_x_major_chunks_and_decompresses_empty_runs() {
        let bytes = indexed_cell();
        let pack = LotPack::parse(&bytes).unwrap();
        let mut header = b"LOTH\x01\x00\x00\x00\x01\x00\x00\x00tile\n".to_vec();
        for value in [8i32, 8, -1, -1] {
            header.extend(value.to_le_bytes());
        }
        let header = LotHeaderInfo::parse(&header).unwrap();
        assert_eq!(LotPack::cell_for(-31, 66), (-1, 2));
        assert_eq!(pack.chunk_record(1, 2), &[] as &[u8]);
        let squares = pack.squares(-31, 65, &header).unwrap();
        assert_eq!(squares.len(), 1);
        assert_eq!(squares[0].position(), (1, 1, -1));
        assert_eq!(squares[0].room_id(), None);
        assert_eq!(squares[0].tile_indices(), &[0]);
    }

    #[test]
    fn rejects_out_of_range_offsets() {
        let mut bytes = indexed_cell();
        bytes[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(
            LotPack::parse(&bytes),
            Err(FormatError::InvalidLotLayout)
        ));
    }

    #[test]
    #[ignore = "requires a locally installed official 42.22.2 world map"]
    fn reads_installed_muldraugh_cell() {
        let path = std::path::PathBuf::from(std::env::var_os("PZ_MAP_ROOT").unwrap());
        let pack = std::fs::read(path.join("world_41_36.lotpack")).unwrap();
        let head = std::fs::read(path.join("41_36.lotheader")).unwrap();
        let pack = LotPack::parse(&pack).unwrap();
        let header = LotHeaderInfo::parse(&head).unwrap();
        let squares = pack.squares(41 * 32, 36 * 32, &header).unwrap();
        assert_ne!(squares, [] as [LotSquare; 0]);
        assert!(squares.iter().all(|s| !s.tile_indices().is_empty()));
    }
}
