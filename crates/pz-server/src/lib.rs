mod bootstrap;
mod reliability;
mod terrain;

use std::collections::HashMap;
use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use pz_protocol::{
    AccessDeniedPacket, CLIENT_BUILD_VERSION, ChecksumPacket, HandshakePacket, PROTOCOL_VERSION,
    PacketEnvelope, PingPacket, QueuePacket, RequestDataPacket, RequestDataSender, SyncClockPacket,
    TimeSyncPacket,
};
use pz_raknet::{
    AckRange, ConnectedMessage, ConnectionRequestAccepted, Datagram, FrameSet, MAX_MTU, MIN_MTU,
    OpenConnectionReply1, OpenConnectionReply2, SplitAssembler, UnconnectedPong,
};

use bootstrap::Bootstrap;
use pz_protocol::{
    CreatePlayerRequest, PacketId, PlayerConnectPacket, PlayerPosition, RequestId,
    connected_player_reply, initial_daylight_climate, local_chat_initialization,
    reject_unsupported_timed_action,
};
use reliability::ReliabilityWindow;

const SESSION_IDLE: Duration = Duration::from_secs(90);
const CLOCK_SYNC_INTERVAL: Duration = Duration::from_secs(10);
const START_HOUR: f64 = 9.0;
const SECONDS_PER_GAME_HOUR: f64 = 225.0;

fn game_clock(elapsed: Duration) -> SyncClockPacket {
    let hours = START_HOUR + elapsed.as_secs_f64() / SECONDS_PER_GAME_HOUR;
    // Rounding the wire float just before midnight must still leave it below 24.
    let last_hour = f32::from_bits(24.0_f32.to_bits() - 1);
    let time_of_day = ((hours % 24.0) as f32).min(last_hour);
    SyncClockPacket::new(false, time_of_day, (hours / 24.0) as i32)
}

#[derive(Debug, Clone)]
pub struct ServerConfig {
    bind_addr: SocketAddr,
    server_name: String,
    expected_client_version: String,
    max_players: u16,
    server_guid: u64,
    bootstrap: Option<Arc<Bootstrap>>,
    quiet: bool,
}

impl ServerConfig {
    #[must_use]
    pub fn new(bind_addr: SocketAddr, server_name: impl Into<String>, max_players: u16) -> Self {
        Self {
            bind_addr,
            server_name: server_name.into(),
            expected_client_version: CLIENT_BUILD_VERSION.to_owned(),
            max_players,
            server_guid: 0x505A_5255_5354_4234, // "PZRUSTB4"
            quiet: false,
            bootstrap: None,
        }
    }

    /// Use a 42.22.2 fixture generated from an owned local reference server.
    pub fn with_bootstrap(mut self, directory: &Path) -> io::Result<Self> {
        if !self.bind_addr.ip().is_loopback() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "bootstrap requires a loopback bind address",
            ));
        }
        self.bootstrap = Some(Arc::new(Bootstrap::read(directory)?));
        Ok(self)
    }

    /// Optionally read vanilla save chunks from a pre-existing local map folder.
    pub fn with_save_map(mut self, directory: &Path) -> io::Result<Self> {
        let boot = self
            .bootstrap
            .as_mut()
            .and_then(Arc::get_mut)
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "set bootstrap before the save map",
                )
            })?;
        boot.use_save_map(directory)?;
        Ok(self)
    }

    /// Override the fixed spawn point in the local test bootstrap.
    pub fn with_spawn_point(mut self, coordinates: [i32; 3]) -> io::Result<Self> {
        let boot = self
            .bootstrap
            .as_mut()
            .and_then(Arc::get_mut)
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "set bootstrap before the spawn point",
                )
            })?;
        boot.use_spawn_point(coordinates)?;
        Ok(self)
    }

    #[must_use]
    pub fn with_quiet(mut self, quiet: bool) -> Self {
        self.quiet = quiet;
        self
    }

    #[must_use]
    pub fn bind_addr(&self) -> SocketAddr {
        self.bind_addr
    }

    #[must_use]
    pub fn server_name(&self) -> &str {
        &self.server_name
    }

    #[must_use]
    pub fn max_players(&self) -> u16 {
        self.max_players
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    OfflineHandshake,
    Connected,
    LoggedIn,
    Loading,
    PlayerCreated,
    AwaitingPlayerConnect,
    Ready,
}

struct DispatchContext<'a> {
    peer: SocketAddr,
    started_at: Instant,
    player_count: i32,
    max_players: i32,
    expected_version: &'a str,
    bootstrap: Option<&'a Bootstrap>,
    quiet: bool,
}

#[derive(Debug)]
struct Session {
    slot_index: u16,
    mtu_size: u16,
    state: SessionState,
    reliability: ReliabilityWindow,
    last_seen: Instant,
    closed: bool,
    authenticated_user: Option<String>,
    assembler: SplitAssembler,
    active_transfer: Option<RequestDataSender>,
    player_position: Option<[f32; 3]>,
    next_clock_sync: Option<Instant>,
}

impl Session {
    fn new(slot_index: u16, mtu_size: u16) -> Self {
        Self {
            slot_index,
            mtu_size,
            state: SessionState::OfflineHandshake,
            reliability: ReliabilityWindow::default(),
            last_seen: Instant::now(),
            closed: false,
            authenticated_user: None,
            assembler: SplitAssembler::new(),
            active_transfer: None,
            player_position: None,
            next_clock_sync: None,
        }
    }

    fn state(&self) -> SessionState {
        self.state
    }

    fn expired(&self, now: Instant) -> bool {
        now.duration_since(self.last_seen) >= SESSION_IDLE
    }

    fn acknowledge(&mut self, ranges: &[AckRange]) {
        self.reliability.ack(ranges);
    }

    fn retry(&mut self, now: Instant, missing: Option<&[AckRange]>) -> Vec<Vec<u8>> {
        match missing {
            Some(ranges) => self.reliability.nack(ranges, now),
            None => self.reliability.retry_timeouts(now),
        }
    }

