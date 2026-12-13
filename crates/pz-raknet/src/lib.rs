use std::fmt;

mod frame;
mod handshake;

pub use frame::{AckRange, Frame, FrameSet, Reliability, SplitAssembler};
pub use handshake::{
    ConnectedMessage, ConnectionRequest, ConnectionRequestAccepted, NewIncomingConnection,
    OpenConnectionReply1, OpenConnectionReply2, OpenConnectionRequest1, OpenConnectionRequest2,
    UnconnectedPing, UnconnectedPong,
};

/// Standard 16-byte `RakNet` offline message magic.
pub const OFFLINE_MAGIC: [u8; 16] = [
    0x00, 0xFF, 0xFF, 0x00, 0xFE, 0xFE, 0xFE, 0xFE, 0xFD, 0xFD, 0xFD, 0xFD, 0x12, 0x34, 0x56, 0x78,
];

/// First user-defined packet byte used by Project Zomboid (`RakNetPeerInterface.ID_USER_PACKET_ENUM`).
pub const ID_USER_PACKET_ENUM: u8 = 134;

pub const ID_CONNECTED_PING: u8 = 0x00;
pub const ID_UNCONNECTED_PING: u8 = 0x01;
pub const ID_UNCONNECTED_PING_OPEN: u8 = 0x02;
pub const ID_CONNECTED_PONG: u8 = 0x03;
pub const ID_OPEN_CONNECTION_REQUEST_1: u8 = 0x05;
pub const ID_OPEN_CONNECTION_REPLY_1: u8 = 0x06;
pub const ID_OPEN_CONNECTION_REQUEST_2: u8 = 0x07;
pub const ID_OPEN_CONNECTION_REPLY_2: u8 = 0x08;
pub const ID_CONNECTION_REQUEST: u8 = 0x09;
pub const ID_CONNECTION_REQUEST_ACCEPTED: u8 = 0x10;
pub const ID_NEW_INCOMING_CONNECTION: u8 = 0x13;
pub const ID_DISCONNECTION_NOTIFICATION: u8 = 0x15;
pub const ID_CONNECTION_LOST: u8 = 0x16;
pub const ID_UNCONNECTED_PONG: u8 = 0x1C;
pub const ID_NACK: u8 = 0xA0;
pub const ID_ACK: u8 = 0xC0;

pub const DEFAULT_PROTOCOL_VERSION: u8 = 6;
pub const MIN_MTU: u16 = 400;
pub const MAX_MTU: u16 = 1492;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RakNetError {
    UnexpectedEof,
    InvalidMagic,
    InvalidReliability(u8),
    UnsupportedAddressVersion(u8),
    InvalidSplitPacket,
    PayloadTooLarge(usize),
}

impl fmt::Display for RakNetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEof => write!(f, "unexpected end of RakNet datagram"),
            Self::InvalidMagic => write!(f, "invalid RakNet offline magic bytes"),
            Self::InvalidReliability(v) => write!(f, "invalid RakNet reliability value: {v}"),
            Self::UnsupportedAddressVersion(v) => {
                write!(f, "unsupported RakNet address IP version: {v}")
            }
            Self::InvalidSplitPacket => write!(f, "invalid split frame metadata"),
            Self::PayloadTooLarge(len) => write!(f, "RakNet payload too large: {len} bytes"),
        }
    }
}

impl std::error::Error for RakNetError {}

/// Top-level decoded UDP `RakNet` datagram.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Datagram {
    UnconnectedPing(UnconnectedPing),
    UnconnectedPong(UnconnectedPong),
    OpenConnectionRequest1(OpenConnectionRequest1),
    OpenConnectionReply1(OpenConnectionReply1),
    OpenConnectionRequest2(OpenConnectionRequest2),
    OpenConnectionReply2(OpenConnectionReply2),
    FrameSet(FrameSet),
    Ack(Vec<AckRange>),
    Nack(Vec<AckRange>),
    Unknown { header: u8, payload: Vec<u8> },
}

