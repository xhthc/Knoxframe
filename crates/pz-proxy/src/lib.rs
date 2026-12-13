use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use pz_protocol::{
    ChecksumPacket, HandshakePacket, PacketEnvelope, PingPacket, QueuePacket, RequestDataPacket,
};
use pz_raknet::{ConnectedMessage, Datagram, SplitAssembler, message_id_name};

mod capture;

pub use capture::{CaptureRecord, CaptureWriter, Direction, read_capture_file};

#[derive(Debug, Clone)]
pub struct ProxyConfig {
    listen_addr: SocketAddr,
    upstream_addr: SocketAddr,
    capture_path: Option<PathBuf>,
    quiet: bool,
}

impl ProxyConfig {
    #[must_use]
    pub fn new(
        listen_addr: SocketAddr,
        upstream_addr: SocketAddr,
        capture_path: Option<PathBuf>,
        quiet: bool,
    ) -> Self {
        Self {
            listen_addr,
            upstream_addr,
            capture_path,
            quiet,
        }
    }

    #[must_use]
    pub fn listen_addr(&self) -> SocketAddr {
        self.listen_addr
    }

    #[must_use]
    pub fn upstream_addr(&self) -> SocketAddr {
        self.upstream_addr
    }
}

/// Dissects a raw UDP datagram into a single-line human-readable summary.
pub fn describe_datagram(
    bytes: &[u8],
    from_server: bool,
    assembler: &mut SplitAssembler,
) -> String {
    match Datagram::decode(bytes) {
        Ok(Datagram::FrameSet(set)) => {
            let mut parts = Vec::new();
            for frame in set.frames() {
                match assembler.push(frame) {
                    Ok(Some(payload)) => parts.push(describe_inner_payload(&payload, from_server)),
                    Ok(None) => parts.push("SplitFragment".to_owned()),
                    Err(err) => parts.push(format!("SplitErr({err})")),
                }
            }
            format!(
                "FrameSet(seq={}, frames={}) [{}]",
                set.sequence(),
                set.frames().len(),
                parts.join(", ")
            )
        }
        Ok(Datagram::Ack(ranges)) => format!("ACK(ranges={})", ranges.len()),
        Ok(Datagram::Nack(ranges)) => format!("NACK(ranges={})", ranges.len()),
        Ok(other) => format!("{}({}B)", other.kind_name(), bytes.len()),
        Err(err) => format!("Raw({}B, decode_err={err})", bytes.len()),
    }
}

fn describe_inner_payload(payload: &[u8], from_server: bool) -> String {
    match ConnectedMessage::decode(payload) {
        Ok(ConnectedMessage::ConnectedPing(t)) => format!("RakNet::ConnectedPing(t={t})"),
        Ok(ConnectedMessage::ConnectedPong {
            ping_time,
            pong_time,
        }) => format!("RakNet::ConnectedPong(ping={ping_time}, pong={pong_time})"),
        Ok(ConnectedMessage::ConnectionRequest(req)) => format!(
            "RakNet::ConnectionRequest(guid=0x{:X}, sec={})",
            req.client_guid(),
            req.use_security()
        ),
        Ok(ConnectedMessage::ConnectionRequestAccepted(acc)) => format!(
            "RakNet::ConnectionRequestAccepted(idx={}, client={})",
            acc.system_index(),
            acc.client_address()
        ),
        Ok(ConnectedMessage::NewIncomingConnection(inc)) => {
            format!(
                "RakNet::NewIncomingConnection(server={})",
                inc.server_address()
            )
        }
        Ok(ConnectedMessage::DisconnectionNotification) => {
            "RakNet::DisconnectionNotification".to_owned()
        }
        Ok(ConnectedMessage::UserPayload(raw)) => describe_pz_envelope(&raw, from_server),
        Ok(ConnectedMessage::Other { id, payload }) => {
            format!("{}(0x{id:02X}, {}B)", message_id_name(id), payload.len())
        }
        Err(err) => format!("RakNet::DecodeErr({err}, {}B)", payload.len()),
    }
}

