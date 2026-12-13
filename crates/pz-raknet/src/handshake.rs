use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};

use crate::{
    ID_CONNECTED_PING, ID_CONNECTED_PONG, ID_CONNECTION_REQUEST, ID_CONNECTION_REQUEST_ACCEPTED,
    ID_DISCONNECTION_NOTIFICATION, ID_NEW_INCOMING_CONNECTION, ID_OPEN_CONNECTION_REPLY_1,
    ID_OPEN_CONNECTION_REPLY_2, ID_OPEN_CONNECTION_REQUEST_1, ID_OPEN_CONNECTION_REQUEST_2,
    ID_UNCONNECTED_PING, ID_UNCONNECTED_PONG, ID_USER_PACKET_ENUM, MAX_MTU, MIN_MTU, OFFLINE_MAGIC,
    RakNetError,
};

const SYSTEM_ADDRESS_COUNT: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnconnectedPing {
    time_ms: i64,
    client_guid: u64,
}

impl UnconnectedPing {
    #[must_use]
    pub fn new(time_ms: i64, client_guid: u64) -> Self {
        Self {
            time_ms,
            client_guid,
        }
    }

    #[must_use]
    pub fn time_ms(&self) -> i64 {
        self.time_ms
    }

    #[must_use]
    pub fn client_guid(&self) -> u64 {
        self.client_guid
    }

    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, RakNetError> {
        if bytes.len() < 1 + 8 + 16 + 8 {
            return Err(RakNetError::UnexpectedEof);
        }
        let time_ms = read_i64_be(&bytes[1..9])?;
        verify_magic(&bytes[9..25])?;
        let client_guid = read_u64_be(&bytes[25..33])?;
        Ok(Self {
            time_ms,
            client_guid,
        })
    }

    #[must_use]
    pub(crate) fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(33);
        out.push(ID_UNCONNECTED_PING);
        out.extend_from_slice(&self.time_ms.to_be_bytes());
        out.extend_from_slice(&OFFLINE_MAGIC);
        out.extend_from_slice(&self.client_guid.to_be_bytes());
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnconnectedPong {
    time_ms: i64,
    server_guid: u64,
    motd: Vec<u8>,
}

impl UnconnectedPong {
    #[must_use]
    pub fn new(time_ms: i64, server_guid: u64, motd: Vec<u8>) -> Self {
        Self {
            time_ms,
            server_guid,
            motd,
        }
    }

    #[must_use]
    pub fn time_ms(&self) -> i64 {
        self.time_ms
    }

    #[must_use]
    pub fn server_guid(&self) -> u64 {
        self.server_guid
    }

    #[must_use]
    pub fn motd(&self) -> &[u8] {
        &self.motd
    }

    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, RakNetError> {
        if bytes.len() < 1 + 8 + 8 + 16 + 2 {
            return Err(RakNetError::UnexpectedEof);
        }
        let time_ms = read_i64_be(&bytes[1..9])?;
        let server_guid = read_u64_be(&bytes[9..17])?;
        verify_magic(&bytes[17..33])?;
        let motd_len = usize::from(read_u16_be(&bytes[33..35])?);
        if bytes.len() < 35 + motd_len {
            return Err(RakNetError::UnexpectedEof);
        }
        Ok(Self {
            time_ms,
            server_guid,
            motd: bytes[35..35 + motd_len].to_vec(),
        })
    }