    fn sync_clock(
        &mut self,
        now: Instant,
        clock_started_at: &mut Option<Instant>,
    ) -> io::Result<Vec<Vec<u8>>> {
        let due = match self.state {
            SessionState::Ready => Some(self.next_clock_sync.unwrap_or(now)),
            SessionState::Loading
            | SessionState::PlayerCreated
            | SessionState::AwaitingPlayerConnect => self.next_clock_sync,
            _ => None,
        };
        if due.is_none_or(|due| now < due) {
            return Ok(Vec::new());
        }
        let started_at = *clock_started_at.get_or_insert(now);
        let payload = game_clock(now.duration_since(started_at))
            .to_envelope()
            .encode();
        let wires = self
            .reliability
            .send(payload, self.mtu_size, now)
            .map_err(io::Error::other)?;
        if !wires.is_empty() {
            self.next_clock_sync = Some(now + CLOCK_SYNC_INTERVAL);
        }
        Ok(wires)
    }

    fn process_frameset(&mut self, set: &FrameSet, ctx: &DispatchContext<'_>) -> Vec<Vec<u8>> {
        let now = Instant::now();
        self.last_seen = now;
        if !self.reliability.first_receipt(set.sequence()) {
            return Vec::new();
        }
        let mut outbound = Vec::new();
        for frame in set.frames() {
            let Ok(Some(payload)) = self.assembler.push(frame) else {
                continue;
            };
            let Ok(message) = ConnectedMessage::decode(&payload) else {
                continue;
            };
            for reply_payload in self.handle_connected_message(message, ctx) {
                if let Ok(wires) = self.reliability.send(reply_payload, self.mtu_size, now) {
                    outbound.extend(wires);
                }
            }
        }
        outbound
    }

    fn handle_connected_message(
        &mut self,
        message: ConnectedMessage,
        ctx: &DispatchContext<'_>,
    ) -> Vec<Vec<u8>> {
        match message {
            ConnectedMessage::ConnectedPing(client_ts) => {
                let server_ts = i64::try_from(ctx.started_at.elapsed().as_millis()).unwrap_or(0);
                vec![
                    ConnectedMessage::ConnectedPong {
                        ping_time: client_ts,
                        pong_time: server_ts,
                    }
                    .encode(),
                ]
            }
            ConnectedMessage::ConnectionRequest(req) => {
                let now_ms = i64::try_from(ctx.started_at.elapsed().as_millis()).unwrap_or(0);
                let accepted = ConnectionRequestAccepted::new(
                    ctx.peer,
                    self.slot_index,
                    req.request_time(),
                    now_ms,
                );
                self.state = SessionState::Connected;
                if !ctx.quiet {
                    println!(
                        "[server] accepted RakNet connection from {} (slot={})",
                        ctx.peer, self.slot_index
                    );
                }
                vec![ConnectedMessage::ConnectionRequestAccepted(accepted).encode()]
            }
            ConnectedMessage::NewIncomingConnection(_) => {
                self.state = SessionState::Connected;
                Vec::new()
            }
            ConnectedMessage::UserPayload(raw) => {
                let Ok(envelope) = PacketEnvelope::decode(&raw) else {
                    return Vec::new();
                };
                self.dispatch_pz_packet(&envelope, ctx)
                    .into_iter()
                    .map(|env| env.encode())
                    .collect()
            }
            ConnectedMessage::ConnectedPong { .. }
            | ConnectedMessage::ConnectionRequestAccepted(_)
            | ConnectedMessage::Other { .. } => Vec::new(),
            ConnectedMessage::DisconnectionNotification => {
                self.closed = true;
                Vec::new()
            }
        }
    }

    fn dispatch_pz_packet(
        &mut self,
        envelope: &PacketEnvelope,
        ctx: &DispatchContext<'_>,
    ) -> Vec<PacketEnvelope> {
        if let Some(replies) = self.player_reply(envelope, ctx) {
            return replies;
        }
        let packet = HandshakePacket::decode(envelope, false);
        if let Some(replies) = self.bootstrap_reply(ctx.bootstrap, &packet, envelope) {
            return replies;
        }
        match packet {
            Ok(HandshakePacket::Ping(PingPacket::Request { ip })) => {
                let reply = PingPacket::Reply {
                    ip,
                    current_players: ctx.player_count,
                    max_players: ctx.max_players,
                };
                reply.to_envelope().into_iter().collect()
            }
            Ok(HandshakePacket::Login(login)) => self.handle_login(&login, ctx),
            Ok(HandshakePacket::LoginQueueRequest(_)) if self.state == SessionState::LoggedIn => {
                self.state = SessionState::Loading;
                HandshakePacket::LoginQueueRequest(QueuePacket::ConnectionImmediate)
                    .to_envelope()
                    .into_iter()
                    .collect()
            }
            Ok(HandshakePacket::Checksum(ChecksumPacket::TotalRequest { .. })) => {
                let ok = ChecksumPacket::TotalReply {
                    ok_lua: true,
                    ok_script: true,
                    ok_anim: true,
                };
                ok.to_envelope().into_iter().collect()
            }
            Ok(HandshakePacket::TimeSync(req)) => {
                let now_ns = i64::try_from(ctx.started_at.elapsed().as_nanos()).unwrap_or(0);
                vec![TimeSyncPacket::new(req.client_time(), now_ns).to_envelope()]
            }
            Ok(HandshakePacket::RequestData(RequestDataPacket::PartDataAck(id))) => {
                let mut out = Vec::new();
                if let Some(sender) = &mut self.active_transfer
                    && sender.id() == id
                {
                    for pkt in sender.next_window() {
                        if let Ok(env) = pkt.to_envelope() {
                            out.push(env);
                        }
                    }
                    if sender.is_finished() {
                        self.active_transfer = None;
                    }
                }
                out
            }
            Ok(HandshakePacket::WorldMessage(msg)) => {
                if !ctx.quiet {
                    println!("[chat] {}: {}", msg.username(), msg.message());
                }
                Vec::new()
            }
            Ok(HandshakePacket::Unhandled { id, .. }) => {
                if !ctx.quiet {
                    let user = self.authenticated_user.as_deref().unwrap_or("unauth");
                    println!("[server] unhandled packet {id} from {} ({user})", ctx.peer);
                }
                Vec::new()
            }
            Ok(
                HandshakePacket::Checksum(_)
                | HandshakePacket::LoginQueueDone(_)
                | HandshakePacket::LoginQueueRequest(_)
                | HandshakePacket::PlayerConnect(_)
                | HandshakePacket::RequestData(_)
                | HandshakePacket::AccessDenied(_)
                | HandshakePacket::SyncClock(_)
                | HandshakePacket::Kicked(_)
                | HandshakePacket::Ping(_),
            )
            | Err(_) => Vec::new(),
        }
    }