impl Datagram {
    pub fn decode(bytes: &[u8]) -> Result<Self, RakNetError> {
        let Some(&header) = bytes.first() else {
            return Err(RakNetError::UnexpectedEof);
        };

        match header {
            ID_UNCONNECTED_PING | ID_UNCONNECTED_PING_OPEN => {
                Ok(Self::UnconnectedPing(UnconnectedPing::decode(bytes)?))
            }
            ID_UNCONNECTED_PONG => Ok(Self::UnconnectedPong(UnconnectedPong::decode(bytes)?)),
            ID_OPEN_CONNECTION_REQUEST_1 => Ok(Self::OpenConnectionRequest1(
                OpenConnectionRequest1::decode(bytes)?,
            )),
            ID_OPEN_CONNECTION_REPLY_1 => Ok(Self::OpenConnectionReply1(
                OpenConnectionReply1::decode(bytes)?,
            )),
            ID_OPEN_CONNECTION_REQUEST_2 => Ok(Self::OpenConnectionRequest2(
                OpenConnectionRequest2::decode(bytes)?,
            )),
            ID_OPEN_CONNECTION_REPLY_2 => Ok(Self::OpenConnectionReply2(
                OpenConnectionReply2::decode(bytes)?,
            )),
            h if h & 0xC0 == ID_ACK => Ok(Self::Ack(frame::decode_ack_ranges(&bytes[1..])?)),
            h if h & 0xE0 == ID_NACK => Ok(Self::Nack(frame::decode_ack_ranges(&bytes[1..])?)),
            h if h & 0x80 != 0 => Ok(Self::FrameSet(FrameSet::decode(bytes)?)),
            other => Ok(Self::Unknown {
                header: other,
                payload: bytes[1..].to_vec(),
            }),
        }
    }

    pub fn encode(&self) -> Result<Vec<u8>, RakNetError> {
        match self {
            Self::UnconnectedPing(p) => Ok(p.encode()),
            Self::UnconnectedPong(p) => Ok(p.encode()),
            Self::OpenConnectionRequest1(p) => Ok(p.encode()),
            Self::OpenConnectionReply1(p) => Ok(p.encode()),
            Self::OpenConnectionRequest2(p) => Ok(p.encode()),
            Self::OpenConnectionReply2(p) => Ok(p.encode()),
            Self::FrameSet(fs) => fs.encode(),
            Self::Ack(ranges) => Ok(frame::encode_ack_ranges(ID_ACK, ranges)),
            Self::Nack(ranges) => Ok(frame::encode_ack_ranges(ID_NACK, ranges)),
            Self::Unknown { header, payload } => {
                let mut out = Vec::with_capacity(1 + payload.len());
                out.push(*header);
                out.extend_from_slice(payload);
                Ok(out)
            }
        }
    }

    #[must_use]
    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::UnconnectedPing(_) => "UnconnectedPing",
            Self::UnconnectedPong(_) => "UnconnectedPong",
            Self::OpenConnectionRequest1(_) => "OpenConnectionRequest1",
            Self::OpenConnectionReply1(_) => "OpenConnectionReply1",
            Self::OpenConnectionRequest2(_) => "OpenConnectionRequest2",
            Self::OpenConnectionReply2(_) => "OpenConnectionReply2",
            Self::FrameSet(_) => "FrameSet",
            Self::Ack(_) => "ACK",
            Self::Nack(_) => "NACK",
            Self::Unknown { .. } => "Unknown",
        }
    }
}

