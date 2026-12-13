use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, Read},
    path::Path,
};

use pz_protocol::{ChecksumPacket, PacketEnvelope, PacketId, REQUEST_DATA_MAX_SIZE, RequestId};

#[derive(Debug)]
pub(super) struct Bootstrap {
    terrain: super::terrain::Terrain,
    services: HashMap<PacketId, Vec<u8>>,
    spawn: Vec<PacketEnvelope>,
    blobs: HashMap<RequestId, Vec<u8>>,
    checksum: ChecksumPacket,
    spawn_position: Option<[f32; 3]>,
}

impl Bootstrap {
    pub(super) fn read(dir: &Path) -> io::Result<Self> {
        if fs::read_to_string(dir.join("version.txt"))?.trim() != pz_protocol::CLIENT_BUILD_VERSION
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "bootstrap build mismatch",
            ));
        }
        let mut paths = fs::read_dir(dir)?.collect::<Result<Vec<_>, _>>()?;
        paths.sort_by_key(fs::DirEntry::file_name);
        let mut spawn = Vec::new();
        for entry in paths {
            if entry.file_name().to_str().is_some_and(|n| {
                n.starts_with("spawn-")
                    && Path::new(n)
                        .extension()
                        .is_some_and(|s| s.eq_ignore_ascii_case("bin"))
            }) {
                spawn.push(PacketEnvelope::new(
                    PacketId::SPAWN_REGION,
                    read_bounded(&entry.path(), 64 * 1024)?,
                ));
            }
        }
        if !(1..=8).contains(&spawn.len()) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "expected 1–8 spawn regions",
            ));
        }
        let mut blobs = HashMap::new();
        for id in [
            RequestId::ConnectionDetails,
            RequestId::ZombieOutfitDescriptors,
            RequestId::PlayerZombieDescriptors,
            RequestId::RadioData,
            RequestId::WorldMap,
            RequestId::PlayerVisited,
        ] {
            let blob = read_bounded(
                &dir.join(format!("data-{}.bin", id as u8)),
                REQUEST_DATA_MAX_SIZE,
            )?;
            blobs.insert(id, blob);
        }
        let wire = read_bounded(&dir.join("checksums.bin"), 1024)?;
        let checksum = ChecksumPacket::decode_client_to_server(&wire).map_err(io::Error::other)?;
        if !matches!(checksum, ChecksumPacket::TotalRequest { .. }) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "expected total checksums",
            ));
        }
        Ok(Self {
            terrain: super::terrain::Terrain::read(&dir.join("chunks"), read_bounded)?,
            services: [PacketId::FISHING_DATA, PacketId::RADIO_SERVER_DATA]
                .into_iter()
                .filter_map(|id| {
                    let path = dir.join(format!("service-{}.bin", id.raw()));
                    path.exists().then_some((id, path))
                })
                .map(|(id, path)| Ok((id, read_bounded(&path, 64 * 1024)?)))
                .collect::<io::Result<_>>()?,
            spawn,
            blobs,
            checksum,
            spawn_position: None,
        })
    }

    pub(super) fn use_spawn_point(&mut self, coordinates: [i32; 3]) -> io::Result<()> {
        let point = format!("{},{},{}", coordinates[0], coordinates[1], coordinates[2]);
        let data = self
            .blobs
            .get_mut(&RequestId::ConnectionDetails)
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, "missing ConnectionDetails")
            })?;
        let value = find_spawn_setting(data)?;
        let mut wire = pz_protocol::ByteWriter::new();
        wire.write_utf(&point).map_err(io::Error::other)?;
        data.splice(value, wire.into_vec());
        #[allow(clippy::cast_precision_loss)]
        let [x, y, z] = coordinates.map(|coordinate| coordinate as f32);
        self.spawn_position = Some([x + 0.5, y + 0.5, z]);
        Ok(())
    }

    pub(super) fn spawn_position(&self) -> Option<[f32; 3]> {
        self.spawn_position
    }

    pub(super) fn spawn_regions(&self) -> Vec<PacketEnvelope> {
        self.spawn.clone()
    }

    pub(super) fn data(&self, id: RequestId) -> Option<Vec<u8>> {
        self.blobs.get(&id).cloned()
    }

    pub(super) fn use_save_map(&mut self, path: &Path) -> io::Result<()> {
        self.terrain.use_save_map(path)
    }

    pub(super) fn chunks(
        &self,
        request: &[u8],
    ) -> Result<(Vec<PacketEnvelope>, usize), pz_protocol::ProtocolError> {
        self.terrain.respond(request)
    }

    pub(super) fn service(&self, id: PacketId) -> Option<PacketEnvelope> {
        self.services
            .get(&id)
            .map(|body| PacketEnvelope::new(id, body.clone()))
    }

    pub(super) fn check(&self, actual: &ChecksumPacket) -> ChecksumPacket {
        let ChecksumPacket::TotalRequest { lua, script, anim } = &self.checksum else {
            return ChecksumPacket::Error("Missing expected checksums".to_owned());
        };
        let ChecksumPacket::TotalRequest {
            lua: a,
            script: b,
            anim: c,
        } = actual
        else {
            return ChecksumPacket::Error("Expected total checksums".to_owned());
        };
        ChecksumPacket::TotalReply {
            ok_lua: lua == a,
            ok_script: script == b,
            ok_anim: anim == c,
        }
    }
}