    fn player_reply(
        &mut self,
        envelope: &PacketEnvelope,
        ctx: &DispatchContext<'_>,
    ) -> Option<Vec<PacketEnvelope>> {
        let bootstrap = ctx.bootstrap?;
        let username = self.authenticated_user.as_deref()?;
        let body = envelope.payload();
        match envelope.id() {
            PacketId::CREATE_PLAYER => {
                if self.state != SessionState::Loading {
                    return Some(Vec::new());
                }
                let result = CreatePlayerRequest::decode(body).and_then(|request| {
                    if request.slot() != 0 {
                        return Err(pz_protocol::ProtocolError::InvalidFieldValue("local slot"));
                    }
                    let position = bootstrap.spawn_position().ok_or(
                        pz_protocol::ProtocolError::InvalidFieldValue("missing --spawn-point"),
                    )?;
                    let reply = request.spawn_reply(1, position, username)?;
                    Ok((position, reply))
                });
                let (position, reply) = match result {
                    Ok(spawn) => spawn,
                    Err(error) => {
                        eprintln!("[server] CreatePlayer rejected: {error}");
                        let reason = "Native test server could not create the player.";
                        return Some(
                            HandshakePacket::Kicked(pz_protocol::KickedPacket::new(reason, reason))
                                .to_envelope()
                                .into_iter()
                                .collect(),
                        );
                    }
                };
                self.player_position = Some(position);
                self.state = SessionState::PlayerCreated;
                if !ctx.quiet {
                    println!("[server] CreatePlayer: slot 0, spawn {position:?}");
                }
                Some(vec![reply])
            }
            PacketId::LOGIN_QUEUE_DONE => {
                if self.state == SessionState::PlayerCreated && body.len() == 8 {
                    self.state = SessionState::AwaitingPlayerConnect;
                } else if self.state != SessionState::AwaitingPlayerConnect || body.len() != 8 {
                    return Some(Vec::new());
                }
                if !ctx.quiet {
                    println!("[server] LoginQueueDone: awaiting PlayerConnect");
                }
                Some(
                    HandshakePacket::LoginQueueDone(0)
                        .to_envelope()
                        .into_iter()
                        .collect(),
                )
            }
            PacketId::PLAYER_CONNECT => {
                if self.state != SessionState::AwaitingPlayerConnect || body.len() != 3 {
                    return Some(Vec::new());
                }
                let connect = PlayerConnectPacket::decode(body).ok()?;
                if connect.index() != 0 || connect.range() == 0 {
                    return Some(Vec::new());
                }
                let position = self.player_position?;
                let reply = connected_player_reply(position, username).ok()?;
                let mut replies = local_chat_initialization().ok()?;
                replies.push(reply);
                replies.push(PacketEnvelope::new(PacketId::META_DATA, vec![0; 16]));
                replies.push(initial_daylight_climate());
                self.state = SessionState::Ready;
                if !ctx.quiet {
                    println!("[server] PlayerConnect: sent ConnectedPlayer for slot 0");
                }
                Some(replies)
            }
            PacketId::PLAYER_UPDATE_RELIABLE | PacketId::PLAYER_UPDATE_UNRELIABLE => {
                if self.state == SessionState::Ready
                    && let Ok(update) = PlayerPosition::decode(body)
                    && let Some(position) = update.active_coordinates(0)
                    && let Some(previous) = self.player_position.replace(position)
                    && !ctx.quiet
                    && position.map(f32::floor).map(f32::to_bits)
                        != previous.map(f32::floor).map(f32::to_bits)
                {
                    println!("[server] PlayerUpdate: slot 0 moved to {position:?}");
                }
                Some(Vec::new())
            }
            PacketId::NET_TIMED_ACTION if self.state == SessionState::Ready => {
                let reply = reject_unsupported_timed_action(body, 0, 0).ok().flatten();
                if reply.is_some() && !ctx.quiet {
                    println!("[server] NetTimedAction: rejected unsupported action for slot 0");
                }
                Some(reply.into_iter().collect())
            }
            _ => None,
        }
    }

    fn bootstrap_reply(
        &mut self,
        bootstrap: Option<&Bootstrap>,
        packet: &Result<HandshakePacket, pz_protocol::ProtocolError>,
        envelope: &PacketEnvelope,
    ) -> Option<Vec<PacketEnvelope>> {
        let bootstrap = bootstrap?;
        match packet {
            Ok(HandshakePacket::Checksum(check @ ChecksumPacket::TotalRequest { .. }))
                if self.state == SessionState::Loading =>
            {
                Some(bootstrap.check(check).to_envelope().into_iter().collect())
            }
            Ok(HandshakePacket::RequestData(RequestDataPacket::Request(id)))
                if self.state == SessionState::Loading && *id != RequestId::ConnectionDetails =>
            {
                Some(self.begin_transfer(bootstrap, *id))
            }
            Ok(HandshakePacket::Unhandled {
                id: PacketId::REQUEST_ZIP_LIST,
                payload,
            }) if matches!(self.state, SessionState::Loading | SessionState::Ready) => {
                let Ok((replies, missing)) = bootstrap.chunks(payload) else {
                    return Some(Vec::new());
                };
                // The stock server first syncs while the client loads its startup terrain.
                if self.state == SessionState::Loading && (!replies.is_empty() || missing != 0) {
                    self.next_clock_sync.get_or_insert(self.last_seen);
                }
                println!(
                    "[server] map request: {} chunk parts, {missing} chunks not in local fixture",
                    replies.len()
                );
                Some(replies)
            }
            Ok(HandshakePacket::Unhandled {
                id: id @ (PacketId::RADIO_SERVER_DATA | PacketId::FISHING_DATA),
                payload,
            }) if self.state == SessionState::Loading && payload.is_empty() => {
                Some(bootstrap.service(*id).into_iter().collect())
            }
            Ok(HandshakePacket::Unhandled {
                id: PacketId::LOAD_PLAYER_PROFILE,
                payload,
            }) if self.state == SessionState::LoggedIn && payload.as_slice() == [0] => {
                Some(vec![PacketEnvelope::new(envelope.id(), vec![0, 0])])
            }
            Ok(HandshakePacket::Checksum(ChecksumPacket::TotalRequest { .. })) => Some(Vec::new()),
            _ => None,
        }
    }

