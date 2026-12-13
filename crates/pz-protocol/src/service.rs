use crate::{ByteReader, ByteWriter, PacketEnvelope, PacketId, ProtocolError};

/// Subtype 0 climate snapshot for the fixed-spawn world's clear morning.
#[must_use]
pub fn initial_daylight_climate() -> PacketEnvelope {
    let mut body = ByteWriter::with_capacity(149);
    body.write_u8(0); // Climate variable update.
    for value in [
        0.04, // Desaturation.
        0.35, // Global light intensity.
        0.0,  // Night strength.
        0.0,  // Precipitation intensity.
        12.0, // Temperature in Celsius.
        0.0,  // Fog intensity.
        0.2,  // Wind intensity.
        0.0,  // Wind angle intensity.
        0.25, // Cloud intensity.
        0.85, // Ambient.
        42.0, // View distance, within the client's default limit.
        0.85, // Daylight strength.
        0.55, // Humidity.
    ] {
        body.write_f32(value);
    }
    for rgba in [
        [0.58, 0.08, 0.14, 0.20], // Interior global light.
        [0.40, 0.44, 0.49, 0.56], // Exterior global light.
        [0.90, 0.90, 0.95, 1.0],  // Interior fog.
        [0.90, 0.90, 0.95, 1.0],  // Exterior fog.
    ] {
        for value in rgba {
            body.write_f32(value);
        }
    }
    body.write_bool(false); // Precipitation is snow.
    for value in [0.0, 0.0, 0.0, 0.0, 0.0, 0.2] {
        body.write_f32(value); // Air masses, snow fraction/strength, and wind power.
    }
    body.write_bool(false); // Daily fog.
    body.write_f32(0.0); // Daily fog strength.
    body.write_bool(false); // Winter sprites.
    body.write_bool(false); // Inactive weather period.
    PacketEnvelope::new(PacketId::CLIMATE_MANAGER_PACKET, body.into_vec())
}

/// Creates the main chat tab and its stock channels before the local player enters.
pub fn local_chat_initialization() -> Result<Vec<PacketEnvelope>, ProtocolError> {
    let mut tab = ByteWriter::new();
    tab.write_i16(1); // Tab count.
    tab.write_i16(0); // Main tab.
    tab.write_utf("UI_chat_main_tab_title_id")?;
    let mut replies = vec![PacketEnvelope::new(
        PacketId::INIT_PLAYER_CHAT,
        tab.into_vec(),
    )];
    // General, radio, say, server, and shout. The client supplies their default settings.
    for (id, kind) in [0, 6, 2, 8, 3].into_iter().enumerate() {
        let mut channel = ByteWriter::with_capacity(11);
        channel.write_i32(kind);
        channel.write_i16(0); // Main tab.
        channel.write_i32(id as i32);
        channel.write_bool(false); // No custom settings.
        replies.push(PacketEnvelope::new(
            PacketId::PLAYER_JOIN_CHAT,
            channel.into_vec(),
        ));
    }
    replies.push(PacketEnvelope::new(
        PacketId::PLAYER_CONNECTED_TO_CHAT,
        Vec::new(),
    ));
    Ok(replies)
}

