use crate::{
    ByteReader, ByteWriter, ChecksumPacket, PacketEnvelope, PacketId, PingPacket, ProtocolError,
    RequestDataPacket, SyncClockPacket, TimeSyncPacket, WorldMessagePacket,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginPacket {
    username: String,
    password: String,
    client_version: String,
    auth_type: i32,
}

impl LoginPacket {
    #[must_use]
    pub fn new(
        username: impl Into<String>,
        password: impl Into<String>,
        client_version: impl Into<String>,
        auth_type: i32,
    ) -> Self {
        Self {
            username: username.into(),
            password: password.into(),
            client_version: client_version.into(),
            auth_type,
        }
    }

    #[must_use]
    pub fn username(&self) -> &str {
        &self.username
    }

    #[must_use]
    pub fn password(&self) -> &str {
        &self.password
    }

    #[must_use]
    pub fn client_version(&self) -> &str {
        &self.client_version
    }

    #[must_use]
    pub fn auth_type(&self) -> i32 {
        self.auth_type
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, ProtocolError> {
        let mut r = ByteReader::new(bytes);
        Ok(Self {
            username: r.read_utf()?.trim().to_owned(),
            password: r.read_utf()?.trim().to_owned(),
            client_version: r.read_utf()?.trim().to_owned(),
            auth_type: r.read_i32()?,
        })
    }

    pub fn encode(&self) -> Result<Vec<u8>, ProtocolError> {
        let mut w = ByteWriter::new();
        w.write_utf(&self.username)?;
        w.write_utf(&self.password)?;
        w.write_utf(&self.client_version)?;
        w.write_i32(self.auth_type);
        Ok(w.into_vec())
    }
}

/// Verified Build 42.22 `AccessDeniedPacket` (`PacketType::AccessDenied`, ID `102`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessDeniedPacket {
    reason: String,
}

impl AccessDeniedPacket {
    #[must_use]
    pub fn new(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
        }
    }

    #[must_use]
    pub fn version_mismatch(client_version: &str, server_version: &str) -> Self {
        Self::new(format!(
            "ClientVersionMismatch##{client_version}##{server_version}"
        ))
    }

    #[must_use]
    pub fn reason(&self) -> &str {
        &self.reason
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, ProtocolError> {
        let mut r = ByteReader::new(bytes);
        Ok(Self {
            reason: r.read_utf()?,
        })
    }

    pub fn encode(&self) -> Result<Vec<u8>, ProtocolError> {
        let mut w = ByteWriter::new();
        w.write_utf(&self.reason)?;
        Ok(w.into_vec())
    }
}

/// Server telemetry attached to `QueuePacket::PlaceInQueue` (ID `2`).
#[derive(Debug, Clone, PartialEq)]
pub struct QueueStatus {
    place_in_queue: u8,
    max_players: i16,
    count_players: i16,
    count_zombies: i32,
    daily_stats: [i32; 7],
    time_minutes: u8,
    time_hour: u8,
    time_day: u8,
    time_month: u8,
    time_year: i16,
    climate: [f32; 6],
    season_id: u8,
    moon_phase: u8,
}

impl QueueStatus {
    #[must_use]
    pub fn minimal(place_in_queue: u8, count_players: i16, max_players: i16) -> Self {
        Self {
            place_in_queue,
            max_players,
            count_players,
            count_zombies: 0,
            daily_stats: [0; 7],
            time_minutes: 0,
            time_hour: 9,
            time_day: 8,
            time_month: 6,
            time_year: 1993,
            climate: [20.0, 0.5, 0.0, 5.0, 0.0, 0.0],
            season_id: 1,
            moon_phase: 0,
        }
    }

    #[must_use]
    pub fn place_in_queue(&self) -> u8 {
        self.place_in_queue
    }

    #[must_use]
    pub fn max_players(&self) -> i16 {
        self.max_players
    }

    #[must_use]
    pub fn count_players(&self) -> i16 {
        self.count_players
    }

    fn decode(r: &mut ByteReader<'_>) -> Result<Self, ProtocolError> {
        let place_in_queue = r.read_u8()?;
        let max_players = r.read_i16()?;
        let count_players = r.read_i16()?;
        let count_zombies = r.read_i32()?;
        let mut daily_stats = [0i32; 7];
        for slot in &mut daily_stats {
            *slot = r.read_i32()?;
        }
        let time_minutes = r.read_u8()?;
        let time_hour = r.read_u8()?;
        let time_day = r.read_u8()?;
        let time_month = r.read_u8()?;
        let time_year = r.read_i16()?;
        let mut climate = [0.0f32; 6];
        for slot in &mut climate {
            *slot = r.read_f32()?;
        }
        let season_id = r.read_u8()?;
        let moon_phase = r.read_u8()?;
        Ok(Self {
            place_in_queue,
            max_players,
            count_players,
            count_zombies,
            daily_stats,
            time_minutes,
            time_hour,
            time_day,
            time_month,
            time_year,
            climate,
            season_id,
            moon_phase,
        })
    }

    fn encode(&self, w: &mut ByteWriter) {
        w.write_u8(self.place_in_queue);
        w.write_i16(self.max_players);
        w.write_i16(self.count_players);
        w.write_i32(self.count_zombies);
        for val in self.daily_stats {
            w.write_i32(val);
        }
        w.write_u8(self.time_minutes);
        w.write_u8(self.time_hour);
        w.write_u8(self.time_day);
        w.write_u8(self.time_month);
        w.write_i16(self.time_year);
        for val in self.climate {
            w.write_f32(val);
        }
        w.write_u8(self.season_id);
        w.write_u8(self.moon_phase);
    }
}

/// Verified Build 42.22 `QueuePacket` (`PacketType::LoginQueueRequest`, ID `2`).
#[derive(Debug, Clone, PartialEq)]
pub enum QueuePacket {
    None,
    ConnectionImmediate,
    PlaceInQueue(Box<QueueStatus>),
}

impl QueuePacket {
    pub fn decode(bytes: &[u8]) -> Result<Self, ProtocolError> {
        if bytes.is_empty() {
            return Ok(Self::None);
        }
        let mut r = ByteReader::new(bytes);
        match r.read_u8()? {
            0 => Ok(Self::None),
            1 => Ok(Self::ConnectionImmediate),
            2 => Ok(Self::PlaceInQueue(Box::new(QueueStatus::decode(&mut r)?))),
            other => Err(ProtocolError::InvalidEnumValue(
                "QueuePacket::MessageType",
                other,
            )),
        }
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = ByteWriter::new();
        match self {
            Self::None => w.write_u8(0),
            Self::ConnectionImmediate => w.write_u8(1),
            Self::PlaceInQueue(status) => {
                w.write_u8(2);
                status.encode(&mut w);
            }
        }
        w.into_vec()
    }
}

/// Verified Build 42.22 `ConnectPacket` (`PacketType::PlayerConnect`, ID `6`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerConnectPacket {
    index: u8,
    range: u8,
    extra_info_flags: u8,
}

