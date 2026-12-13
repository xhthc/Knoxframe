use crate::{ByteReader, ByteWriter, PacketEnvelope, PacketId, ProtocolError};

/// Maximum payload sent in a single `RequestData` packet (`RequestDataManager.smallFileSize`).
pub const REQUEST_DATA_CHUNK_SIZE: usize = 1024;
/// Bytes transmitted before pausing for a `PartDataAck` (`RequestDataManager.packSize`).
pub const REQUEST_DATA_ACK_WINDOW: usize = 204_800;
/// Maximum payload accepted in `RequestData` transfers (`RequestDataManager.maxLargeFileSize`).
pub const REQUEST_DATA_MAX_SIZE: usize = 52_428_800;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum RequestType {
    None = 0,
    Request = 1,
    FullData = 2,
    PartData = 3,
    PartDataAck = 4,
}

impl RequestType {
    fn from_u8(v: u8) -> Result<Self, ProtocolError> {
        match v {
            0 => Ok(Self::None),
            1 => Ok(Self::Request),
            2 => Ok(Self::FullData),
            3 => Ok(Self::PartData),
            4 => Ok(Self::PartDataAck),
            other => Err(ProtocolError::InvalidEnumValue("RequestType", other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum RequestId {
    ConnectionDetails = 0,
    ZombieOutfitDescriptors = 1,
    PlayerZombieDescriptors = 2,
    RadioData = 3,
    WorldMap = 4,
    PlayerVisited = 5,
}

impl RequestId {
    fn from_u8(v: u8) -> Result<Self, ProtocolError> {
        match v {
            0 => Ok(Self::ConnectionDetails),
            1 => Ok(Self::ZombieOutfitDescriptors),
            2 => Ok(Self::PlayerZombieDescriptors),
            3 => Ok(Self::RadioData),
            4 => Ok(Self::WorldMap),
            5 => Ok(Self::PlayerVisited),
            other => Err(ProtocolError::InvalidEnumValue("RequestId", other)),
        }
    }
}

/// Wire packet for Build 42.22 `PacketType::RequestData` (ID `43`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RequestDataPacket {
    None(RequestId),
    Request(RequestId),
    FullData {
        id: RequestId,
        data: Vec<u8>,
    },
    PartData {
        id: RequestId,
        total_size: u32,
        offset: u32,
        data: Vec<u8>,
    },
    PartDataAck(RequestId),
}

impl RequestDataPacket {
    #[must_use]
    pub fn id(&self) -> RequestId {
        match self {
            Self::None(id)
            | Self::Request(id)
            | Self::FullData { id, .. }
            | Self::PartData { id, .. }
            | Self::PartDataAck(id) => *id,
        }
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, ProtocolError> {
        let mut r = ByteReader::new(bytes);
        let kind = RequestType::from_u8(r.read_u8()?)?;
        let id = RequestId::from_u8(r.read_u8()?)?;
        match kind {
            RequestType::None => Ok(Self::None(id)),
            RequestType::Request => Ok(Self::Request(id)),
            RequestType::FullData => Ok(Self::FullData {
                id,
                data: r.read_remaining().to_vec(),
            }),
            // A stock 42.22.2 client acknowledges the transfer with just [3, id].
            RequestType::PartData if r.remaining() == 0 => Ok(Self::PartDataAck(id)),
            RequestType::PartData => {
                let total_size = u32::try_from(r.read_i32()?)
                    .map_err(|_| ProtocolError::InvalidFieldValue("total_size"))?;
                let offset = u32::try_from(r.read_i32()?)
                    .map_err(|_| ProtocolError::InvalidFieldValue("offset"))?;
                let part_size = usize::try_from(r.read_i32()?)
                    .map_err(|_| ProtocolError::InvalidFieldValue("part_size"))?;
                if r.remaining() < part_size {
                    return Err(ProtocolError::UnexpectedEof);
                }
                let data = r.read_remaining()[..part_size].to_vec();
                Ok(Self::PartData {
                    id,
                    total_size,
                    offset,
                    data,
                })
            }
            RequestType::PartDataAck => Ok(Self::PartDataAck(id)),
        }
    }

    pub fn encode(&self) -> Result<Vec<u8>, ProtocolError> {
        let mut w = ByteWriter::new();
        match self {
            Self::None(id) => {
                w.write_u8(RequestType::None as u8);
                w.write_u8(*id as u8);
            }
            Self::Request(id) => {
                w.write_u8(RequestType::Request as u8);
                w.write_u8(*id as u8);
            }
            Self::FullData { id, data } => {
                w.write_u8(RequestType::FullData as u8);
                w.write_u8(*id as u8);
                w.write_bytes(data);
            }
            Self::PartData {
                id,
                total_size,
                offset,
                data,
            } => {
                let total_i32 = i32::try_from(*total_size)
                    .map_err(|_| ProtocolError::InvalidFieldValue("total_size"))?;
                let offset_i32 = i32::try_from(*offset)
                    .map_err(|_| ProtocolError::InvalidFieldValue("offset"))?;
                let part_i32 = i32::try_from(data.len())
                    .map_err(|_| ProtocolError::InvalidFieldValue("part_size"))?;
                w.write_u8(RequestType::PartData as u8);
                w.write_u8(*id as u8);
                w.write_i32(total_i32);
                w.write_i32(offset_i32);
                w.write_i32(part_i32);
                w.write_bytes(data);
            }
            Self::PartDataAck(id) => {
                w.write_u8(RequestType::PartData as u8);
                w.write_u8(*id as u8);
            }
        }
        Ok(w.into_vec())
    }

    pub fn to_envelope(&self) -> Result<PacketEnvelope, ProtocolError> {
        Ok(PacketEnvelope::new(PacketId::REQUEST_DATA, self.encode()?))
    }
}

/// Server-side windowed chunk transmitter matching `RequestDataManager`.
#[derive(Debug, Clone)]
pub struct RequestDataSender {
    id: RequestId,
    data: Vec<u8>,
    sent: usize,
}

impl RequestDataSender {
    pub fn new(id: RequestId, data: Vec<u8>) -> Result<Self, ProtocolError> {
        if data.len() > REQUEST_DATA_MAX_SIZE {
            return Err(ProtocolError::InvalidFieldValue(
                "RequestData payload exceeds 50 MiB",
            ));
        }
        Ok(Self { id, data, sent: 0 })
    }

    #[must_use]
    pub fn id(&self) -> RequestId {
        self.id
    }

    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.sent >= self.data.len()
    }

    /// Emits the next window (`FullData` if `< 1024 B`, else up to `204,800 B` of `PartData`).
    pub fn next_window(&mut self) -> Vec<RequestDataPacket> {
        if self.sent == 0 && self.data.len() < REQUEST_DATA_CHUNK_SIZE {
            self.sent = self.data.len();
            return vec![RequestDataPacket::FullData {
                id: self.id,
                data: self.data.clone(),
            }];
        }

        let mut window_bytes = 0;
        let mut packets = Vec::new();
        while window_bytes < REQUEST_DATA_ACK_WINDOW && self.sent < self.data.len() {
            let chunk_len = REQUEST_DATA_CHUNK_SIZE.min(self.data.len() - self.sent);
            let offset = self.sent;
            let slice = self.data[offset..offset + chunk_len].to_vec();
            packets.push(RequestDataPacket::PartData {
                id: self.id,
                total_size: self.data.len() as u32,
                offset: offset as u32,
                data: slice,
            });
            self.sent += chunk_len;
            window_bytes += chunk_len;
        }
        packets
    }
}

/// Client-side receiver matching `RequestDataManager.receiveClientData`.
#[derive(Debug, Clone)]
pub struct RequestDataReceiver {
    id: RequestId,
    buf: Vec<u8>,
    received: usize,
    since_ack: usize,
}

impl RequestDataReceiver {
    #[must_use]
    pub fn new(id: RequestId) -> Self {
        Self {
            id,
            buf: Vec::new(),
            received: 0,
            since_ack: 0,
        }
    }

    /// Feeds one `RequestDataPacket`. Returns `(completed_blob, should_send_ack)`.
    pub fn push(
        &mut self,
        pkt: &RequestDataPacket,
    ) -> Result<(Option<Vec<u8>>, bool), ProtocolError> {
        match pkt {
            RequestDataPacket::FullData { id, data } if *id == self.id => {
                Ok((Some(data.clone()), false))
            }
            RequestDataPacket::PartData {
                id,
                total_size,
                offset,
                data,
            } if *id == self.id => {
                let total = *total_size as usize;
                let off = *offset as usize;
                if total > REQUEST_DATA_MAX_SIZE || off.saturating_add(data.len()) > total {
                    return Err(ProtocolError::InvalidFieldValue("PartData bounds"));
                }
                if self.buf.is_empty() {
                    self.buf.resize(total, 0);
                } else if self.buf.len() != total {
                    return Err(ProtocolError::InvalidFieldValue(
                        "PartData total_size mismatch",
                    ));
                }
                self.buf[off..off + data.len()].copy_from_slice(data);
                self.received += data.len();
                self.since_ack += data.len();

                let send_ack = if self.since_ack >= REQUEST_DATA_ACK_WINDOW {
                    self.since_ack = 0;
                    true
                } else {
                    false
                };
                if self.received >= total {
                    Ok((Some(std::mem::take(&mut self.buf)), send_ack))
                } else {
                    Ok((None, send_ack))
                }
            }
            _ => Err(ProtocolError::InvalidFieldValue(
                "unexpected RequestDataPacket",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_stock_client_connection_details_ack() {
        let wire = [0x03, 0x00];
        let packet = RequestDataPacket::decode(&wire).unwrap();
        assert_eq!(
            packet,
            RequestDataPacket::PartDataAck(RequestId::ConnectionDetails)
        );
        assert_eq!(packet.encode().unwrap(), wire);
        assert!(RequestDataPacket::decode(&[0x03, 0x00, 0x00]).is_err());
    }

    #[test]
    fn small_blob_uses_single_full_data_packet() {
        let mut sender =
            RequestDataSender::new(RequestId::ConnectionDetails, vec![7u8; 512]).unwrap();
        let packets = sender.next_window();
        assert_eq!(packets.len(), 1);
        assert!(sender.is_finished());

        let wire = packets[0].encode().unwrap();
        let decoded = RequestDataPacket::decode(&wire).unwrap();
        let mut receiver = RequestDataReceiver::new(RequestId::ConnectionDetails);
        let (blob, ack) = receiver.push(&decoded).unwrap();
        assert_eq!(blob, Some(vec![7u8; 512]));
        assert!(!ack);
    }

    #[test]
    fn multi_window_blob_triggers_ack_and_reassembles() {
        let original: Vec<u8> = (0..(REQUEST_DATA_ACK_WINDOW + 3000))
            .map(|i| (i % 251) as u8)
            .collect();
        let mut sender =
            RequestDataSender::new(RequestId::ConnectionDetails, original.clone()).unwrap();
        let mut receiver = RequestDataReceiver::new(RequestId::ConnectionDetails);

        let first_window = sender.next_window();
        assert_eq!(first_window.len(), 200);
        assert!(!sender.is_finished());

        let mut ack_seen = false;
        for pkt in &first_window {
            let decoded = RequestDataPacket::decode(&pkt.encode().unwrap()).unwrap();
            let (blob, ack) = receiver.push(&decoded).unwrap();
            assert!(blob.is_none());
            ack_seen |= ack;
        }
        assert!(ack_seen);

        let second_window = sender.next_window();
        assert!(sender.is_finished());
        let mut finished = None;
        for pkt in &second_window {
            let decoded = RequestDataPacket::decode(&pkt.encode().unwrap()).unwrap();
            let (blob, _) = receiver.push(&decoded).unwrap();
            if blob.is_some() {
                finished = blob;
            }
        }
        assert_eq!(finished, Some(original));
    }
}
