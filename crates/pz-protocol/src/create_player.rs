//! B42.22.2 character creation and the corresponding world-version 251 record.
use crate::{ByteReader, ByteWriter, PacketEnvelope, PacketId, ProtocolError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatePlayerRequest<'a> {
    slot: u8,
    region: String,
    descriptor_id: i32,
    name: (String, String),
    torso: String,
    gender: i32,
    profession: String,
    remaining: &'a [u8],
    descriptor: &'a [u8],
    visual: &'a [u8],
    traits: Vec<String>,
    voice_type: u8,
}

impl<'a> CreatePlayerRequest<'a> {
    pub fn decode(data: &'a [u8]) -> Result<Self, ProtocolError> {
        let mut r = ByteReader::new(data);
        let slot = r.read_u8()?;
        let region = r.read_utf()?;
        let descriptor_id = r.read_i32()?;
        let descriptor_start = data.len() - r.remaining();
        let name = (r.read_utf()?, r.read_utf()?);
        let torso = r.read_utf()?;
        let gender = r.read_i32()?;
        let profession = r.read_utf()?;
        let remaining = &data[data.len() - r.remaining()..];
        if slot > 3 || !matches!(gender, 0 | 1) {
            return Err(ProtocolError::InvalidFieldValue(
                "CreatePlayer request prefix",
            ));
        }
        match r.read_i32()? {
            0 => (),
            1 => {
                for _ in 0..bounded_count(r.read_i32()?, 127)? {
                    r.read_utf()?;
                }
            }
            _ => return Err(ProtocolError::InvalidFieldValue("descriptor extras")),
        }
        for _ in 0..bounded_count(r.read_i32()?, 127)? {
            r.read_utf()?;
            r.read_i32()?;
        }
        r.read_utf()?;
        if !r.read_f32()?.is_finite() {
            return Err(ProtocolError::InvalidFieldValue("voice pitch"));
        }
        let voice_type = bounded_count(r.read_i32()?, 127)? as u8;
        let descriptor = &data[descriptor_start..data.len() - r.remaining()];
        for _ in 0..bounded_count(i32::from(r.read_i16()?), 127)? {
            for _ in 0..3 {
                r.read_utf()?;
            }
            r.take(40)?;
        }
        let visual_start = data.len() - r.remaining();
        read_human_visual(&mut r)?;
        let visual = &data[visual_start..data.len() - r.remaining()];
        let traits = (0..bounded_count(i32::from(r.read_i16()?), 127)?)
            .map(|_| r.read_utf())
            .collect::<Result<Vec<_>, _>>()?;
        if r.remaining() != 0 {
            return Err(ProtocolError::InvalidFieldValue(
                "CreatePlayer trailing bytes",
            ));
        }
        Ok(Self {
            slot,
            region,
            descriptor_id,
            name,
            torso,
            gender,
            profession,
            remaining,
            descriptor,
            visual,
            traits,
            voice_type,
        })
    }