    #[must_use]
    pub(crate) fn encode(&self) -> Vec<u8> {
        let motd_len = u16::try_from(self.motd.len()).unwrap_or(u16::MAX);
        let slice = &self.motd[..usize::from(motd_len)];
        let mut out = Vec::with_capacity(35 + slice.len());
        out.push(ID_UNCONNECTED_PONG);
        out.extend_from_slice(&self.time_ms.to_be_bytes());
        out.extend_from_slice(&self.server_guid.to_be_bytes());
        out.extend_from_slice(&OFFLINE_MAGIC);
        out.extend_from_slice(&motd_len.to_be_bytes());
        out.extend_from_slice(slice);
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenConnectionRequest1 {
    protocol_version: u8,
    mtu_size: u16,
}

impl OpenConnectionRequest1 {
    #[must_use]
    pub fn new(protocol_version: u8, mtu_size: u16) -> Self {
        Self {
            protocol_version,
            mtu_size: mtu_size.clamp(MIN_MTU, MAX_MTU),
        }
    }

    #[must_use]
    pub fn protocol_version(&self) -> u8 {
        self.protocol_version
    }

    #[must_use]
    pub fn mtu_size(&self) -> u16 {
        self.mtu_size
    }

    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, RakNetError> {
        if bytes.len() < 18 {
            return Err(RakNetError::UnexpectedEof);
        }
        verify_magic(&bytes[1..17])?;
        let protocol_version = bytes[17];
        let mtu_size = u16::try_from(bytes.len()).unwrap_or(MAX_MTU);
        Ok(Self {
            protocol_version,
            mtu_size,
        })
    }

    #[must_use]
    pub(crate) fn encode(&self) -> Vec<u8> {
        let total = usize::from(self.mtu_size).max(18);
        let mut out = vec![0u8; total];
        out[0] = ID_OPEN_CONNECTION_REQUEST_1;
        out[1..17].copy_from_slice(&OFFLINE_MAGIC);
        out[17] = self.protocol_version;
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenConnectionReply1 {
    server_guid: u64,
    use_security: bool,
    mtu_size: u16,
}

impl OpenConnectionReply1 {
    #[must_use]
    pub fn new(server_guid: u64, use_security: bool, mtu_size: u16) -> Self {
        Self {
            server_guid,
            use_security,
            mtu_size: mtu_size.clamp(MIN_MTU, MAX_MTU),
        }
    }

    #[must_use]
    pub fn server_guid(&self) -> u64 {
        self.server_guid
    }

    #[must_use]
    pub fn use_security(&self) -> bool {
        self.use_security
    }

    #[must_use]
    pub fn mtu_size(&self) -> u16 {
        self.mtu_size
    }

    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, RakNetError> {
        if bytes.len() < 28 {
            return Err(RakNetError::UnexpectedEof);
        }
        verify_magic(&bytes[1..17])?;
        let server_guid = read_u64_be(&bytes[17..25])?;
        let use_security = bytes[25] != 0;
        let mtu_size = read_u16_be(&bytes[26..28])?;
        Ok(Self {
            server_guid,
            use_security,
            mtu_size,
        })
    }

    #[must_use]
    pub(crate) fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(28);
        out.push(ID_OPEN_CONNECTION_REPLY_1);
        out.extend_from_slice(&OFFLINE_MAGIC);
        out.extend_from_slice(&self.server_guid.to_be_bytes());
        out.push(u8::from(self.use_security));
        out.extend_from_slice(&self.mtu_size.to_be_bytes());
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenConnectionRequest2 {
    server_address: SocketAddr,
    mtu_size: u16,
    client_guid: u64,
}

impl OpenConnectionRequest2 {
    #[must_use]
    pub fn new(server_address: SocketAddr, mtu_size: u16, client_guid: u64) -> Self {
        Self {
            server_address,
            mtu_size: mtu_size.clamp(MIN_MTU, MAX_MTU),
            client_guid,
        }
    }

    #[must_use]
    pub fn server_address(&self) -> SocketAddr {
        self.server_address
    }

    #[must_use]
    pub fn mtu_size(&self) -> u16 {
        self.mtu_size
    }

    #[must_use]
    pub fn client_guid(&self) -> u64 {
        self.client_guid
    }

    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, RakNetError> {
        if bytes.len() < 17 {
            return Err(RakNetError::UnexpectedEof);
        }
        verify_magic(&bytes[1..17])?;
        let (server_address, next) = decode_raknet_addr(bytes, 17)?;
        if bytes.len() < next + 10 {
            return Err(RakNetError::UnexpectedEof);
        }
        let mtu_size = read_u16_be(&bytes[next..next + 2])?;
        let client_guid = read_u64_be(&bytes[next + 2..next + 10])?;
        Ok(Self {
            server_address,
            mtu_size,
            client_guid,
        })
    }

    #[must_use]
    pub(crate) fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(34);
        out.push(ID_OPEN_CONNECTION_REQUEST_2);
        out.extend_from_slice(&OFFLINE_MAGIC);
        encode_raknet_addr(&mut out, self.server_address);
        out.extend_from_slice(&self.mtu_size.to_be_bytes());
        out.extend_from_slice(&self.client_guid.to_be_bytes());
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenConnectionReply2 {
    server_guid: u64,
    client_address: SocketAddr,
    mtu_size: u16,
    use_encryption: bool,
}

impl OpenConnectionReply2 {
    #[must_use]
    pub fn new(
        server_guid: u64,
        client_address: SocketAddr,
        mtu_size: u16,
        use_encryption: bool,
    ) -> Self {
        Self {
            server_guid,
            client_address,
            mtu_size: mtu_size.clamp(MIN_MTU, MAX_MTU),
            use_encryption,
        }
    }

    #[must_use]
    pub fn server_guid(&self) -> u64 {
        self.server_guid
    }

    #[must_use]
    pub fn client_address(&self) -> SocketAddr {
        self.client_address
    }

    #[must_use]
    pub fn mtu_size(&self) -> u16 {
        self.mtu_size
    }

    #[must_use]
    pub fn use_encryption(&self) -> bool {
        self.use_encryption
    }

    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, RakNetError> {
        if bytes.len() < 25 {
            return Err(RakNetError::UnexpectedEof);
        }
        verify_magic(&bytes[1..17])?;
        let server_guid = read_u64_be(&bytes[17..25])?;
        let (client_address, next) = decode_raknet_addr(bytes, 25)?;
        if bytes.len() < next + 3 {
            return Err(RakNetError::UnexpectedEof);
        }
        let mtu_size = read_u16_be(&bytes[next..next + 2])?;
        let use_encryption = bytes[next + 2] != 0;
        Ok(Self {
            server_guid,
            client_address,
            mtu_size,
            use_encryption,
        })
    }

    #[must_use]
    pub(crate) fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(35);
        out.push(ID_OPEN_CONNECTION_REPLY_2);
        out.extend_from_slice(&OFFLINE_MAGIC);
        out.extend_from_slice(&self.server_guid.to_be_bytes());
        encode_raknet_addr(&mut out, self.client_address);
        out.extend_from_slice(&self.mtu_size.to_be_bytes());
        out.push(u8::from(self.use_encryption));
        out
    }
}

fn verify_magic(slice: &[u8]) -> Result<(), RakNetError> {
    if slice == OFFLINE_MAGIC {
        Ok(())
    } else {
        Err(RakNetError::InvalidMagic)
    }
}

fn decode_raknet_addr(bytes: &[u8], offset: usize) -> Result<(SocketAddr, usize), RakNetError> {
    let Some(&ver) = bytes.get(offset) else {
        return Err(RakNetError::UnexpectedEof);
    };
    if ver != 4 {
        return Err(RakNetError::UnsupportedAddressVersion(ver));
    }
    if bytes.len() < offset + 7 {
        return Err(RakNetError::UnexpectedEof);
    }
    let ip = Ipv4Addr::new(
        !bytes[offset + 1],
        !bytes[offset + 2],
        !bytes[offset + 3],
        !bytes[offset + 4],
    );
    let port = read_u16_be(&bytes[offset + 5..offset + 7])?;
    Ok((SocketAddr::V4(SocketAddrV4::new(ip, port)), offset + 7))
}

fn encode_raknet_addr(out: &mut Vec<u8>, addr: SocketAddr) {
    match addr.ip() {
        IpAddr::V4(v4) => {
            out.push(4);
            for octet in v4.octets() {
                out.push(!octet);
            }
            out.extend_from_slice(&addr.port().to_be_bytes());
        }
        IpAddr::V6(_) => {
            out.push(4);
            out.extend_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF]);
            out.extend_from_slice(&addr.port().to_be_bytes());
        }
    }
}

fn read_u16_be(slice: &[u8]) -> Result<u16, RakNetError> {
    let arr: [u8; 2] = slice.try_into().map_err(|_| RakNetError::UnexpectedEof)?;
    Ok(u16::from_be_bytes(arr))
}

fn read_u64_be(slice: &[u8]) -> Result<u64, RakNetError> {
    let arr: [u8; 8] = slice.try_into().map_err(|_| RakNetError::UnexpectedEof)?;
    Ok(u64::from_be_bytes(arr))
}

fn read_i64_be(slice: &[u8]) -> Result<i64, RakNetError> {
    let arr: [u8; 8] = slice.try_into().map_err(|_| RakNetError::UnexpectedEof)?;
    Ok(i64::from_be_bytes(arr))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionRequest {
    client_guid: u64,
    request_time: i64,
    use_security: bool,
}

impl ConnectionRequest {
    #[must_use]
    pub fn new(client_guid: u64, request_time: i64, use_security: bool) -> Self {
        Self {
            client_guid,
            request_time,
            use_security,
        }
    }

    #[must_use]
    pub fn client_guid(&self) -> u64 {
        self.client_guid
    }

    #[must_use]
    pub fn request_time(&self) -> i64 {
        self.request_time
    }

    #[must_use]
    pub fn use_security(&self) -> bool {
        self.use_security
    }

    fn decode(bytes: &[u8]) -> Result<Self, RakNetError> {
        if bytes.len() < 18 {
            return Err(RakNetError::UnexpectedEof);
        }
        Ok(Self {
            client_guid: read_u64_be(&bytes[1..9])?,
            request_time: read_i64_be(&bytes[9..17])?,
            use_security: bytes[17] != 0,
        })
    }

    fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(18);
        out.push(ID_CONNECTION_REQUEST);
        out.extend_from_slice(&self.client_guid.to_be_bytes());
        out.extend_from_slice(&self.request_time.to_be_bytes());
        out.push(u8::from(self.use_security));
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionRequestAccepted {
    client_address: SocketAddr,
    system_index: u16,
    request_time: i64,
    reply_time: i64,
}

impl ConnectionRequestAccepted {
    #[must_use]
    pub fn new(
        client_address: SocketAddr,
        system_index: u16,
        request_time: i64,
        reply_time: i64,
    ) -> Self {
        Self {
            client_address,
            system_index,
            request_time,
            reply_time,
        }
    }

    #[must_use]
    pub fn client_address(&self) -> SocketAddr {
        self.client_address
    }

    #[must_use]
    pub fn system_index(&self) -> u16 {
        self.system_index
    }

    #[must_use]
    pub fn request_time(&self) -> i64 {
        self.request_time
    }

    #[must_use]
    pub fn reply_time(&self) -> i64 {
        self.reply_time
    }

    fn decode(bytes: &[u8]) -> Result<Self, RakNetError> {
        let (client_address, mut cursor) = decode_raknet_addr(bytes, 1)?;
        if bytes.len() < cursor + 2 {
            return Err(RakNetError::UnexpectedEof);
        }
        let system_index = read_u16_be(&bytes[cursor..cursor + 2])?;
        cursor += 2;
        for _ in 0..SYSTEM_ADDRESS_COUNT {
            let (_, next) = decode_raknet_addr(bytes, cursor)?;
            cursor = next;
        }
        if bytes.len() < cursor + 16 {
            return Err(RakNetError::UnexpectedEof);
        }
        let request_time = read_i64_be(&bytes[cursor..cursor + 8])?;
        let reply_time = read_i64_be(&bytes[cursor + 8..cursor + 16])?;
        Ok(Self {
            client_address,
            system_index,
            request_time,
            reply_time,
        })
    }

    fn encode(&self) -> Vec<u8> {
        let placeholder = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0));
        let mut out = Vec::with_capacity(1 + 7 + 2 + SYSTEM_ADDRESS_COUNT * 7 + 16);
        out.push(ID_CONNECTION_REQUEST_ACCEPTED);
        encode_raknet_addr(&mut out, self.client_address);
        out.extend_from_slice(&self.system_index.to_be_bytes());
        for _ in 0..SYSTEM_ADDRESS_COUNT {
            encode_raknet_addr(&mut out, placeholder);
        }
        out.extend_from_slice(&self.request_time.to_be_bytes());
        out.extend_from_slice(&self.reply_time.to_be_bytes());
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewIncomingConnection {
    server_address: SocketAddr,
    request_time: i64,
    reply_time: i64,
}

impl NewIncomingConnection {
    #[must_use]
    pub fn new(server_address: SocketAddr, request_time: i64, reply_time: i64) -> Self {
        Self {
            server_address,
            request_time,
            reply_time,
        }
    }

    #[must_use]
    pub fn server_address(&self) -> SocketAddr {
        self.server_address
    }

    #[must_use]
    pub fn request_time(&self) -> i64 {
        self.request_time
    }

    #[must_use]
    pub fn reply_time(&self) -> i64 {
        self.reply_time
    }

    fn decode(bytes: &[u8]) -> Result<Self, RakNetError> {
        let (server_address, mut cursor) = decode_raknet_addr(bytes, 1)?;
        for _ in 0..SYSTEM_ADDRESS_COUNT {
            let (_, next) = decode_raknet_addr(bytes, cursor)?;
            cursor = next;
        }
        if bytes.len() < cursor + 16 {
            return Err(RakNetError::UnexpectedEof);
        }
        let request_time = read_i64_be(&bytes[cursor..cursor + 8])?;
        let reply_time = read_i64_be(&bytes[cursor + 8..cursor + 16])?;
        Ok(Self {
            server_address,
            request_time,
            reply_time,
        })
    }

    fn encode(&self) -> Vec<u8> {
        let placeholder = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0));
        let mut out = Vec::with_capacity(1 + 7 + SYSTEM_ADDRESS_COUNT * 7 + 16);
        out.push(ID_NEW_INCOMING_CONNECTION);
        encode_raknet_addr(&mut out, self.server_address);
        for _ in 0..SYSTEM_ADDRESS_COUNT {
            encode_raknet_addr(&mut out, placeholder);
        }
        out.extend_from_slice(&self.request_time.to_be_bytes());
        out.extend_from_slice(&self.reply_time.to_be_bytes());
        out
    }
}

/// Decoded inner `RakNet` message carried inside a `FrameSet` payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectedMessage {
    ConnectedPing(i64),
    ConnectedPong { ping_time: i64, pong_time: i64 },
    ConnectionRequest(ConnectionRequest),
    ConnectionRequestAccepted(ConnectionRequestAccepted),
    NewIncomingConnection(NewIncomingConnection),
    DisconnectionNotification,
    UserPayload(Vec<u8>),
    Other { id: u8, payload: Vec<u8> },
}

impl ConnectedMessage {
    pub fn decode(bytes: &[u8]) -> Result<Self, RakNetError> {
        let Some(&id) = bytes.first() else {
            return Err(RakNetError::UnexpectedEof);
        };
        match id {
            ID_CONNECTED_PING => {
                if bytes.len() < 9 {
                    return Err(RakNetError::UnexpectedEof);
                }
                Ok(Self::ConnectedPing(read_i64_be(&bytes[1..9])?))
            }
            ID_CONNECTED_PONG => {
                if bytes.len() < 17 {
                    return Err(RakNetError::UnexpectedEof);
                }
                Ok(Self::ConnectedPong {
                    ping_time: read_i64_be(&bytes[1..9])?,
                    pong_time: read_i64_be(&bytes[9..17])?,
                })
            }
            ID_CONNECTION_REQUEST => Ok(Self::ConnectionRequest(ConnectionRequest::decode(bytes)?)),
            ID_CONNECTION_REQUEST_ACCEPTED => Ok(Self::ConnectionRequestAccepted(
                ConnectionRequestAccepted::decode(bytes)?,
            )),
            ID_NEW_INCOMING_CONNECTION => Ok(Self::NewIncomingConnection(
                NewIncomingConnection::decode(bytes)?,
            )),
            ID_DISCONNECTION_NOTIFICATION => Ok(Self::DisconnectionNotification),
            ID_USER_PACKET_ENUM => Ok(Self::UserPayload(bytes.to_vec())),
            other => Ok(Self::Other {
                id: other,
                payload: bytes[1..].to_vec(),
            }),
        }
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Self::ConnectedPing(t) => {
                let mut out = Vec::with_capacity(9);
                out.push(ID_CONNECTED_PING);
                out.extend_from_slice(&t.to_be_bytes());
                out
            }
            Self::ConnectedPong {
                ping_time,
                pong_time,
            } => {
                let mut out = Vec::with_capacity(17);
                out.push(ID_CONNECTED_PONG);
                out.extend_from_slice(&ping_time.to_be_bytes());
                out.extend_from_slice(&pong_time.to_be_bytes());
                out
            }
            Self::ConnectionRequest(req) => req.encode(),
            Self::ConnectionRequestAccepted(acc) => acc.encode(),
            Self::NewIncomingConnection(inc) => inc.encode(),
            Self::DisconnectionNotification => vec![ID_DISCONNECTION_NOTIFICATION],
            Self::UserPayload(raw) => raw.clone(),
            Self::Other { id, payload } => {
                let mut out = Vec::with_capacity(1 + payload.len());
                out.push(*id);
                out.extend_from_slice(payload);
                out
            }
        }
    }
}
