use std::collections::HashMap;

use crate::RakNetError;

const MAX_SPLIT_PARTS: usize = 256;
const MAX_PENDING_SPLITS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Reliability {
    Unreliable = 0,
    UnreliableSequenced = 1,
    Reliable = 2,
    ReliableOrdered = 3,
    ReliableSequenced = 4,
    UnreliableAckReceipt = 5,
    ReliableAckReceipt = 6,
    ReliableOrderedAckReceipt = 7,
}

impl Reliability {
    fn from_u8(v: u8) -> Result<Self, RakNetError> {
        match v {
            0 => Ok(Self::Unreliable),
            1 => Ok(Self::UnreliableSequenced),
            2 => Ok(Self::Reliable),
            3 => Ok(Self::ReliableOrdered),
            4 => Ok(Self::ReliableSequenced),
            5 => Ok(Self::UnreliableAckReceipt),
            6 => Ok(Self::ReliableAckReceipt),
            7 => Ok(Self::ReliableOrderedAckReceipt),
            other => Err(RakNetError::InvalidReliability(other)),
        }
    }

    #[must_use]
    pub fn is_reliable(self) -> bool {
        matches!(
            self,
            Self::Reliable
                | Self::ReliableOrdered
                | Self::ReliableSequenced
                | Self::ReliableAckReceipt
                | Self::ReliableOrderedAckReceipt
        )
    }

    #[must_use]
    pub fn is_sequenced(self) -> bool {
        matches!(self, Self::UnreliableSequenced | Self::ReliableSequenced)
    }