/// Ends a pending local action without applying any of its world effects.
pub fn reject_unsupported_timed_action(
    body: &[u8],
    local_slot: i16,
    online_id: i16,
) -> Result<Option<PacketEnvelope>, ProtocolError> {
    const REJECT: u8 = 0;
    const REQUEST: u8 = 1;
    let mut request = ByteReader::new(body);
    let transaction = request.read_u8()?;
    if request.read_u8()? != REQUEST || request.read_i16()? != local_slot {
        return Ok(None);
    }
    request.read_utf()?; // Action type.
    request.read_utf()?; // Constructor name.
    request.read_i32()?; // Argument-table count. Unsupported actions never run.
    let mut reply = ByteWriter::with_capacity(4);
    reply.write_u8(transaction);
    reply.write_u8(REJECT);
    reply.write_i16(online_id);
    Ok(Some(PacketEnvelope::new(
        PacketId::NET_TIMED_ACTION,
        reply.into_vec(),
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_climate_has_the_b42_clear_morning_layout() {
        let packet = initial_daylight_climate();
        let body = packet.payload();
        assert_eq!(packet.id().raw(), 191);
        assert_eq!(body.len(), 149);
        assert_eq!(body[0], 0);
        assert_eq!(body[5..9], 0.35_f32.to_be_bytes()); // Global light intensity.
        assert_eq!(body[9..17], [0; 8]); // Night and precipitation.
        assert_eq!(body[37..41], 0.85_f32.to_be_bytes()); // Ambient.
        assert_eq!(body[41..45], 42.0_f32.to_be_bytes()); // View distance.
        assert_eq!(body[45..49], 0.85_f32.to_be_bytes()); // Daylight.
        assert_eq!(body[65..69], 0.20_f32.to_be_bytes()); // Interior light alpha.
        assert_eq!(body[81..85], 0.56_f32.to_be_bytes()); // Exterior light alpha.
        assert_eq!(body[117..138], [0; 21]); // Snow flag, air masses and snow fields.
        assert_eq!(body[138..142], 0.2_f32.to_be_bytes()); // Wind power.
        assert_eq!(body[142..149], [0; 7]); // Fog, winter sprites, inactive weather.
    }

    #[test]
    fn rejects_a_local_door_request_with_the_same_transaction() {
        let mut door = ByteWriter::new();
        door.write_bytes(&[7, 1, 0, 0]); // Transaction 7, request, slot 0.
        door.write_utf("ISOpenCloseDoor").unwrap();
        door.write_utf("").unwrap();
        door.write_i32(0);
        let door = door.into_vec();
        let reply = reject_unsupported_timed_action(&door, 0, 24)
            .unwrap()
            .unwrap();
        assert_eq!(reply.id(), PacketId::NET_TIMED_ACTION);
        assert_eq!(reply.payload(), [7, 0, 0, 24]);
        assert_eq!(reject_unsupported_timed_action(&door, 1, 24).unwrap(), None);
        assert_eq!(
            reject_unsupported_timed_action(reply.payload(), 0, 24).unwrap(),
            None
        );
        assert!(reject_unsupported_timed_action(&door[..6], 0, 24).is_err());
    }
}

/// Verified Build 42.22 `ChecksumPacket` (`PacketType::Checksum`, ID `0`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChecksumPacket {
    TotalRequest {
        lua: String,
        script: String,
        anim: String,
    },
    TotalReply {
        ok_lua: bool,
        ok_script: bool,
        ok_anim: bool,
    },
    GroupReply {
        group_index: i16,
        matched: bool,
    },
    FileMismatch {
        group_index: i16,
        rel_path: String,
        reason: u8,
    },
    Error(String),
}

impl ChecksumPacket {
    pub fn decode_client_to_server(bytes: &[u8]) -> Result<Self, ProtocolError> {
        let mut r = ByteReader::new(bytes);
        match r.read_i16()? {
            1 => Ok(Self::TotalRequest {
                lua: r.read_utf()?,
                script: r.read_utf()?,
                anim: r.read_utf()?,
            }),
            4 => Ok(Self::Error(r.read_utf()?)),
            other => Err(ProtocolError::InvalidEnumValue(
                "ChecksumPacket(C->S)",
                other as u8,
            )),
        }
    }

    pub fn decode_server_to_client(bytes: &[u8]) -> Result<Self, ProtocolError> {
        let mut r = ByteReader::new(bytes);
        match r.read_i16()? {
            1 => Ok(Self::TotalReply {
                ok_lua: r.read_bool()?,
                ok_script: r.read_bool()?,
                ok_anim: r.read_bool()?,
            }),
            2 => Ok(Self::GroupReply {
                group_index: r.read_i16()?,
                matched: r.read_bool()?,
            }),
            3 => Ok(Self::FileMismatch {
                group_index: r.read_i16()?,
                rel_path: r.read_utf()?,
                reason: r.read_u8()?,
            }),
            4 => Ok(Self::Error(r.read_utf()?)),
            other => Err(ProtocolError::InvalidEnumValue(
                "ChecksumPacket(S->C)",
                other as u8,
            )),
        }
    }

    pub fn encode(&self) -> Result<Vec<u8>, ProtocolError> {
        let mut w = ByteWriter::new();
        match self {
            Self::TotalRequest { lua, script, anim } => {
                w.write_i16(1);
                w.write_utf(lua)?;
                w.write_utf(script)?;
                w.write_utf(anim)?;
            }
            Self::TotalReply {
                ok_lua,
                ok_script,
                ok_anim,
            } => {
                w.write_i16(1);
                w.write_bool(*ok_lua);
                w.write_bool(*ok_script);
                w.write_bool(*ok_anim);
            }
            Self::GroupReply {
                group_index,
                matched,
            } => {
                w.write_i16(2);
                w.write_i16(*group_index);
                w.write_bool(*matched);
            }
            Self::FileMismatch {
                group_index,
                rel_path,
                reason,
            } => {
                w.write_i16(3);
                w.write_i16(*group_index);
                w.write_utf(rel_path)?;
                w.write_u8(*reason);
            }
            Self::Error(msg) => {
                w.write_i16(4);
                w.write_utf(msg)?;
            }
        }
        Ok(w.into_vec())
    }

    pub fn to_envelope(&self) -> Result<PacketEnvelope, ProtocolError> {
        Ok(PacketEnvelope::new(PacketId::CHECKSUM, self.encode()?))
    }
}

/// Verified Build 42.22 `PacketType::Ping` (ID `116`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PingPacket {
    Request {
        ip: String,
    },
    Reply {
        ip: String,
        current_players: i32,
        max_players: i32,
    },
}

impl PingPacket {
    pub fn decode(bytes: &[u8]) -> Result<Self, ProtocolError> {
        let mut r = ByteReader::new(bytes);
        let ip = r.read_utf()?;
        if r.remaining() >= 8 {
            let current_players = r.read_i32()?;
            let max_players = r.read_i32()?;
            Ok(Self::Reply {
                ip,
                current_players,
                max_players,
            })
        } else {
            Ok(Self::Request { ip })
        }
    }

    pub fn encode(&self) -> Result<Vec<u8>, ProtocolError> {
        let mut w = ByteWriter::new();
        match self {
            Self::Request { ip } => w.write_utf(ip)?,
            Self::Reply {
                ip,
                current_players,
                max_players,
            } => {
                w.write_utf(ip)?;
                w.write_i32(*current_players);
                w.write_i32(*max_players);
            }
        }
        Ok(w.into_vec())
    }

    pub fn to_envelope(&self) -> Result<PacketEnvelope, ProtocolError> {
        Ok(PacketEnvelope::new(PacketId::PING, self.encode()?))
    }
}

/// Verified Build 42.22 `TimeSyncPacket` (`PacketType::TimeSync`, ID `100`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeSyncPacket {
    client_time: i64,
    server_time: i64,
}