    #[must_use]
    pub fn slot(&self) -> u8 {
        self.slot
    }
    #[must_use]
    pub fn region(&self) -> &str {
        &self.region
    }
    #[must_use]
    pub fn descriptor_id(&self) -> i32 {
        self.descriptor_id
    }
    #[must_use]
    pub fn name(&self) -> (&str, &str) {
        (&self.name.0, &self.name.1)
    }
    #[must_use]
    pub fn torso(&self) -> &str {
        &self.torso
    }
    #[must_use]
    pub fn gender(&self) -> i32 {
        self.gender
    }
    #[must_use]
    pub fn profession(&self) -> &str {
        &self.profession
    }
    #[must_use]
    pub fn remaining(&self) -> &'a [u8] {
        self.remaining
    }

    /// Builds a fresh save record with server-owned identity and position. Only
    /// the descriptor customization, appearance, and chosen traits come from the request.
    pub fn spawn_reply(
        &self,
        descriptor_id: i32,
        position: [f32; 3],
        username: &str,
    ) -> Result<PacketEnvelope, ProtocolError> {
        let mut w = ByteWriter::with_capacity(2048);
        w.write_u8(self.slot);
        w.write_bytes(&[1, 1]); // Serialized IsoPlayer.
        w.write_f32(0.0); // X render offset.
        w.write_f32(0.0); // Y render offset.
        for coordinate in position {
            w.write_f32(coordinate);
        }
        w.write_i32(5); // South.
        w.write_bool(false); // Object table.
        w.write_bool(true); // Descriptor present.
        w.write_i32(descriptor_id);
        w.write_bytes(self.descriptor);
        w.write_bytes(self.visual);

        // shortcut: empty starting inventory, add item construction when starter gear is supported.
        w.write_utf("inventorymale")?;
        w.write_bool(false); // Explored.
        w.write_i16(0); // Item groups.
        w.write_bool(false); // Looted.
        w.write_i32(50);
        w.write_bool(false); // Asleep.
        w.write_f32(-1.0); // Force-wake time.
        write_fresh_health(&mut w);
        w.write_i32(self.traits.len() as i32);
        for id in &self.traits {
            w.write_utf(id)?;
        }
        w.write_f32(0.0); // Total XP.
        w.write_i32(0); // XP level.
        w.write_i32(0); // Previous XP level.
        w.write_i32(0); // Perk XP count.
        w.write_i32(2); // Perk levels.
        for perk in ["Fitness", "Strength"] {
            w.write_utf(perk)?;
            w.write_i32(5);
        }
        w.write_i32(0); // XP multipliers.
        for _ in 0..2 {
            w.write_i32(-1); // Empty hands in the character inventory.
        }
        w.write_bool(false); // On fire.
        w.write_bytes(&[0; 8 * 4]); // Medication effects and timers.
        w.write_i32(0); // Books.
        w.write_f32(0.0); // Infection reduction.
        w.write_i32(0); // Recipes.
        w.write_i32(0); // Last hour slept.
        w.write_f32(0.0); // Time since last smoke.
        w.write_f32(0.0); // Beard growth time.
        w.write_f32(0.0); // Hair growth time.
        w.write_bytes(&[0; 15]); // Character status and cheat flags.
        w.write_i32(0); // Literature.
        w.write_i32(0); // Print media.
        w.write_i64(0); // Last pet time.
        w.write_i32(0); // Enabled cheats.

        w.write_f64(0.0); // Hours survived.
        w.write_i32(0); // Zombie kills.
        w.write_u8(0); // Worn inventory references.
        w.write_i16(-1); // Left hand inventory reference.
        w.write_i16(-1); // Right hand inventory reference.
        w.write_i32(0); // Survivor kills.
        w.write_bytes(&[0; 4 * 4]); // Nutrition counters.
        w.write_f32(80.0); // Weight in kilograms.
        w.write_bool(false); // Chat muted.
        w.write_utf("")?; // Tag prefix.
        write_white_rgb(&mut w);
        w.write_utf(username)?;
        w.write_bytes(&[1, 0, 1, 0, 0]); // Show tag, faction PvP, auto-drink, extra flags, vehicle.
        w.write_i32(0); // Mechanics history.
        w.write_bytes(&[0; 5 * 4]); // Empty fitness collections.
        w.write_i16(0); // Books read.
        w.write_i16(0); // Known media lines.
        w.write_u8(self.voice_type);
        w.write_i32(0); // Crafting history.
        Ok(PacketEnvelope::new(PacketId::CREATE_PLAYER, w.into_vec()))
    }
}

fn bounded_count(value: i32, max: i32) -> Result<i32, ProtocolError> {
    if (0..=max).contains(&value) {
        Ok(value)
    } else {
        Err(ProtocolError::InvalidFieldValue(
            "character collection count",
        ))
    }
}

fn read_human_visual(r: &mut ByteReader<'_>) -> Result<(), ProtocolError> {
    let flags = r.read_u8()?;
    if flags & !0x7e != 0 {
        return Err(ProtocolError::InvalidFieldValue("human visual flags"));
    }
    r.take(3 * (1 + (flags & 0x0e).count_ones() as usize))?;
    for _ in 0..(flags & 0x70).count_ones() {
        r.read_utf()?;
    }
    read_visual_arrays(r, 3)?;
    for _ in 0..bounded_count(i32::from(r.read_u8()?), 127)? {
        let item = r.read_u8()?;
        if item & !0x1f != 0 {
            return Err(ProtocolError::InvalidFieldValue("body item visual flags"));
        }
        for _ in 0..3 {
            r.read_utf()?;
        }
        r.take(
            usize::from(item & 1) * 3
                + (item & 6).count_ones() as usize
                + usize::from(item & 8 != 0) * 4,
        )?;
        if item & 16 != 0 {
            r.read_utf()?;
        }
        read_visual_arrays(r, 6)?;
    }
    r.read_utf()?; // Unattached hair.
    let natural = r.read_u8()?;
    if natural & !6 != 0 {
        return Err(ProtocolError::InvalidFieldValue("natural hair flags"));
    }
    r.take(3 * natural.count_ones() as usize)?;
    Ok(())
}

