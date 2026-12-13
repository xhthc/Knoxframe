use std::fmt;

mod codec;
mod create_player;
mod handshake;
mod packet_id;
mod service;
mod transfer;

pub use codec::{ByteReader, ByteWriter};
pub use create_player::{CreatePlayerRequest, PlayerPosition, connected_player_reply};
pub use handshake::{
    AccessDeniedPacket, HandshakePacket, KickedPacket, LoginPacket, PlayerConnectPacket,
    QueuePacket, QueueStatus,
};
pub use packet_id::PacketId;
pub use service::{
    ChecksumPacket, PingPacket, SyncClockPacket, TimeSyncPacket, WorldMessagePacket,
    initial_daylight_climate, local_chat_initialization, reject_unsupported_timed_action,
};
pub use transfer::{
    REQUEST_DATA_ACK_WINDOW, REQUEST_DATA_CHUNK_SIZE, REQUEST_DATA_MAX_SIZE, RequestDataPacket,
    RequestDataReceiver, RequestDataSender, RequestId, RequestType,
};

/// Baseline Build 42 protocol version targeted by this crate.
pub const PROTOCOL_VERSION: &str = "42.22";
/// Expected Build 42.22 client/server handshake string (`Core.getGameAndBuildVersion()`).
pub const CLIENT_BUILD_VERSION: &str = "42.22.2";
/// Reference git revision recorded in Build 42.22 `Core.gitRevision`.
pub const PROTOCOL_GIT_REVISION: &str = "3d39148846";
/// First byte written by `PacketTypes$PacketType.doPacket` (`ID_USER_PACKET_ENUM`).
pub const USER_PACKET_MARKER: u8 = 134;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtocolError {
    UnexpectedEof,
    InvalidEnvelopeMarker(u8),
    UnknownPacketId(u16),
    StringTooLong(usize),
    InvalidUtf8,
    InvalidEnumValue(&'static str, u8),
    InvalidFieldValue(&'static str),
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEof => write!(f, "unexpected end of PZ packet buffer"),
            Self::InvalidEnvelopeMarker(b) => {
                write!(
                    f,
                    "invalid PZ envelope marker: expected {USER_PACKET_MARKER}, got {b}"
                )
            }
            Self::UnknownPacketId(id) => {
                write!(f, "unknown Build {PROTOCOL_VERSION} packet id: {id}")
            }
            Self::StringTooLong(len) => write!(f, "UTF-8 string exceeds i16::MAX bytes: {len}"),
            Self::InvalidUtf8 => write!(f, "invalid UTF-8 bytes in string field"),
            Self::InvalidEnumValue(ty, v) => write!(f, "invalid enum ordinal for {ty}: {v}"),
            Self::InvalidFieldValue(name) => write!(f, "invalid value for field: {name}"),
        }
    }
}

impl std::error::Error for ProtocolError {}

/// Wire envelope for every Project Zomboid user message carried inside `RakNet`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PacketEnvelope {
    id: PacketId,
    payload: Vec<u8>,
}

impl PacketEnvelope {
    #[must_use]
    pub fn new(id: PacketId, payload: Vec<u8>) -> Self {
        Self { id, payload }
    }

    #[must_use]
    pub fn id(&self) -> PacketId {
        self.id
    }

    #[must_use]
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, ProtocolError> {
        let mut reader = ByteReader::new(bytes);
        let marker = reader.read_u8()?;
        if marker != USER_PACKET_MARKER {
            return Err(ProtocolError::InvalidEnvelopeMarker(marker));
        }
        let raw_id = reader.read_u16()?;
        let id = PacketId::from_raw(raw_id).ok_or(ProtocolError::UnknownPacketId(raw_id))?;
        let payload = reader.read_remaining().to_vec();
        Ok(Self { id, payload })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut writer = ByteWriter::with_capacity(3 + self.payload.len());
        writer.write_u8(USER_PACKET_MARKER);
        writer.write_u16(self.id.raw());
        writer.write_bytes(&self.payload);
        writer.into_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_roundtrip_matches_b42_do_packet_header() {
        let login = LoginPacket::new("survivor", "secret", CLIENT_BUILD_VERSION, 1);
        let env = HandshakePacket::Login(login.clone()).to_envelope().unwrap();
        let wire = env.encode();

        assert_eq!(wire[0], 134);
        assert_eq!(&wire[1..3], &[0x00, 0x01]);

        let decoded_env = PacketEnvelope::decode(&wire).unwrap();
        assert_eq!(decoded_env.id(), PacketId::LOGIN);
        assert_eq!(
            HandshakePacket::decode(&decoded_env, false).unwrap(),
            HandshakePacket::Login(login)
        );
    }

    #[test]
    fn roundtrip_connection_and_service_packets() {
        let queue = HandshakePacket::LoginQueueRequest(QueuePacket::PlaceInQueue(Box::new(
            QueueStatus::minimal(3, 12, 32),
        )));
        let wire = queue.to_envelope().unwrap().encode();
        assert_eq!(
            HandshakePacket::decode(&PacketEnvelope::decode(&wire).unwrap(), true).unwrap(),
            queue
        );

        let done = HandshakePacket::LoginQueueDone(1450);
        let wire = done.to_envelope().unwrap().encode();
        assert_eq!(wire.len(), 3 + 8);
        assert_eq!(
            HandshakePacket::decode(&PacketEnvelope::decode(&wire).unwrap(), false).unwrap(),
            done
        );

        let denied = HandshakePacket::AccessDenied(AccessDeniedPacket::version_mismatch(
            "42.20.0",
            CLIENT_BUILD_VERSION,
        ));
        let wire = denied.to_envelope().unwrap().encode();
        assert_eq!(
            HandshakePacket::decode(&PacketEnvelope::decode(&wire).unwrap(), true).unwrap(),
            denied
        );

        let checksum_req = HandshakePacket::Checksum(ChecksumPacket::TotalRequest {
            lua: "aaa".to_owned(),
            script: "bbb".to_owned(),
            anim: "ccc".to_owned(),
        });
        let wire = checksum_req.to_envelope().unwrap().encode();
        assert_eq!(
            HandshakePacket::decode(&PacketEnvelope::decode(&wire).unwrap(), false).unwrap(),
            checksum_req
        );

        let ping_reply = HandshakePacket::Ping(PingPacket::Reply {
            ip: "127.0.0.1".to_owned(),
            current_players: 4,
            max_players: 32,
        });
        let wire = ping_reply.to_envelope().unwrap().encode();
        assert_eq!(
            HandshakePacket::decode(&PacketEnvelope::decode(&wire).unwrap(), true).unwrap(),
            ping_reply
        );
    }

    #[test]
    fn all_303_packet_ids_have_names() {
        assert_eq!(PacketId::COUNT, 303);
        for raw in 0..PacketId::COUNT {
            let id = PacketId::from_raw(raw).unwrap();
            assert_ne!(id.name(), "");
        }
        assert!(PacketId::from_raw(PacketId::COUNT).is_none());
    }
}