    fn begin_transfer(&mut self, bootstrap: &Bootstrap, id: RequestId) -> Vec<PacketEnvelope> {
        if self.active_transfer.is_some() {
            return Vec::new();
        }
        let Some(data) = bootstrap.data(id) else {
            return Vec::new();
        };
        let Ok(mut sender) = RequestDataSender::new(id, data) else {
            return Vec::new();
        };
        let out = sender
            .next_window()
            .into_iter()
            .filter_map(|p| p.to_envelope().ok())
            .collect();
        if !sender.is_finished() {
            self.active_transfer = Some(sender);
        }
        out
    }

    fn handle_login(
        &mut self,
        login: &pz_protocol::LoginPacket,
        ctx: &DispatchContext<'_>,
    ) -> Vec<PacketEnvelope> {
        if !ctx.quiet {
            println!(
                "[server] login from {}: user='{}', version='{}', auth={}",
                ctx.peer,
                login.username(),
                login.client_version(),
                login.auth_type()
            );
        }
        if login.client_version() != ctx.expected_version {
            let denied =
                AccessDeniedPacket::version_mismatch(login.client_version(), ctx.expected_version);
            return HandshakePacket::AccessDenied(denied)
                .to_envelope()
                .into_iter()
                .collect();
        }
        if login.username().is_empty() {
            let denied = AccessDeniedPacket::new("InvalidUsername");
            return HandshakePacket::AccessDenied(denied)
                .to_envelope()
                .into_iter()
                .collect();
        }
        self.authenticated_user = Some(login.username().to_owned());
        self.next_clock_sync = None;
        self.state = SessionState::LoggedIn;
        let Some(bootstrap) = ctx.bootstrap else {
            return Vec::new();
        };
        let mut out = bootstrap.spawn_regions();
        out.extend(self.begin_transfer(bootstrap, RequestId::ConnectionDetails));
        out
    }
}

/// Clean-room Build 42.22 `-nosteam` UDP server.
pub struct PzServer {
    socket: UdpSocket,
    config: ServerConfig,
    started_at: Instant,
    clock_started_at: Option<Instant>,
    next_slot: u16,
    sessions: HashMap<SocketAddr, Session>,
}

impl PzServer {
    pub fn bind(config: ServerConfig) -> io::Result<Self> {
        let socket = UdpSocket::bind(config.bind_addr)?;
        socket.set_read_timeout(Some(Duration::from_millis(20)))?;
        Ok(Self {
            socket,
            config,
            started_at: Instant::now(),
            clock_started_at: None,
            next_slot: 0,
            sessions: HashMap::new(),
        })
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.socket.local_addr()
    }

    #[must_use]
    pub fn session_count(&self) -> usize {
        self.sessions.len()
    }

    #[must_use]
    pub fn session_state(&self, peer: SocketAddr) -> Option<SessionState> {
        self.sessions.get(&peer).map(Session::state)
    }

    pub fn poll_once(&mut self) -> io::Result<bool> {
        self.service_sessions(Instant::now())?;
        let mut buf = [0u8; 4096];
        let (len, peer) = match self.socket.recv_from(&mut buf) {
            Ok(pair) => pair,
            Err(err)
                if matches!(
                    err.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                return Ok(false);
            }
            Err(err) => return Err(err),
        };

        self.handle_datagram(peer, &buf[..len])?;
        Ok(true)
    }

    pub fn run_forever(&mut self) -> io::Result<()> {
        loop {
            let _ = self.poll_once()?;
        }
    }

    fn service_sessions(&mut self, now: Instant) -> io::Result<()> {
        self.sessions.retain(|_, session| !session.expired(now));
        for (peer, session) in &mut self.sessions {
            for bytes in session.retry(now, None) {
                self.socket.send_to(&bytes, peer)?;
            }
            for bytes in session.sync_clock(now, &mut self.clock_started_at)? {
                self.socket.send_to(&bytes, peer)?;
                if !self.config.quiet {
                    println!("[server] SyncClock: sent to {peer} ({:?})", session.state());
                }
            }
        }
        Ok(())
    }