impl PlayerConnectPacket {
    #[must_use]
    pub fn new(index: u8, range: u8, extra_info_flags: u8) -> Self {
        Self {
            index,
            range,
            extra_info_flags,
        }
    }

    #[must_use]
    pub fn index(self) -> u8 {
        self.index
    }

    #[must_use]
    pub fn range(self) -> u8 {
        self.range
    }

    #[must_use]
    pub fn extra_info_flags(self) -> u8 {
        self.extra_info_flags
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, ProtocolError> {
        let mut r = ByteReader::new(bytes);
        Ok(Self {
            index: r.read_u8()?,
            range: r.read_u8()?,
            extra_info_flags: r.read_u8()?,
        })
    }

    #[must_use]
    pub fn encode(self) -> Vec<u8> {
        vec![self.index, self.range, self.extra_info_flags]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KickedPacket {
    description: String,
    reason: String,
}

impl KickedPacket {
    #[must_use]
    pub fn new(description: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            description: description.into(),
            reason: reason.into(),
        }
    }

    #[must_use]
    pub fn description(&self) -> &str {
        &self.description
    }

    #[must_use]
    pub fn reason(&self) -> &str {
        &self.reason
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, ProtocolError> {
        let mut r = ByteReader::new(bytes);
        Ok(Self {
            description: r.read_utf()?,
            reason: r.read_utf()?,
        })
    }

    pub fn encode(&self) -> Result<Vec<u8>, ProtocolError> {
        let mut w = ByteWriter::new();
        w.write_utf(&self.description)?;
        w.write_utf(&self.reason)?;
        Ok(w.into_vec())
    }
}

/// High-level typed connection and service packets decoded from a `PacketEnvelope`.
#[derive(Debug, Clone, PartialEq)]
pub enum HandshakePacket {
    Checksum(ChecksumPacket),
    Login(LoginPacket),
    LoginQueueRequest(QueuePacket),
    LoginQueueDone(i64),
    PlayerConnect(PlayerConnectPacket),
    RequestData(RequestDataPacket),
    TimeSync(TimeSyncPacket),
    AccessDenied(AccessDeniedPacket),
    SyncClock(SyncClockPacket),
    WorldMessage(WorldMessagePacket),
    Kicked(KickedPacket),
    Ping(PingPacket),
    Unhandled { id: PacketId, payload: Vec<u8> },
}

impl HandshakePacket {
    pub fn decode(envelope: &PacketEnvelope, from_server: bool) -> Result<Self, ProtocolError> {
        match envelope.id() {
            PacketId::CHECKSUM => {
                let pkt = if from_server {
                    ChecksumPacket::decode_server_to_client(envelope.payload())?
                } else {
                    ChecksumPacket::decode_client_to_server(envelope.payload())?
                };
                Ok(Self::Checksum(pkt))
            }
            PacketId::LOGIN => Ok(Self::Login(LoginPacket::decode(envelope.payload())?)),
            PacketId::LOGIN_QUEUE_REQUEST => Ok(Self::LoginQueueRequest(QueuePacket::decode(
                envelope.payload(),
            )?)),
            PacketId::LOGIN_QUEUE_DONE => {
                let mut r = ByteReader::new(envelope.payload());
                Ok(Self::LoginQueueDone(r.read_i64()?))
            }
            PacketId::PLAYER_CONNECT => Ok(Self::PlayerConnect(PlayerConnectPacket::decode(
                envelope.payload(),
            )?)),
            PacketId::REQUEST_DATA => Ok(Self::RequestData(RequestDataPacket::decode(
                envelope.payload(),
            )?)),
            PacketId::TIME_SYNC => Ok(Self::TimeSync(TimeSyncPacket::decode(envelope.payload())?)),
            PacketId::ACCESS_DENIED => Ok(Self::AccessDenied(AccessDeniedPacket::decode(
                envelope.payload(),
            )?)),
            PacketId::SYNC_CLOCK => Ok(Self::SyncClock(SyncClockPacket::decode(
                envelope.payload(),
            )?)),
            PacketId::WORLD_MESSAGE => Ok(Self::WorldMessage(WorldMessagePacket::decode(
                envelope.payload(),
            )?)),
            PacketId::KICKED => Ok(Self::Kicked(KickedPacket::decode(envelope.payload())?)),
            PacketId::PING => Ok(Self::Ping(PingPacket::decode(envelope.payload())?)),
            other => Ok(Self::Unhandled {
                id: other,
                payload: envelope.payload().to_vec(),
            }),
        }
    }

    pub fn to_envelope(&self) -> Result<PacketEnvelope, ProtocolError> {
        match self {
            Self::Checksum(p) => p.to_envelope(),
            Self::Login(p) => Ok(PacketEnvelope::new(PacketId::LOGIN, p.encode()?)),
            Self::LoginQueueRequest(p) => Ok(PacketEnvelope::new(
                PacketId::LOGIN_QUEUE_REQUEST,
                p.encode(),
            )),
            Self::LoginQueueDone(ms) => {
                let mut w = ByteWriter::with_capacity(8);
                w.write_i64(*ms);
                Ok(PacketEnvelope::new(
                    PacketId::LOGIN_QUEUE_DONE,
                    w.into_vec(),
                ))
            }
            Self::PlayerConnect(p) => Ok(PacketEnvelope::new(PacketId::PLAYER_CONNECT, p.encode())),
            Self::RequestData(p) => p.to_envelope(),
            Self::TimeSync(p) => Ok(p.to_envelope()),
            Self::AccessDenied(p) => Ok(PacketEnvelope::new(PacketId::ACCESS_DENIED, p.encode()?)),
            Self::SyncClock(p) => Ok(p.to_envelope()),
            Self::WorldMessage(p) => Ok(PacketEnvelope::new(PacketId::WORLD_MESSAGE, p.encode()?)),
            Self::Kicked(p) => Ok(PacketEnvelope::new(PacketId::KICKED, p.encode()?)),
            Self::Ping(p) => p.to_envelope(),
            Self::Unhandled { id, payload } => Ok(PacketEnvelope::new(*id, payload.clone())),
        }
    }
}