fn describe_pz_envelope(raw: &[u8], from_server: bool) -> String {
    let envelope = match PacketEnvelope::decode(raw) {
        Ok(env) => env,
        Err(err) => return format!("PZ::EnvelopeErr({err}, {}B)", raw.len()),
    };
    match HandshakePacket::decode(&envelope, from_server) {
        Ok(HandshakePacket::Login(login)) => format!(
            "PZ::Login(user='{}', ver='{}', auth={})",
            login.username(),
            login.client_version(),
            login.auth_type()
        ),
        Ok(HandshakePacket::AccessDenied(denied)) => {
            format!("PZ::AccessDenied(reason='{}')", denied.reason())
        }
        Ok(HandshakePacket::LoginQueueRequest(QueuePacket::None)) => {
            "PZ::LoginQueueRequest(None)".to_owned()
        }
        Ok(HandshakePacket::LoginQueueRequest(QueuePacket::ConnectionImmediate)) => {
            "PZ::LoginQueueRequest(ConnectionImmediate)".to_owned()
        }
        Ok(HandshakePacket::LoginQueueRequest(QueuePacket::PlaceInQueue(status))) => format!(
            "PZ::LoginQueueRequest(PlaceInQueue=#{}, players={}/{})",
            status.place_in_queue(),
            status.count_players(),
            status.max_players()
        ),
        Ok(HandshakePacket::LoginQueueDone(ms)) => format!("PZ::LoginQueueDone(ms={ms})"),
        Ok(HandshakePacket::Checksum(ChecksumPacket::TotalRequest { .. })) => {
            "PZ::Checksum(TotalRequest)".to_owned()
        }
        Ok(HandshakePacket::Checksum(ChecksumPacket::TotalReply {
            ok_lua,
            ok_script,
            ok_anim,
        })) => format!("PZ::Checksum(TotalReply lua={ok_lua}, script={ok_script}, anim={ok_anim})"),
        Ok(HandshakePacket::Checksum(other)) => format!("PZ::Checksum({other:?})"),
        Ok(HandshakePacket::RequestData(RequestDataPacket::Request(id))) => {
            format!("PZ::RequestData(Request {id:?})")
        }
        Ok(HandshakePacket::RequestData(RequestDataPacket::FullData { id, data })) => {
            format!("PZ::RequestData(FullData {id:?}, {}B)", data.len())
        }
        Ok(HandshakePacket::RequestData(RequestDataPacket::PartData {
            id,
            total_size,
            offset,
            data,
        })) => format!(
            "PZ::RequestData(PartData {id:?}, {offset}+{}/{total_size}B)",
            data.len()
        ),
        Ok(HandshakePacket::RequestData(RequestDataPacket::PartDataAck(id))) => {
            format!("PZ::RequestData(PartDataAck {id:?})")
        }
        Ok(HandshakePacket::RequestData(RequestDataPacket::None(id))) => {
            format!("PZ::RequestData(None {id:?})")
        }
        Ok(HandshakePacket::Ping(PingPacket::Request { ip })) => format!("PZ::Ping(Req ip='{ip}')"),
        Ok(HandshakePacket::Ping(PingPacket::Reply {
            ip,
            current_players,
            max_players,
        })) => format!("PZ::Ping(Reply ip='{ip}', {current_players}/{max_players})"),
        Ok(HandshakePacket::TimeSync(ts)) => {
            format!(
                "PZ::TimeSync(client={}, server={})",
                ts.client_time(),
                ts.server_time()
            )
        }
        Ok(HandshakePacket::SyncClock(clk)) => format!(
            "PZ::SyncClock(tod={:.2}, nights={}, ff={})",
            clk.time_of_day(),
            clk.nights_survived(),
            clk.fast_forward()
        ),
        Ok(HandshakePacket::PlayerConnect(pc)) => format!(
            "PZ::PlayerConnect(idx={}, range={}, flags=0x{:02X})",
            pc.index(),
            pc.range(),
            pc.extra_info_flags()
        ),
        Ok(HandshakePacket::Kicked(kicked)) => format!(
            "PZ::Kicked(desc='{}', reason='{}')",
            kicked.description(),
            kicked.reason()
        ),
        Ok(HandshakePacket::WorldMessage(msg)) => {
            format!(
                "PZ::WorldMessage(user='{}', msg='{}')",
                msg.username(),
                msg.message()
            )
        }
        Ok(HandshakePacket::Unhandled { id, payload }) => {
            format!("PZ::{id}({}B)", payload.len())
        }
        Err(err) => format!("PZ::{} (payload_err={err})", envelope.id()),
    }
}

/// Local single-client UDP MITM proxy for recording and inspecting Build 42 traffic.
pub struct UdpProxy {
    client_socket: UdpSocket,
    upstream_socket: UdpSocket,
    upstream_addr: SocketAddr,
    active_client: Option<SocketAddr>,
    c2s_assembler: SplitAssembler,
    s2c_assembler: SplitAssembler,
    capture: Option<CaptureWriter>,
    started_at: Instant,
    quiet: bool,
}