/// Human-readable label for a connected `RakNet` inner message ID byte.
#[must_use]
pub fn message_id_name(id: u8) -> &'static str {
    match id {
        ID_CONNECTED_PING => "ID_CONNECTED_PING",
        ID_UNCONNECTED_PING => "ID_UNCONNECTED_PING",
        ID_CONNECTED_PONG => "ID_CONNECTED_PONG",
        ID_CONNECTION_REQUEST => "ID_CONNECTION_REQUEST",
        ID_CONNECTION_REQUEST_ACCEPTED => "ID_CONNECTION_REQUEST_ACCEPTED",
        ID_NEW_INCOMING_CONNECTION => "ID_NEW_INCOMING_CONNECTION",
        ID_DISCONNECTION_NOTIFICATION => "ID_DISCONNECTION_NOTIFICATION",
        ID_CONNECTION_LOST => "ID_CONNECTION_LOST",
        ID_USER_PACKET_ENUM => "ID_USER_PACKET_ENUM",
        44 => "ID_RAKVOICE_OPEN_CHANNEL_REQUEST",
        45 => "ID_RAKVOICE_OPEN_CHANNEL_REPLY",
        46 => "ID_RAKVOICE_CLOSE_CHANNEL",
        _ => "ID_OTHER",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};

    #[test]
    fn roundtrip_offline_handshake_sequence() {
        let client_ping = Datagram::UnconnectedPing(UnconnectedPing::new(123_456, 0xDEAD_BEEF));
        let decoded = Datagram::decode(&client_ping.encode().unwrap()).unwrap();
        assert_eq!(decoded, client_ping);

        let server_pong = Datagram::UnconnectedPong(UnconnectedPong::new(
            123_456,
            0xCAFE_BABE,
            b"Knoxframe".to_vec(),
        ));
        let decoded = Datagram::decode(&server_pong.encode().unwrap()).unwrap();
        assert_eq!(decoded, server_pong);

        let first_req = Datagram::OpenConnectionRequest1(OpenConnectionRequest1::new(
            DEFAULT_PROTOCOL_VERSION,
            1200,
        ));
        let bytes = first_req.encode().unwrap();
        assert_eq!(bytes.len(), 1200);
        assert_eq!(Datagram::decode(&bytes).unwrap(), first_req);

        let first_reply = Datagram::OpenConnectionReply1(OpenConnectionReply1::new(
            0x1122_3344_5566_7788,
            false,
            1200,
        ));
        assert_eq!(
            Datagram::decode(&first_reply.encode().unwrap()).unwrap(),
            first_reply
        );

        let addr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 16261));
        let second_req =
            Datagram::OpenConnectionRequest2(OpenConnectionRequest2::new(addr, 1200, 0x99AA_BBCC));
        assert_eq!(
            Datagram::decode(&second_req.encode().unwrap()).unwrap(),
            second_req
        );

        let second_reply = Datagram::OpenConnectionReply2(OpenConnectionReply2::new(
            0x1122_3344_5566_7788,
            addr,
            1200,
            false,
        ));
        assert_eq!(
            Datagram::decode(&second_reply.encode().unwrap()).unwrap(),
            second_reply
        );
    }

    #[test]
    fn roundtrip_frameset_and_ack() {
        let frame = Frame::reliable_ordered(42, 7, 0, vec![ID_USER_PACKET_ENUM, 0, 1, 9, 8]);
        let set = Datagram::FrameSet(FrameSet::new(15, vec![frame]));
        let wire = set.encode().unwrap();
        assert_eq!(Datagram::decode(&wire).unwrap(), set);

        let ack = Datagram::Ack(vec![AckRange::single(15), AckRange::range(20, 25)]);
        assert_eq!(Datagram::decode(&ack.encode().unwrap()).unwrap(), ack);
    }

    #[test]
    fn roundtrip_connected_handshake_messages() {
        let addr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 16261));

        let req = ConnectedMessage::ConnectionRequest(ConnectionRequest::new(
            0x0102_0304_0506_0708,
            12_345,
            false,
        ));
        assert_eq!(ConnectedMessage::decode(&req.encode()).unwrap(), req);

        let accepted = ConnectedMessage::ConnectionRequestAccepted(ConnectionRequestAccepted::new(
            addr, 3, 12_345, 12_350,
        ));
        assert_eq!(
            ConnectedMessage::decode(&accepted.encode()).unwrap(),
            accepted
        );

        let incoming = ConnectedMessage::NewIncomingConnection(NewIncomingConnection::new(
            addr, 12_345, 12_355,
        ));
        assert_eq!(
            ConnectedMessage::decode(&incoming.encode()).unwrap(),
            incoming
        );

        let keepalive_req = ConnectedMessage::ConnectedPing(99_001);
        assert_eq!(
            ConnectedMessage::decode(&keepalive_req.encode()).unwrap(),
            keepalive_req
        );

        let keepalive_reply = ConnectedMessage::ConnectedPong {
            ping_time: 99_001,
            pong_time: 99_005,
        };
        assert_eq!(
            ConnectedMessage::decode(&keepalive_reply.encode()).unwrap(),
            keepalive_reply
        );
    }
}