fn read_visual_arrays(r: &mut ByteReader<'_>, arrays: usize) -> Result<(), ProtocolError> {
    for _ in 0..arrays {
        let len = r.read_u8()?;
        r.take(bounded_count(i32::from(len), 127)? as usize)?;
    }
    Ok(())
}

fn write_fresh_health(w: &mut ByteWriter) {
    // Endurance, morale, sanity and temperature start at their healthy defaults.
    for stat in [
        0., 0., 0., 1., 0., 0., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 37., 0., 0., 0.,
        0., 0.,
    ] {
        w.write_f32(stat);
    }
    for _ in 0..17 {
        w.write_bytes(&[0; 8]); // Injury and bandage flags.
        w.write_f32(100.0);
        w.write_bool(false); // Wound infection.
        w.write_bytes(&[0; 7 * 4]); // Injury timers, alcohol and pain.
        w.write_bytes(&[0, 1, 0]); // Glass, bandage XP eligible, stitched.
        w.write_f32(0.0); // Stitch time.
        w.write_bytes(&[1, 1]); // Stitch and splint XP eligibility.
        w.write_f32(0.0); // Fracture time.
        w.write_bytes(&[0, 0]); // Splint, embedded bullet.
        w.write_f32(0.0); // Burn time.
        w.write_bool(false); // Burn wash needed.
        w.write_f32(0.0); // Last burn wash.
        w.write_bytes(&[0; 2 * 2]); // Empty UTF splint and bandage names.
        w.write_bytes(&[0; 6 * 4]); // Cut, wetness, stiffness and herbal treatments.
    }
    w.write_f32(0.0); // Catch-a-cold progress.
    w.write_bool(false); // Has a cold.
    w.write_f32(0.0); // Cold strength.
    w.write_i32(-1); // No sneeze/cough scheduled.
    w.write_bool(false); // Reducing fake infection.
    w.write_bytes(&[0; 3 * 4]); // Health from food, pain and cold relief timers.
    w.write_f32(-1.0); // No infection timestamp.
    w.write_f32(-1.0); // No infection mortality duration.
    w.write_f32(0.0); // Cold damage stage.
    w.write_bool(false); // Keep the client's initialized thermoregulator.
}

fn write_white_rgb(w: &mut ByteWriter) {
    for _ in 0..3 {
        w.write_f32(1.0);
    }
}

/// Local-player `ConnectedPlayer` reply for slot zero on the non-Steam test world.
pub fn connected_player_reply(
    position: [f32; 3],
    username: &str,
) -> Result<PacketEnvelope, ProtocolError> {
    let mut w = ByteWriter::with_capacity(160);
    w.write_i16(-1); // Local-player sentinel.
    w.write_u8(0); // Local slot.
    w.write_i16(0); // Assigned online ID.
    w.write_f32(1.0); // Game time multiplier.
    w.write_i32(0); // Nights survived.
    w.write_i32(0); // Target zombies.
    w.write_f32(9.0); // Previous time of day.
    w.write_f32(9.0); // Time of day.
    w.write_i32(8); // Day, zero-based.
    w.write_i32(6); // Month, zero-based.
    w.write_i32(1993);
    w.write_bytes(&[0; 13]); // Legacy GameTime fields and absent Lua table.
    w.write_i32(1); // Server-assigned bare-hands item ID.
    for coordinate in position {
        w.write_f32(coordinate);
    }
    w.write_utf(username)?;
    w.write_bytes(&[1, 1]); // Safety enabled and last safety value.
    w.write_f32(0.0); // Safety cooldown.
    w.write_f32(0.0); // Safety toggle timer.
    w.write_utf("user")?;
    w.write_utf("")?;
    write_white_rgb(&mut w);
    w.write_f32(1.0); // Role alpha.
    w.write_i32(2000); // Ordinary user rank.
    w.write_bytes(&[1, 1, 1]); // One capability (LoginOnServer), read-only role.
    w.write_u8(0); // Extra info flags.
    w.write_utf("")?; // Tag prefix.
    write_white_rgb(&mut w);
    w.write_f64(0.0); // Hours survived.
    w.write_i32(0); // Zombie kills.
    w.write_utf(username)?;
    write_white_rgb(&mut w);
    w.write_bytes(&[1, 0, 1]); // Show tag, faction PvP, auto-drink.
    w.write_i32(0); // Attached items.
    w.write_i32(0); // Sneak.
    w.write_i32(5); // Strength.
    w.write_i32(5); // Fitness.
    Ok(PacketEnvelope::new(
        PacketId::CONNECTED_PLAYER,
        w.into_vec(),
    ))
}