impl TimeSyncPacket {
    #[must_use]
    pub fn new(client_time: i64, server_time: i64) -> Self {
        Self {
            client_time,
            server_time,
        }
    }

    #[must_use]
    pub fn client_time(self) -> i64 {
        self.client_time
    }

    #[must_use]
    pub fn server_time(self) -> i64 {
        self.server_time
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, ProtocolError> {
        let mut r = ByteReader::new(bytes);
        Ok(Self {
            client_time: r.read_i64()?,
            server_time: r.read_i64()?,
        })
    }

    #[must_use]
    pub fn encode(self) -> Vec<u8> {
        let mut w = ByteWriter::with_capacity(16);
        w.write_i64(self.client_time);
        w.write_i64(self.server_time);
        w.into_vec()
    }

    #[must_use]
    pub fn to_envelope(self) -> PacketEnvelope {
        PacketEnvelope::new(PacketId::TIME_SYNC, self.encode())
    }
}

/// Verified Build 42.22 `SyncClockPacket` (`PacketType::SyncClock`, ID `106`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SyncClockPacket {
    fast_forward: bool,
    time_of_day: f32,
    nights_survived: i32,
}

impl SyncClockPacket {
    #[must_use]
    pub fn new(fast_forward: bool, time_of_day: f32, nights_survived: i32) -> Self {
        Self {
            fast_forward,
            time_of_day,
            nights_survived,
        }
    }

    #[must_use]
    pub fn fast_forward(self) -> bool {
        self.fast_forward
    }

    #[must_use]
    pub fn time_of_day(self) -> f32 {
        self.time_of_day
    }

    #[must_use]
    pub fn nights_survived(self) -> i32 {
        self.nights_survived
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, ProtocolError> {
        let mut r = ByteReader::new(bytes);
        Ok(Self {
            fast_forward: r.read_bool()?,
            time_of_day: r.read_f32()?,
            nights_survived: r.read_i32()?,
        })
    }

    #[must_use]
    pub fn encode(self) -> Vec<u8> {
        let mut w = ByteWriter::with_capacity(9);
        w.write_bool(self.fast_forward);
        w.write_f32(self.time_of_day);
        w.write_i32(self.nights_survived);
        w.into_vec()
    }

    #[must_use]
    pub fn to_envelope(self) -> PacketEnvelope {
        PacketEnvelope::new(PacketId::SYNC_CLOCK, self.encode())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldMessagePacket {
    username: String,
    message: String,
}

impl WorldMessagePacket {
    #[must_use]
    pub fn new(username: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            username: username.into(),
            message: message.into(),
        }
    }

    #[must_use]
    pub fn username(&self) -> &str {
        &self.username
    }

    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, ProtocolError> {
        let mut r = ByteReader::new(bytes);
        Ok(Self {
            username: r.read_utf()?,
            message: r.read_utf()?,
        })
    }

    pub fn encode(&self) -> Result<Vec<u8>, ProtocolError> {
        let mut w = ByteWriter::new();
        w.write_utf(&self.username)?;
        w.write_utf(&self.message)?;
        Ok(w.into_vec())
    }
}