    fn handle_datagram(&mut self, peer: SocketAddr, raw: &[u8]) -> io::Result<()> {
        let Ok(datagram) = Datagram::decode(raw) else {
            return Ok(());
        };

        match datagram {
            Datagram::UnconnectedPing(ping) => {
                let motd = format!(
                    "{};B{};{}/{}",
                    self.config.server_name,
                    PROTOCOL_VERSION,
                    self.sessions.len(),
                    self.config.max_players
                );
                let reply = Datagram::UnconnectedPong(UnconnectedPong::new(
                    ping.time_ms(),
                    self.config.server_guid,
                    motd.into_bytes(),
                ));
                if let Ok(bytes) = reply.encode() {
                    self.socket.send_to(&bytes, peer)?;
                }
            }
            Datagram::OpenConnectionRequest1(req) => {
                let mtu = req.mtu_size().clamp(MIN_MTU, MAX_MTU);
                let rep = Datagram::OpenConnectionReply1(OpenConnectionReply1::new(
                    self.config.server_guid,
                    false,
                    mtu,
                ));
                if let Ok(bytes) = rep.encode() {
                    self.socket.send_to(&bytes, peer)?;
                }
            }
            Datagram::OpenConnectionRequest2(req) => {
                let mtu = req.mtu_size().clamp(MIN_MTU, MAX_MTU);
                if !self.sessions.contains_key(&peer)
                    && self.sessions.len() >= usize::from(self.config.max_players)
                {
                    return Ok(());
                }
                let session = self.sessions.entry(peer).or_insert_with(|| {
                    let slot = self.next_slot;
                    self.next_slot = self.next_slot.wrapping_add(1);
                    Session::new(slot, mtu)
                });
                let slot = session.slot_index;
                let rep = Datagram::OpenConnectionReply2(OpenConnectionReply2::new(
                    self.config.server_guid,
                    peer,
                    mtu,
                    false,
                ));
                if let Ok(bytes) = rep.encode() {
                    self.socket.send_to(&bytes, peer)?;
                }
                if !self.config.quiet {
                    println!("[server] session opened for {peer} (slot={slot}, mtu={mtu})");
                }
            }
            Datagram::FrameSet(set) if self.sessions.contains_key(&peer) => {
                let ack = Datagram::Ack(vec![AckRange::single(set.sequence())]);
                if let Ok(ack_bytes) = ack.encode() {
                    self.socket.send_to(&ack_bytes, peer)?;
                }
                self.handle_frameset(peer, &set)?;
            }
            Datagram::Ack(ranges) => {
                if let Some(session) = self.sessions.get_mut(&peer) {
                    session.acknowledge(&ranges);
                }
            }
            Datagram::Nack(ranges) => {
                if let Some(session) = self.sessions.get_mut(&peer) {
                    for bytes in session.retry(Instant::now(), Some(&ranges)) {
                        self.socket.send_to(&bytes, peer)?;
                    }
                }
            }
            Datagram::FrameSet(_)
            | Datagram::Unknown { .. }
            | Datagram::UnconnectedPong(_)
            | Datagram::OpenConnectionReply1(_)
            | Datagram::OpenConnectionReply2(_) => {}
        }
        Ok(())
    }