#[derive(Debug)]
pub struct PlayerPosition {
    slot: i16,
    coordinates: [f32; 3],
    disconnected: bool,
}

impl PlayerPosition {
    pub fn decode(body: &[u8]) -> Result<Self, ProtocolError> {
        let mut r = ByteReader::new(body);
        let slot = r.read_i16()?;
        let prediction = r.read_u8()?;
        let coordinates = [r.read_f32()?, r.read_f32()?, r.read_f32()?];
        r.take(13)?; // Direction, move direction, speed, distance.
        if prediction == 2 {
            r.take(8)?; // Path destination.
        }
        r.read_i16()?; // State flags.
        let variables = r.read_u8()?;
        r.take(bounded_count(i32::from(variables), 2)? as usize * 5)?;
        let disconnected = r.read_bool()?;
        r.read_i16()?; // Hit vehicle.
        if r.remaining() != 0 || !coordinates.iter().all(|value| value.is_finite()) {
            return Err(ProtocolError::InvalidFieldValue("movement position"));
        }
        Ok(Self {
            slot,
            coordinates,
            disconnected,
        })
    }

    #[must_use]
    pub fn active_coordinates(&self, slot: i16) -> Option<[f32; 3]> {
        (self.slot == slot && !self.disconnected).then_some(self.coordinates)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn creates_fresh_record_from_valid_customization() {
        let mut b = ByteWriter::new();
        b.write_u8(0);
        b.write_utf("Muldraugh, KY").unwrap();
        b.write_i32(7);
        for field in ["Robin", "Aster", "Male"] {
            b.write_utf(field).unwrap();
        }
        b.write_i32(0);
        b.write_utf("base:unemployed").unwrap();
        let prefix = b.into_vec();
        assert!(CreatePlayerRequest::decode(&prefix).is_err());
        let mut suffix = ByteWriter::new();
        suffix.write_i32(0); // Descriptor extras.
        suffix.write_i32(0); // XP boosts.
        suffix.write_utf("VoiceMale").unwrap();
        suffix.write_f32(0.0);
        suffix.write_i32(0);
        suffix.write_i16(0); // Worn items.
        suffix.write_bytes(&[0; 11]); // Minimal valid human visual.
        suffix.write_i16(1);
        suffix.write_utf("base:brave").unwrap();
        let suffix = suffix.into_vec();
        let mut wire = [prefix, suffix.clone()].concat();
        let request = CreatePlayerRequest::decode(&wire).unwrap();
        assert_eq!(request.slot(), 0);
        assert_eq!(request.region(), "Muldraugh, KY");
        assert_eq!(request.descriptor_id(), 7);
        assert_eq!(request.name(), ("Robin", "Aster"));
        assert_eq!(request.torso(), "Male");
        assert_eq!(request.gender(), 0);
        assert_eq!(request.profession(), "base:unemployed");
        assert_eq!(request.remaining(), suffix);
        let reply = request
            .spawn_reply(1, [100.5, 200.5, 0.0], "player")
            .unwrap();
        assert_eq!(reply.id(), PacketId::CREATE_PLAYER);
        let mut player = ByteReader::new(reply.payload());
        assert_eq!(player.take(3).unwrap(), [0, 1, 1]);
        player.take(8).unwrap();
        assert_eq!(player.read_f32().unwrap().to_bits(), 100.5_f32.to_bits());
        assert_eq!(player.read_f32().unwrap().to_bits(), 200.5_f32.to_bits());
        player.take(10).unwrap();
        assert_eq!(player.read_i32().unwrap(), 1);
        assert_eq!(player.read_utf().unwrap(), "Robin");
        assert!(
            reply
                .payload()
                .windows(10)
                .any(|bytes| bytes == b"base:brave")
        );
        assert!(CreatePlayerRequest::decode(&wire[..wire.len() - 1]).is_err());
        wire.push(0);
        assert!(CreatePlayerRequest::decode(&wire).is_err());
    }
}