impl UdpProxy {
    pub fn bind(config: &ProxyConfig) -> io::Result<Self> {
        let client_socket = UdpSocket::bind(config.listen_addr)?;
        client_socket.set_read_timeout(Some(Duration::from_millis(10)))?;

        let upstream_bind: SocketAddr = match config.upstream_addr {
            SocketAddr::V4(_) => ([0, 0, 0, 0], 0).into(),
            SocketAddr::V6(_) => ([0u16; 8], 0).into(),
        };
        let upstream_socket = UdpSocket::bind(upstream_bind)?;
        upstream_socket.set_read_timeout(Some(Duration::from_millis(10)))?;

        let capture = match &config.capture_path {
            Some(path) => Some(CaptureWriter::create(path)?),
            None => None,
        };

        Ok(Self {
            client_socket,
            upstream_socket,
            upstream_addr: config.upstream_addr,
            active_client: None,
            c2s_assembler: SplitAssembler::new(),
            s2c_assembler: SplitAssembler::new(),
            capture,
            started_at: Instant::now(),
            quiet: config.quiet,
        })
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.client_socket.local_addr()
    }

    /// Processes at most one datagram in each direction. Returns how many datagrams were forwarded.
    pub fn poll_once(&mut self) -> io::Result<usize> {
        let mut buf = [0u8; 4096];
        let mut forwarded = 0;

        match self.client_socket.recv_from(&mut buf) {
            Ok((len, src)) => {
                self.active_client = Some(src);
                let data = &buf[..len];
                self.record_and_log(Direction::ClientToServer, data)?;
                self.upstream_socket.send_to(data, self.upstream_addr)?;
                forwarded += 1;
            }
            Err(err) if is_timeout(&err) => {}
            Err(err) => return Err(err),
        }

        match self.upstream_socket.recv_from(&mut buf) {
            Ok((len, _src)) => {
                let data = &buf[..len];
                self.record_and_log(Direction::ServerToClient, data)?;
                if let Some(client) = self.active_client {
                    self.client_socket.send_to(data, client)?;
                    forwarded += 1;
                }
            }
            Err(err) if is_timeout(&err) => {}
            Err(err) => return Err(err),
        }

        Ok(forwarded)
    }

    pub fn run_forever(&mut self) -> io::Result<()> {
        loop {
            let _ = self.poll_once()?;
        }
    }

    fn record_and_log(&mut self, dir: Direction, data: &[u8]) -> io::Result<()> {
        let elapsed_ms = u64::try_from(self.started_at.elapsed().as_millis()).unwrap_or(u64::MAX);
        if let Some(writer) = &mut self.capture {
            writer.write_record(&CaptureRecord::new(elapsed_ms, dir, data.to_vec()))?;
        }
        if !self.quiet {
            let (from_server, assembler) = match dir {
                Direction::ClientToServer => (false, &mut self.c2s_assembler),
                Direction::ServerToClient => (true, &mut self.s2c_assembler),
            };
            let summary = describe_datagram(data, from_server, assembler);
            println!("[{elapsed_ms:>7}ms] {} {summary}", dir.label());
        }
        Ok(())
    }
}

fn is_timeout(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use pz_protocol::LoginPacket;
    use pz_raknet::{Frame, FrameSet};

    #[test]
    fn dissects_pz_login_inside_raknet_frameset() {
        let login = LoginPacket::new("alice", "pw", "42.22.2", 1);
        let env = HandshakePacket::Login(login).to_envelope().unwrap();
        let datagram = Datagram::FrameSet(FrameSet::new(
            1,
            vec![Frame::reliable_ordered(0, 0, 0, env.encode())],
        ));
        let mut assembler = SplitAssembler::new();
        let text = describe_datagram(&datagram.encode().unwrap(), false, &mut assembler);
        assert!(text.contains("PZ::Login(user='alice', ver='42.22.2', auth=1)"));
    }

    #[test]
    fn forwards_udp_roundtrip_between_client_and_upstream() {
        let upstream = UdpSocket::bind("127.0.0.1:0").unwrap();
        upstream
            .set_read_timeout(Some(Duration::from_millis(200)))
            .unwrap();
        let upstream_addr = upstream.local_addr().unwrap();

        let cfg = ProxyConfig::new("127.0.0.1:0".parse().unwrap(), upstream_addr, None, true);
        let mut proxy = UdpProxy::bind(&cfg).unwrap();
        let proxy_addr = proxy.local_addr().unwrap();

        let client = UdpSocket::bind("127.0.0.1:0").unwrap();
        client
            .set_read_timeout(Some(Duration::from_millis(200)))
            .unwrap();

        let req = b"ping-bytes";
        client.send_to(req, proxy_addr).unwrap();
        assert_eq!(proxy.poll_once().unwrap(), 1);

        let mut buf = [0u8; 64];
        let (n, proxy_ep) = upstream.recv_from(&mut buf).unwrap();
        assert_eq!(&buf[..n], req);

        upstream.send_to(b"pong-bytes", proxy_ep).unwrap();
        assert_eq!(proxy.poll_once().unwrap(), 1);

        let (n, _) = client.recv_from(&mut buf).unwrap();
        assert_eq!(&buf[..n], b"pong-bytes");
    }
}