    fn handle_frameset(&mut self, peer: SocketAddr, set: &FrameSet) -> io::Result<()> {
        let player_count = i32::try_from(self.sessions.len()).unwrap_or(i32::MAX);
        let ctx = DispatchContext {
            peer,
            started_at: self.started_at,
            player_count,
            max_players: i32::from(self.config.max_players),
            expected_version: &self.config.expected_client_version,
            bootstrap: self.config.bootstrap.as_deref(),
            quiet: self.config.quiet,
        };
        let Some(session) = self.sessions.get_mut(&peer) else {
            return Ok(());
        };
        let outbound = session.process_frameset(set, &ctx);
        if session.closed {
            self.sessions.remove(&peer);
        }
        for datagram in outbound {
            self.socket.send_to(&datagram, peer)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pz_protocol::{LoginPacket, PacketId};
    use pz_raknet::{
        ConnectionRequest, DEFAULT_PROTOCOL_VERSION, Frame, NewIncomingConnection,
        OpenConnectionRequest1, OpenConnectionRequest2, UnconnectedPing,
    };

    fn send_reliable(
        client: &UdpSocket,
        server: &mut PzServer,
        addr: SocketAddr,
        seq: u32,
        payload: Vec<u8>,
    ) {
        let fs = Datagram::FrameSet(FrameSet::new(
            seq,
            vec![Frame::reliable_ordered(seq, seq, 0, payload)],
        ));
        client.send_to(&fs.encode().unwrap(), addr).unwrap();
        assert!(server.poll_once().unwrap());
        let mut ack_buf = [0u8; 256];
        let (ack_len, _) = client.recv_from(&mut ack_buf).unwrap();
        assert!(matches!(
            Datagram::decode(&ack_buf[..ack_len]).unwrap(),
            Datagram::Ack(_)
        ));
    }

    fn recv_connected_payload(client: &UdpSocket) -> Vec<u8> {
        let mut buf = [0u8; 2048];
        let (len, _) = client.recv_from(&mut buf).unwrap();
        let Datagram::FrameSet(fs) = Datagram::decode(&buf[..len]).unwrap() else {
            panic!("expected FrameSet from server");
        };
        fs.frames()[0].payload().to_vec()
    }

    fn complete_offline_handshake(client: &UdpSocket, server: &mut PzServer, addr: SocketAddr) {
        let mut buf = [0u8; 2048];
        let ping = Datagram::UnconnectedPing(UnconnectedPing::new(777, 42));
        client.send_to(&ping.encode().unwrap(), addr).unwrap();
        assert!(server.poll_once().unwrap());
        let (n, _) = client.recv_from(&mut buf).unwrap();
        assert!(matches!(
            Datagram::decode(&buf[..n]).unwrap(),
            Datagram::UnconnectedPong(_)
        ));

        let first_req = Datagram::OpenConnectionRequest1(OpenConnectionRequest1::new(
            DEFAULT_PROTOCOL_VERSION,
            1200,
        ));
        client.send_to(&first_req.encode().unwrap(), addr).unwrap();
        assert!(server.poll_once().unwrap());
        let (n, _) = client.recv_from(&mut buf).unwrap();
        assert!(matches!(
            Datagram::decode(&buf[..n]).unwrap(),
            Datagram::OpenConnectionReply1(_)
        ));

        let second_req =
            Datagram::OpenConnectionRequest2(OpenConnectionRequest2::new(addr, 1200, 42));
        client.send_to(&second_req.encode().unwrap(), addr).unwrap();
        assert!(server.poll_once().unwrap());
        let (n, _) = client.recv_from(&mut buf).unwrap();
        assert!(matches!(
            Datagram::decode(&buf[..n]).unwrap(),
            Datagram::OpenConnectionReply2(_)
        ));
    }

    fn complete_connected_handshake(client: &UdpSocket, server: &mut PzServer, addr: SocketAddr) {
        complete_offline_handshake(client, server, addr);
        let conn_req = ConnectedMessage::ConnectionRequest(ConnectionRequest::new(42, 1000, false));
        send_reliable(client, server, addr, 1, conn_req.encode());
        let accepted = ConnectedMessage::decode(&recv_connected_payload(client)).unwrap();
        assert!(matches!(
            accepted,
            ConnectedMessage::ConnectionRequestAccepted(_)
        ));
        let incoming =
            ConnectedMessage::NewIncomingConnection(NewIncomingConnection::new(addr, 1000, 1005));
        send_reliable(client, server, addr, 2, incoming.encode());
    }

    #[test]
    fn frames_without_offline_handshake_do_not_open_a_session() {
        let cfg = ServerConfig::new("127.0.0.1:0".parse().unwrap(), "Test", 1).with_quiet(true);
        let mut server = PzServer::bind(cfg).unwrap();
        let client = UdpSocket::bind("127.0.0.1:0").unwrap();
        let packet = Datagram::FrameSet(FrameSet::new(0, vec![Frame::unreliable(vec![0])]));
        client
            .send_to(&packet.encode().unwrap(), server.local_addr().unwrap())
            .unwrap();
        assert!(server.poll_once().unwrap());
        assert_eq!(server.session_count(), 0);
    }

    #[test]
    fn login_delivers_spawn_regions_and_initial_blob_in_order() {
        let boot = Bootstrap::sample();
        let context = DispatchContext {
            peer: "127.0.0.1:12345".parse().unwrap(),
            started_at: Instant::now(),
            player_count: 1,
            max_players: 1,
            expected_version: CLIENT_BUILD_VERSION,
            bootstrap: Some(&boot),
            quiet: true,
        };
        let mut session = Session::new(0, 1492);
        session.state = SessionState::Connected;
        let login = HandshakePacket::Login(LoginPacket::new("test", "", CLIENT_BUILD_VERSION, 1))
            .to_envelope()
            .unwrap();
        let out = session.dispatch_pz_packet(&login, &context);
        assert_eq!(session.state(), SessionState::LoggedIn);
        assert_eq!(
            out.iter().map(PacketEnvelope::id).collect::<Vec<_>>(),
            [PacketId::SPAWN_REGION, PacketId::REQUEST_DATA]
        );
        assert_eq!(
            RequestDataPacket::decode(out[1].payload()).unwrap(),
            RequestDataPacket::FullData {
                id: RequestId::ConnectionDetails,
                data: vec![1, 2, 3],
            }
        );
    }

    #[test]
    fn create_queue_connect_then_accept_position() {
        use pz_protocol::{ByteReader, ByteWriter};

        let boot = Bootstrap::sample();
        let context = DispatchContext {
            peer: "127.0.0.1:12345".parse().unwrap(),
            started_at: Instant::now(),
            player_count: 1,
            max_players: 1,
            expected_version: CLIENT_BUILD_VERSION,
            bootstrap: Some(&boot),
            quiet: true,
        };
        let mut session = Session::new(0, 1492);
        session.state = SessionState::Loading;
        session.authenticated_user = Some("test".into());
        let malformed = PacketEnvelope::new(PacketId::CREATE_PLAYER, vec![0]);
        let response = session.dispatch_pz_packet(&malformed, &context);
        assert_eq!(response.len(), 1);
        assert!(matches!(
            HandshakePacket::decode(&response[0], true),
            Ok(HandshakePacket::Kicked(_))
        ));
        assert_eq!(session.state(), SessionState::Loading);

        let done = HandshakePacket::LoginQueueDone(2300).to_envelope().unwrap();
        let connect = HandshakePacket::PlayerConnect(PlayerConnectPacket::new(0, 19, 0))
            .to_envelope()
            .unwrap();
        let mut movement = ByteWriter::new();
        movement.write_i16(0);
        movement.write_u8(0);
        for coordinate in [103.25, 200.5, 0.0] {
            movement.write_f32(coordinate);
        }
        movement.write_bytes(&[0; 17]); // Prediction tail, state, variables, disconnect.
        movement.write_i16(-1);
        let movement = PacketEnvelope::new(PacketId::PLAYER_UPDATE_UNRELIABLE, movement.into_vec());
        assert_eq!(session.dispatch_pz_packet(&done, &context), []);
        assert_eq!(session.dispatch_pz_packet(&connect, &context), []);
        session.dispatch_pz_packet(&movement, &context);
        assert!(session.player_position.is_none());

        let mut create = ByteWriter::new();
        create.write_u8(0);
        create.write_utf("Muldraugh, KY").unwrap();
        create.write_i32(88);
        for field in ["Robin", "Aster", "Male"] {
            create.write_utf(field).unwrap();
        }
        create.write_i32(0);
        create.write_utf("base:unemployed").unwrap();
        create.write_bytes(&[0; 33]); // No extras, boosts, worn items or traits, minimal visual.
        let create = PacketEnvelope::new(PacketId::CREATE_PLAYER, create.into_vec());
        let response = session.dispatch_pz_packet(&create, &context);
        assert_eq!(response[0].id(), PacketId::CREATE_PLAYER);
        assert_eq!(session.state(), SessionState::PlayerCreated);
        assert_eq!(session.dispatch_pz_packet(&connect, &context), []);
        assert_eq!(session.dispatch_pz_packet(&create, &context), []);
        assert_eq!(
            session.dispatch_pz_packet(&done, &context)[0].payload(),
            0_i64.to_be_bytes()
        );
        assert_eq!(session.state(), SessionState::AwaitingPlayerConnect);
        session.dispatch_pz_packet(&movement, &context);
        assert_eq!(
            session.player_position.map(|p| p.map(f32::to_bits)),
            Some([100.5_f32, 200.5, 0.0].map(f32::to_bits))
        );
        let next_clock_sync = Some(context.started_at + CLOCK_SYNC_INTERVAL);
        session.next_clock_sync = next_clock_sync;
        let response = session.dispatch_pz_packet(&connect, &context);
        assert_eq!(session.next_clock_sync, next_clock_sync);
        assert_eq!(
            response.iter().map(PacketEnvelope::id).collect::<Vec<_>>(),
            [
                PacketId::INIT_PLAYER_CHAT,
                PacketId::PLAYER_JOIN_CHAT,
                PacketId::PLAYER_JOIN_CHAT,
                PacketId::PLAYER_JOIN_CHAT,
                PacketId::PLAYER_JOIN_CHAT,
                PacketId::PLAYER_JOIN_CHAT,
                PacketId::PLAYER_CONNECTED_TO_CHAT,
                PacketId::CONNECTED_PLAYER,
                PacketId::META_DATA,
                PacketId::CLIMATE_MANAGER_PACKET,
            ]
        );
        let mut tab = ByteReader::new(response[0].payload());
        assert_eq!(tab.read_i16().unwrap(), 1);
        assert_eq!(tab.read_i16().unwrap(), 0);
        assert_eq!(tab.read_utf().unwrap(), "UI_chat_main_tab_title_id");
        assert_eq!(response[4].payload(), [0, 0, 0, 8, 0, 0, 0, 0, 0, 3, 0]);
        let mut connected = ByteReader::new(response[7].payload());
        assert_eq!(connected.read_i16().unwrap(), -1);
        assert_eq!(connected.read_u8().unwrap(), 0);
        assert_eq!(connected.read_i16().unwrap(), 0);
        assert_eq!(session.state(), SessionState::Ready);
        assert_eq!(session.dispatch_pz_packet(&connect, &context), []);
        session.dispatch_pz_packet(&movement, &context);
        assert_eq!(
            session.player_position.map(|p| p.map(f32::to_bits)),
            Some([103.25_f32, 200.5, 0.0].map(f32::to_bits))
        );
    }

    #[test]
    fn door_rejection_survives_a_full_world_send_window() {
        use pz_protocol::ByteWriter;

        let boot = Bootstrap::sample();
        let context = DispatchContext {
            peer: "127.0.0.1:12345".parse().unwrap(),
            started_at: Instant::now(),
            player_count: 1,
            max_players: 1,
            expected_version: CLIENT_BUILD_VERSION,
            bootstrap: Some(&boot),
            quiet: true,
        };
        let mut session = Session::new(0, 1492);
        session.authenticated_user = Some("test".into());
        session.state = SessionState::Ready;
        let now = Instant::now();
        let chunk = PacketEnvelope::new(PacketId::SENT_CHUNK, vec![0; 1000]).encode();
        for _ in 0..512 {
            assert_eq!(
                session
                    .reliability
                    .send(chunk.clone(), 1492, now)
                    .unwrap()
                    .len(),
                1
            );
        }
        assert_eq!(
            session.reliability.send(chunk, 1492, now).unwrap(),
            [] as [Vec<u8>; 0]
        );
        assert_eq!(
            session.sync_clock(now, &mut None).unwrap(),
            [] as [Vec<u8>; 0]
        );
        assert!(session.next_clock_sync.is_none());

        for (ordered_index, transaction) in [7, 8].into_iter().enumerate() {
            let mut body = ByteWriter::new();
            body.write_bytes(&[transaction, 1, 0, 0]);
            body.write_utf("ISOpenCloseDoor").unwrap();
            body.write_utf("").unwrap();
            body.write_i32(0);
            let request = PacketEnvelope::new(PacketId::NET_TIMED_ACTION, body.into_vec());
            let frames = FrameSet::new(
                ordered_index as u32,
                vec![Frame::reliable_ordered(
                    ordered_index as u32,
                    ordered_index as u32,
                    1,
                    request.encode(),
                )],
            );
            let replies = session.process_frameset(&frames, &context);
            assert_eq!(
                replies.len(),
                1,
                "door transaction {transaction} needs a terminal reply"
            );
            let reply = &replies[0];
            assert_eq!(&reply[10..14], &[ordered_index as u8, 0, 0, 1]);
            let Datagram::FrameSet(reply) = Datagram::decode(reply).unwrap() else {
                panic!("expected a connected reply");
            };
            let reject = PacketEnvelope::decode(reply.frames()[0].payload()).unwrap();
            assert_eq!(reject.id(), PacketId::NET_TIMED_ACTION);
            assert_eq!(reject.payload(), [transaction, 0, 0, 0]);
            assert_eq!(session.state(), SessionState::Ready);
        }
        session.acknowledge(&[AckRange::range(0, 2)]);
        assert_eq!(session.sync_clock(now, &mut None).unwrap().len(), 1);
    }

    #[test]
    fn game_clock_keeps_hours_below_24_before_midnight() {
        let midnight = Duration::from_secs(3_375);
        let before = game_clock(midnight.checked_sub(Duration::from_nanos(1)).unwrap());
        assert!((23.99..24.0).contains(&before.time_of_day()));
        assert_eq!(before.nights_survived(), 0);
        assert_eq!(game_clock(midnight), SyncClockPacket::new(false, 0.0, 1));
    }

    #[test]
    fn players_receive_the_clock_during_terrain_loading_without_catchup_bursts() {
        let mut cfg =
            ServerConfig::new("127.0.0.1:0".parse().unwrap(), "TestB42", 2).with_quiet(true);
        cfg.bootstrap = Some(Arc::new(Bootstrap::sample()));
        let mut server = PzServer::bind(cfg).unwrap();
        let addr = server.local_addr().unwrap();
        let client = UdpSocket::bind("127.0.0.1:0").unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let peer = client.local_addr().unwrap();
        let recv_clock = || {
            let packet = PacketEnvelope::decode(&recv_connected_payload(&client)).unwrap();
            assert_eq!(packet.id(), PacketId::SYNC_CLOCK);
            SyncClockPacket::decode(packet.payload()).unwrap()
        };
        let assert_no_clock = || {
            client.set_nonblocking(true).unwrap();
            let error = client.recv_from(&mut [0; 64]).unwrap_err();
            client.set_nonblocking(false).unwrap();
            assert_eq!(error.kind(), io::ErrorKind::WouldBlock);
        };

        let mut session = Session::new(0, 1492);
        session.state = SessionState::Loading;
        server.sessions.insert(peer, session);

        let malformed = PacketEnvelope::new(PacketId::REQUEST_ZIP_LIST, vec![0]);
        send_reliable(&client, &mut server, addr, 0, malformed.encode());
        server.service_sessions(Instant::now()).unwrap();
        assert_no_clock();

        let mut request = pz_protocol::ByteWriter::new();
        request.write_i32(1);
        request.write_bytes(&[0; 20]); // One chunk outside the synthetic fixture.
        let map_request = PacketEnvelope::new(PacketId::REQUEST_ZIP_LIST, request.into_vec());
        send_reliable(&client, &mut server, addr, 1, map_request.encode());
        assert_eq!(server.session_state(peer), Some(SessionState::Loading));
        let loading_at = server.sessions[&peer].last_seen;
        server.service_sessions(loading_at).unwrap();
        assert_eq!(recv_clock(), SyncClockPacket::new(false, 9.0, 0));
        server
            .sessions
            .get_mut(&peer)
            .unwrap()
            .acknowledge(&[AckRange::single(0)]);

        server.sessions.get_mut(&peer).unwrap().state = SessionState::Ready;
        server
            .service_sessions(loading_at + Duration::from_secs(9))
            .unwrap();
        assert_no_clock();
        server
            .service_sessions(loading_at + Duration::from_secs(10))
            .unwrap();
        let advanced = recv_clock();
        assert!((advanced.time_of_day() - 9.044_445).abs() < 0.000_01);
        assert_eq!(advanced.nights_survived(), 0);
        server
            .sessions
            .get_mut(&peer)
            .unwrap()
            .acknowledge(&[AckRange::single(1)]);

        let midnight = loading_at + Duration::from_secs(3_375);
        server.sessions.get_mut(&peer).unwrap().last_seen = midnight;
        server.service_sessions(midnight).unwrap();
        assert_eq!(recv_clock(), SyncClockPacket::new(false, 0.0, 1));
        server.service_sessions(midnight).unwrap();
        assert_no_clock();

        let late_client = UdpSocket::bind("127.0.0.1:0").unwrap();
        late_client
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let mut late_session = Session::new(1, 1492);
        late_session.state = SessionState::Ready;
        late_session.last_seen = midnight;
        server
            .sessions
            .insert(late_client.local_addr().unwrap(), late_session);
        server.service_sessions(midnight).unwrap();
        let packet = PacketEnvelope::decode(&recv_connected_payload(&late_client)).unwrap();
        assert_eq!(packet, SyncClockPacket::new(false, 0.0, 1).to_envelope());
        assert_no_clock();
    }

    #[test]
    fn synthetic_connection_and_queue_flow() {
        let cfg = ServerConfig::new("127.0.0.1:0".parse().unwrap(), "TestB42", 16).with_quiet(true);
        let mut server = PzServer::bind(cfg).unwrap();
        let addr = server.local_addr().unwrap();

        let client = UdpSocket::bind("127.0.0.1:0").unwrap();
        client
            .set_read_timeout(Some(Duration::from_millis(200)))
            .unwrap();
        let client_addr = client.local_addr().unwrap();

        complete_connected_handshake(&client, &mut server, addr);
        let ping_req = PingPacket::Request {
            ip: "127.0.0.1".to_owned(),
        }
        .to_envelope()
        .unwrap();
        send_reliable(&client, &mut server, addr, 3, ping_req.encode());
        let ping_env = PacketEnvelope::decode(&recv_connected_payload(&client)).unwrap();
        assert_eq!(ping_env.id(), PacketId::PING);
        assert_eq!(
            PingPacket::decode(ping_env.payload()).unwrap(),
            PingPacket::Reply {
                ip: "127.0.0.1".to_owned(),
                current_players: 1,
                max_players: 16
            }
        );

        // 4. Version mismatch Login -> AccessDenied
        let bad_login = LoginPacket::new("rick", "", "41.78.16", 1);
        let bad_env = HandshakePacket::Login(bad_login).to_envelope().unwrap();
        send_reliable(&client, &mut server, addr, 4, bad_env.encode());
        let denied_env = PacketEnvelope::decode(&recv_connected_payload(&client)).unwrap();
        assert_eq!(denied_env.id(), PacketId::ACCESS_DENIED);

        // 5. Valid Build 42.22 Login -> Queue -> Checksum -> TimeSync -> LoginQueueDone
        let good_login = LoginPacket::new("rick", "", CLIENT_BUILD_VERSION, 1);
        send_reliable(
            &client,
            &mut server,
            addr,
            5,
            HandshakePacket::Login(good_login)
                .to_envelope()
                .unwrap()
                .encode(),
        );
        assert_eq!(
            server.session_state(client_addr),
            Some(SessionState::LoggedIn)
        );

        send_reliable(
            &client,
            &mut server,
            addr,
            6,
            HandshakePacket::LoginQueueRequest(QueuePacket::None)
                .to_envelope()
                .unwrap()
                .encode(),
        );
        let queue_env = PacketEnvelope::decode(&recv_connected_payload(&client)).unwrap();
        assert_eq!(
            HandshakePacket::decode(&queue_env, true).unwrap(),
            HandshakePacket::LoginQueueRequest(QueuePacket::ConnectionImmediate)
        );

        let checksum_req = ChecksumPacket::TotalRequest {
            lua: "abc".to_owned(),
            script: "def".to_owned(),
            anim: "ghi".to_owned(),
        }
        .to_envelope()
        .unwrap();
        send_reliable(&client, &mut server, addr, 7, checksum_req.encode());
        let checksum_env = PacketEnvelope::decode(&recv_connected_payload(&client)).unwrap();
        assert_eq!(
            HandshakePacket::decode(&checksum_env, true).unwrap(),
            HandshakePacket::Checksum(ChecksumPacket::TotalReply {
                ok_lua: true,
                ok_script: true,
                ok_anim: true,
            })
        );

        let ts_req = TimeSyncPacket::new(123_456_789, 0).to_envelope();
        send_reliable(&client, &mut server, addr, 8, ts_req.encode());
        let ts_env = PacketEnvelope::decode(&recv_connected_payload(&client)).unwrap();
        assert_eq!(ts_env.id(), PacketId::TIME_SYNC);

        send_reliable(
            &client,
            &mut server,
            addr,
            9,
            HandshakePacket::LoginQueueDone(2300)
                .to_envelope()
                .unwrap()
                .encode(),
        );
        assert_eq!(
            server.session_state(client_addr),
            Some(SessionState::Loading)
        );
    }
}