    #[must_use]
    pub fn is_ordered(self) -> bool {
        matches!(
            self,
            Self::UnreliableSequenced
                | Self::ReliableOrdered
                | Self::ReliableSequenced
                | Self::ReliableOrderedAckReceipt
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SplitMeta {
    count: u32,
    id: u16,
    index: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    reliability: Reliability,
    reliable_index: Option<u32>,
    sequenced_index: Option<u32>,
    ordered_index: Option<u32>,
    order_channel: Option<u8>,
    split: Option<SplitMeta>,
    payload: Vec<u8>,
}

impl Frame {
    #[must_use]
    pub fn unreliable(payload: Vec<u8>) -> Self {
        Self {
            reliability: Reliability::Unreliable,
            reliable_index: None,
            sequenced_index: None,
            ordered_index: None,
            order_channel: None,
            split: None,
            payload,
        }
    }

    #[must_use]
    pub fn reliable_ordered(
        reliable_index: u32,
        ordered_index: u32,
        order_channel: u8,
        payload: Vec<u8>,
    ) -> Self {
        Self {
            reliability: Reliability::ReliableOrdered,
            reliable_index: Some(reliable_index & 0x00FF_FFFF),
            sequenced_index: None,
            ordered_index: Some(ordered_index & 0x00FF_FFFF),
            order_channel: Some(order_channel),
            split: None,
            payload,
        }
    }

    /// Fragment a reliable ordered message to fit an IP-layer MTU.
    pub fn ordered_fragments(
        mtu: u16,
        first_reliable: u32,
        ordered_index: u32,
        split_id: u16,
        payload: Vec<u8>,
    ) -> Result<Vec<Self>, RakNetError> {
        // Reserve IPv6+UDP (48), frame-set (4), and ordered frame header (10).
        let max_body = usize::from(mtu).saturating_sub(62);
        if payload.len() <= max_body {
            return Ok(vec![Self::reliable_ordered(
                first_reliable,
                ordered_index,
                0,
                payload,
            )]);
        }
        let part_size = max_body
            .checked_sub(10)
            .filter(|&n| n != 0)
            .ok_or(RakNetError::PayloadTooLarge(payload.len()))?;
        let count = payload.len().div_ceil(part_size);
        if count > MAX_SPLIT_PARTS {
            return Err(RakNetError::PayloadTooLarge(payload.len()));
        }
        Ok(payload
            .chunks(part_size)
            .enumerate()
            .map(|(index, part)| {
                let mut frame = Self::reliable_ordered(
                    first_reliable.wrapping_add(index as u32),
                    ordered_index,
                    0,
                    part.to_vec(),
                );
                frame.split = Some(SplitMeta {
                    count: count as u32,
                    id: split_id,
                    index: index as u32,
                });
                frame
            })
            .collect())
    }

    #[must_use]
    pub fn reliability(&self) -> Reliability {
        self.reliability
    }

    #[must_use]
    pub fn reliable_index(&self) -> Option<u32> {
        self.reliable_index
    }

    #[must_use]
    pub fn is_split(&self) -> bool {
        self.split.is_some()
    }

    #[must_use]
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameSet {
    sequence: u32,
    frames: Vec<Frame>,
}

impl FrameSet {
    #[must_use]
    pub fn new(sequence: u32, frames: Vec<Frame>) -> Self {
        Self {
            sequence: sequence & 0x00FF_FFFF,
            frames,
        }
    }

    #[must_use]
    pub fn sequence(&self) -> u32 {
        self.sequence
    }

    #[must_use]
    pub fn frames(&self) -> &[Frame] {
        &self.frames
    }

    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, RakNetError> {
        if bytes.len() < 4 {
            return Err(RakNetError::UnexpectedEof);
        }
        let sequence = read_u24_le(&bytes[1..4])?;
        let mut cursor = 4;
        let mut frames = Vec::new();

        while cursor < bytes.len() {
            let flags = bytes[cursor];
            cursor += 1;
            let reliability = Reliability::from_u8((flags & 0xE0) >> 5)?;
            let is_split = (flags & 0x10) != 0;

            let bit_len = read_u16_be(slice_at(bytes, &mut cursor, 2)?)?;
            let byte_len = usize::from(bit_len).div_ceil(8);

            let reliable_index = if reliability.is_reliable() {
                Some(read_u24_le(slice_at(bytes, &mut cursor, 3)?)?)
            } else {
                None
            };
            let sequenced_index = if reliability.is_sequenced() {
                Some(read_u24_le(slice_at(bytes, &mut cursor, 3)?)?)
            } else {
                None
            };
            let (ordered_index, order_channel) = if reliability.is_ordered() {
                let idx = read_u24_le(slice_at(bytes, &mut cursor, 3)?)?;
                let ch = slice_at(bytes, &mut cursor, 1)?[0];
                (Some(idx), Some(ch))
            } else {
                (None, None)
            };

            let split = if is_split {
                let count = read_u32_be(slice_at(bytes, &mut cursor, 4)?)?;
                let id = read_u16_be(slice_at(bytes, &mut cursor, 2)?)?;
                let index = read_u32_be(slice_at(bytes, &mut cursor, 4)?)?;
                Some(SplitMeta { count, id, index })
            } else {
                None
            };

            let payload = slice_at(bytes, &mut cursor, byte_len)?.to_vec();
            frames.push(Frame {
                reliability,
                reliable_index,
                sequenced_index,
                ordered_index,
                order_channel,
                split,
                payload,
            });
        }

        Ok(Self { sequence, frames })
    }

    pub(crate) fn encode(&self) -> Result<Vec<u8>, RakNetError> {
        let mut out = Vec::with_capacity(64);
        out.push(0x84);
        write_u24_le(&mut out, self.sequence);

        for frame in &self.frames {
            let bit_len = frame
                .payload
                .len()
                .checked_mul(8)
                .and_then(|bits| u16::try_from(bits).ok())
                .ok_or(RakNetError::PayloadTooLarge(frame.payload.len()))?;
            let flags =
                ((frame.reliability as u8) << 5) | if frame.split.is_some() { 0x10 } else { 0 };
            out.push(flags);
            out.extend_from_slice(&bit_len.to_be_bytes());

            if frame.reliability.is_reliable() {
                write_u24_le(&mut out, frame.reliable_index.unwrap_or(0));
            }
            if frame.reliability.is_sequenced() {
                write_u24_le(&mut out, frame.sequenced_index.unwrap_or(0));
            }
            if frame.reliability.is_ordered() {
                write_u24_le(&mut out, frame.ordered_index.unwrap_or(0));
                out.push(frame.order_channel.unwrap_or(0));
            }
            if let Some(split) = frame.split {
                out.extend_from_slice(&split.count.to_be_bytes());
                out.extend_from_slice(&split.id.to_be_bytes());
                out.extend_from_slice(&split.index.to_be_bytes());
            }
            out.extend_from_slice(&frame.payload);
        }

        Ok(out)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AckRange {
    start: u32,
    end: u32,
}

impl AckRange {
    #[must_use]
    pub fn single(seq: u32) -> Self {
        let masked = seq & 0x00FF_FFFF;
        Self {
            start: masked,
            end: masked,
        }
    }

    #[must_use]
    pub fn range(start: u32, end: u32) -> Self {
        let lo = start.min(end) & 0x00FF_FFFF;
        let hi = start.max(end) & 0x00FF_FFFF;
        Self { start: lo, end: hi }
    }

    #[must_use]
    pub fn start(self) -> u32 {
        self.start
    }

    #[must_use]
    pub fn end(self) -> u32 {
        self.end
    }
}

pub(crate) fn decode_ack_ranges(bytes: &[u8]) -> Result<Vec<AckRange>, RakNetError> {
    if bytes.len() < 2 {
        return Err(RakNetError::UnexpectedEof);
    }
    let count = usize::from(read_u16_be(&bytes[0..2])?);
    let mut cursor = 2;
    let mut ranges = Vec::with_capacity(count.min(256));

    for _ in 0..count {
        let single = slice_at(bytes, &mut cursor, 1)?[0] != 0;
        let start = read_u24_le(slice_at(bytes, &mut cursor, 3)?)?;
        let end = if single {
            start
        } else {
            read_u24_le(slice_at(bytes, &mut cursor, 3)?)?
        };
        ranges.push(AckRange::range(start, end));
    }

    Ok(ranges)
}

pub(crate) fn encode_ack_ranges(header: u8, ranges: &[AckRange]) -> Vec<u8> {
    let count = u16::try_from(ranges.len()).unwrap_or(u16::MAX);
    let mut out = Vec::with_capacity(3 + usize::from(count) * 7);
    out.push(header);
    out.extend_from_slice(&count.to_be_bytes());
    for range in ranges.iter().take(usize::from(count)) {
        if range.start == range.end {
            out.push(1);
            write_u24_le(&mut out, range.start);
        } else {
            out.push(0);
            write_u24_le(&mut out, range.start);
            write_u24_le(&mut out, range.end);
        }
    }
    out
}

/// Bounded reassembler for split `RakNet` frames.
#[derive(Debug, Default)]
pub struct SplitAssembler {
    pending: HashMap<u16, Vec<Option<Vec<u8>>>>,
}

impl SplitAssembler {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds a frame into the reassembler and yields a complete payload when ready.
    pub fn push(&mut self, frame: &Frame) -> Result<Option<Vec<u8>>, RakNetError> {
        let Some(meta) = frame.split else {
            return Ok(Some(frame.payload.clone()));
        };

        let count = usize::try_from(meta.count).map_err(|_| RakNetError::InvalidSplitPacket)?;
        let index = usize::try_from(meta.index).map_err(|_| RakNetError::InvalidSplitPacket)?;
        if count == 0 || count > MAX_SPLIT_PARTS || index >= count {
            return Err(RakNetError::InvalidSplitPacket);
        }

        if !self.pending.contains_key(&meta.id) && self.pending.len() >= MAX_PENDING_SPLITS {
            // Evict one stale entry to keep memory strictly bounded.
            if let Some(&evict_id) = self.pending.keys().next() {
                self.pending.remove(&evict_id);
            }
        }

        let slots = self
            .pending
            .entry(meta.id)
            .or_insert_with(|| vec![None; count]);
        if slots.len() != count {
            self.pending.remove(&meta.id);
            return Err(RakNetError::InvalidSplitPacket);
        }

        slots[index] = Some(frame.payload.clone());
        if slots.iter().all(Option::is_some) {
            let parts = self.pending.remove(&meta.id).unwrap_or_default();
            let total: usize = parts.iter().flatten().map(Vec::len).sum();
            let mut merged = Vec::with_capacity(total);
            for part in parts.into_iter().flatten() {
                merged.extend_from_slice(&part);
            }
            return Ok(Some(merged));
        }

        Ok(None)
    }
}

fn slice_at<'a>(bytes: &'a [u8], cursor: &mut usize, len: usize) -> Result<&'a [u8], RakNetError> {
    let end = cursor.checked_add(len).ok_or(RakNetError::UnexpectedEof)?;
    if end > bytes.len() {
        return Err(RakNetError::UnexpectedEof);
    }
    let slice = &bytes[*cursor..end];
    *cursor = end;
    Ok(slice)
}

fn read_u16_be(slice: &[u8]) -> Result<u16, RakNetError> {
    let arr: [u8; 2] = slice.try_into().map_err(|_| RakNetError::UnexpectedEof)?;
    Ok(u16::from_be_bytes(arr))
}

fn read_u32_be(slice: &[u8]) -> Result<u32, RakNetError> {
    let arr: [u8; 4] = slice.try_into().map_err(|_| RakNetError::UnexpectedEof)?;
    Ok(u32::from_be_bytes(arr))
}

fn read_u24_le(slice: &[u8]) -> Result<u32, RakNetError> {
    if slice.len() < 3 {
        return Err(RakNetError::UnexpectedEof);
    }
    Ok(u32::from(slice[0]) | (u32::from(slice[1]) << 8) | (u32::from(slice[2]) << 16))
}

fn write_u24_le(out: &mut Vec<u8>, value: u32) {
    out.push((value & 0xFF) as u8);
    out.push(((value >> 8) & 0xFF) as u8);
    out.push(((value >> 16) & 0xFF) as u8);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reassembles_split_frames_out_of_order() {
        let mut assembler = SplitAssembler::new();
        let part1 = Frame {
            reliability: Reliability::ReliableOrdered,
            reliable_index: Some(1),
            sequenced_index: None,
            ordered_index: Some(0),
            order_channel: Some(0),
            split: Some(SplitMeta {
                count: 2,
                id: 9,
                index: 1,
            }),
            payload: b"world".to_vec(),
        };
        let part0 = Frame {
            reliability: Reliability::ReliableOrdered,
            reliable_index: Some(0),
            sequenced_index: None,
            ordered_index: Some(0),
            order_channel: Some(0),
            split: Some(SplitMeta {
                count: 2,
                id: 9,
                index: 0,
            }),
            payload: b"hello ".to_vec(),
        };

        assert_eq!(assembler.push(&part1).unwrap(), None);
        assert_eq!(
            assembler.push(&part0).unwrap(),
            Some(b"hello world".to_vec())
        );
    }
}