fn find_spawn_setting(data: &[u8]) -> io::Result<std::ops::Range<usize>> {
    // The 42.22.2 recorded server options encode the UTF key and UTF value consecutively.
    let key = b"\x00\x0aSpawnPoint";
    let mut indices = data
        .windows(key.len())
        .enumerate()
        .filter_map(|(start, bytes)| (bytes == key).then_some(start + key.len()));
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "missing or ambiguous SpawnPoint setting",
        )
    };
    let start = indices.next().ok_or_else(invalid)?;
    if indices.next().is_some() {
        return Err(invalid());
    }
    let mut input = pz_protocol::ByteReader::new(&data[start..]);
    let old = input.read_utf().map_err(io::Error::other)?;
    let mut point = old.split(',');
    if !point.by_ref().take(3).all(|v| v.parse::<i32>().is_ok()) || old.split(',').count() != 3 {
        return Err(invalid());
    }
    Ok(start..data.len() - input.remaining())
}

fn read_bounded(path: &Path, max: usize) -> io::Result<Vec<u8>> {
    let mut file = File::open(path)?.take(max as u64 + 1);
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)?;
    if buf.len() > max {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("oversized bootstrap file: {}", path.display()),
        ));
    }
    Ok(buf)
}

#[cfg(test)]
impl Bootstrap {
    pub(super) fn sample() -> Self {
        Self {
            terrain: super::terrain::Terrain::default(),
            services: HashMap::new(),
            spawn: vec![PacketEnvelope::new(PacketId::SPAWN_REGION, vec![4, 2])],
            blobs: HashMap::from([
                (RequestId::ConnectionDetails, vec![1, 2, 3]),
                (RequestId::WorldMap, vec![5]),
            ]),
            checksum: ChecksumPacket::TotalRequest {
                lua: "base".into(),
                script: "script".into(),
                anim: "animation".into(),
            },
            spawn_position: Some([100.5, 200.5, 0.0]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_only_the_spawn_setting_utf_value() {
        let mut boot = Bootstrap::sample();
        boot.blobs.insert(
            RequestId::ConnectionDetails,
            b"\x08\x00\x0aSpawnPoint\x00\x050,0,0\x05".to_vec(),
        );
        boot.use_spawn_point([10, 30, 0]).unwrap();
        assert_eq!(
            boot.data(RequestId::ConnectionDetails).unwrap(),
            b"\x08\x00\x0aSpawnPoint\x00\x0710,30,0\x05"
        );
        assert!(find_spawn_setting(b"\x00\x0aSpawnPoint\x00\x01x").is_err());
    }

    #[test]
    fn only_matching_client_checksums_are_accepted() {
        let boot = Bootstrap::sample();
        let changed = ChecksumPacket::TotalRequest {
            lua: "changed".into(),
            script: "script".into(),
            anim: "animation".into(),
        };
        assert_eq!(
            boot.check(&changed),
            ChecksumPacket::TotalReply {
                ok_lua: false,
                ok_script: true,
                ok_anim: true
            },
        );
    }
}
