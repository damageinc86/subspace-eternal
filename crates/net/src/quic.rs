//! The real connection: QUIC over UDP (`quinn`), always encrypted.
//!
//! Positions go as datagrams (they may be lost), shots each on a stream of
//! their own, big things on one behind all others, everything else over one
//! ordered stream. Each endpoint has its own thread, so a game that stalls
//! (dragging its window, say) keeps its connection.

use crate::cert::{fingerprint_of, Fingerprint, Identity};
use crate::link::{Acceptor, Health, Link, LinkEvent, MAX_MESSAGE};
use quinn::crypto::rustls::{QuicClientConfig, QuicServerConfig};
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tokio::sync::mpsc;

/// No sign of life for this long: the connection is lost (ASSS
/// `Net:DropTimeout`, 3000 ticks).
pub const SILENCE: Duration = Duration::from_secs(30);
const KEEP_ALIVE: Duration = Duration::from_secs(3);
/// Ports tried from the first one on.
const PORTS: u16 = 50;
/// Messages waiting for the game before datagrams are dropped (and the
/// stream is made to wait).
const INBOX: usize = 1024;
/// Connections to one server at most: more than a zone has places, as some
/// only look at it.
const MOST_CONNECTIONS: usize = 176;
/// Kept free besides for this computer itself: whoever hosts can always
/// reach his zone's controls.
const OWN: usize = 8;
/// From one address elsewhere at most (a household, or a LAN party that
/// comes in from outside), so that nobody takes every place alone.
const FROM_ONE: usize = 24;
/// With so much waiting to be sent to somebody, more that may get lost is.
const LOOSE: usize = 1 << 21;
/// Messages on their own way at the same time at most, and the longest.
const ALONE: u32 = 256;
const MAX_ALONE: usize = 1200;
/// Positions that wait to be sent, in bytes: of more, the oldest are dropped
/// (newer ones have come since).
const STALE: usize = 8 * 1024;
/// Big things go in parts of so many bytes. The other side says when it has
/// one, so we know how much is on its way: more while that takes no longer
/// than the quickest did and a little, less as soon as it does. Otherwise
/// they would fill the line's own queue, and the game would wait behind them
/// there (as LEDBAT, RFC 6817).
const PART: usize = 4 * 1024;
const SLOWER: Duration = Duration::from_millis(30);
/// Parts on their way at once.
const MOST_PARTS: usize = 64;
/// Room for what arrives while the program is busy, in bytes.
const ARRIVING: usize = 1 << 20;
/// A connection is closed after this long even if what was sent before
/// doesn't arrive.
const GOODBYE: Duration = Duration::from_secs(3);

const ALPN: &[u8] = b"subspace-eternal";

enum Out {
    Send(bool, Vec<u8>),
    Alone(Vec<u8>),
    Bulk(Vec<u8>),
    Close(String),
}

pub struct QuicLink {
    out: mpsc::UnboundedSender<Out>,
    inbox: mpsc::Receiver<LinkEvent>,
    closed: bool,
    server: Arc<OnceLock<Fingerprint>>,
    connection: Arc<OnceLock<[u8; 32]>>,
    conn: Arc<OnceLock<quinn::Connection>>,
    from: Option<SocketAddr>,
    queued: Arc<AtomicUsize>,
    end: Arc<End>,
    life: Arc<()>,
}

/// The game is done with the connection.
#[derive(Default)]
struct End {
    why: OnceLock<String>,
    now: tokio::sync::Notify,
}

impl Drop for QuicLink {
    fn drop(&mut self) {
        self.end.now.notify_one();
    }
}

impl Link for QuicLink {
    fn send(&mut self, reliable: bool, data: Vec<u8>) {
        let room = reliable || self.queued() < LOOSE;
        if data.len() <= MAX_MESSAGE && room {
            self.queued.fetch_add(data.len(), Relaxed);
            let _ = self.out.send(Out::Send(reliable, data));
        }
    }

    fn poll(&mut self) -> Option<LinkEvent> {
        if self.closed {
            return None;
        }
        let e = match self.inbox.try_recv() {
            Ok(e) => e,
            Err(mpsc::error::TryRecvError::Empty) => return None,
            Err(mpsc::error::TryRecvError::Disconnected) => LinkEvent::Closed(String::new()),
        };
        self.closed = matches!(e, LinkEvent::Closed(_));
        Some(e)
    }

    fn send_alone(&mut self, data: Vec<u8>) {
        if data.len() > MAX_ALONE || self.queued() >= LOOSE {
            return self.send(true, data);
        }
        self.queued.fetch_add(data.len(), Relaxed);
        let _ = self.out.send(Out::Alone(data));
    }

    fn send_bulk(&mut self, data: Vec<u8>) {
        if data.len() <= MAX_MESSAGE {
            self.queued.fetch_add(data.len(), Relaxed);
            let _ = self.out.send(Out::Bulk(data));
        }
    }

    fn health(&self) -> Option<Health> {
        let p = self.conn.get()?.stats().path;
        Some(Health {
            ping: p.rtt.as_millis() as u32,
            sent: p.sent_packets,
            lost: p.lost_packets,
        })
    }

    fn from(&self) -> Option<SocketAddr> {
        self.from
    }

    fn close(&mut self, reason: &str) {
        let _ = self.out.send(Out::Close(reason.to_owned()));
        let _ = self.end.why.set(reason.to_owned());
        self.end.now.notify_one();
        self.closed = true;
    }

    fn life(&self) -> std::sync::Weak<()> {
        Arc::downgrade(&self.life)
    }

    fn connection(&self) -> Option<[u8; 32]> {
        self.connection.get().copied()
    }

    fn queued(&self) -> usize {
        self.queued.load(Relaxed)
    }

    fn server(&self) -> Option<Fingerprint> {
        self.server.get().copied()
    }
}

/// `ring` builds everywhere without extra tools. It is marked deprecated for
/// lacking post-quantum algorithms: look at that again for online play.
#[allow(deprecated)]
fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn transport() -> Arc<quinn::TransportConfig> {
    let mut t = quinn::TransportConfig::default();
    t.max_idle_timeout(Some(SILENCE.try_into().expect("30 s fits")));
    t.keep_alive_interval(Some(KEEP_ALIVE));
    // (The one everything goes on, and the one for big things.)
    t.max_concurrent_bidi_streams(2u8.into());
    t.max_concurrent_uni_streams(ALONE.into());
    t.datagram_send_buffer_size(STALE);
    Arc::new(t)
}

fn server_config(id: &Identity) -> Result<quinn::ServerConfig, String> {
    let bad = |e: rustls::Error| format!("the server's certificate can't be used: {e}");
    let mut tls = rustls::ServerConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(bad)?
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from(id.cert.clone())],
            PrivatePkcs8KeyDer::from(id.key.clone()).into(),
        )
        .map_err(bad)?;
    tls.alpn_protocols = vec![ALPN.to_vec()];
    let quic = QuicServerConfig::try_from(tls).map_err(|e| e.to_string())?;
    let mut c = quinn::ServerConfig::with_crypto(Arc::new(quic));
    c.transport_config(transport());
    c.max_incoming(32);
    Ok(c)
}

/// Whether a stored identity still works.
pub(crate) fn usable(id: &Identity) -> bool {
    server_config(id).is_ok()
}

/// Accepts a server by its fingerprint instead of by a certificate
/// authority. Without a known fingerprint (a typed address) any is taken.
#[derive(Debug)]
struct ByFingerprint {
    expected: Option<Fingerprint>,
    provider: Arc<rustls::crypto::CryptoProvider>,
}

impl rustls::client::danger::ServerCertVerifier for ByFingerprint {
    fn verify_server_cert(
        &self,
        cert: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        match self.expected {
            Some(f) if f != fingerprint_of(cert) => Err(rustls::Error::InvalidCertificate(
                rustls::CertificateError::ApplicationVerificationFailure,
            )),
            _ => Ok(rustls::client::danger::ServerCertVerified::assertion()),
        }
    }

    fn verify_tls12_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            m,
            c,
            d,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            m,
            c,
            d,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

fn client_config(expected: Option<Fingerprint>) -> Result<quinn::ClientConfig, String> {
    let provider = provider();
    let mut tls = rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| e.to_string())?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(ByFingerprint { expected, provider }))
        .with_no_client_auth();
    tls.alpn_protocols = vec![ALPN.to_vec()];
    let quic = QuicClientConfig::try_from(tls).map_err(|e| e.to_string())?;
    let mut c = quinn::ClientConfig::new(Arc::new(quic));
    c.transport_config(transport());
    Ok(c)
}

fn runtime() -> std::io::Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
}

fn link() -> (
    QuicLink,
    mpsc::UnboundedReceiver<Out>,
    mpsc::Sender<LinkEvent>,
) {
    let (out, out_rx) = mpsc::unbounded_channel();
    let (in_tx, inbox) = mpsc::channel(INBOX);
    let l = QuicLink {
        out,
        inbox,
        closed: false,
        server: Arc::default(),
        connection: Arc::default(),
        conn: Arc::default(),
        from: None,
        queued: Arc::default(),
        end: Arc::default(),
        life: Arc::default(),
    };
    (l, out_rx, in_tx)
}

/// Why a connection ended, for the player: what the other side said, or
/// nothing when it was simply lost.
fn why(e: &quinn::ConnectionError) -> String {
    match e {
        quinn::ConnectionError::ApplicationClosed(c) => {
            String::from_utf8_lossy(&c.reason).into_owned()
        }
        _ => String::new(),
    }
}

async fn write(s: &mut quinn::SendStream, data: &[u8]) -> bool {
    let head = (data.len() as u32).to_le_bytes();
    s.write_all(&head).await.is_ok() && s.write_all(data).await.is_ok()
}

async fn read(s: &mut quinn::RecvStream) -> Option<Vec<u8>> {
    let mut head = [0; 4];
    s.read_exact(&mut head).await.ok()?;
    let n = u32::from_le_bytes(head) as usize;
    if n > MAX_MESSAGE {
        return None;
    }
    let mut data = vec![0; n];
    s.read_exact(&mut data).await.ok()?;
    Some(data)
}

/// Made from the connection's own secret keys (TLS exporter), so two
/// connections never have the same.
fn number_of(conn: &quinn::Connection) -> Option<[u8; 32]> {
    let mut out = [0; 32];
    conn.export_keying_material(&mut out, b"EXPORTER-subspace-eternal-join", b"")
        .ok()?;
    Some(out)
}

/// Send big things, behind everything else and never more at once than the
/// way takes without getting slower.
async fn send_big(
    conn: &quinn::Connection,
    mut all: mpsc::UnboundedReceiver<Vec<u8>>,
    queued: &AtomicUsize,
) {
    let mut stream = None;
    let mut best = Duration::MAX;
    let mut most = 1;
    let mut going = std::collections::VecDeque::new();
    while let Some(data) = all.recv().await {
        if stream.is_none() {
            let Ok((s, heard)) = conn.open_bi().await else {
                return;
            };
            let _ = s.set_priority(-1);
            stream = Some((s, heard));
        }
        let Some((s, heard)) = &mut stream else {
            return;
        };
        let mut all = (data.len() as u32).to_le_bytes().to_vec();
        all.extend(&data);
        for part in all.chunks(PART) {
            while going.len() >= most {
                if heard.read_exact(&mut [0]).await.is_err() {
                    return;
                }
                let sent: tokio::time::Instant = going.pop_front().expect("one is going");
                let took = sent.elapsed();
                best = best.min(took);
                most = if took > best + SLOWER {
                    (most / 2).max(1)
                } else {
                    (most + 1).min(MOST_PARTS)
                };
            }
            if s.write_all(part).await.is_err() {
                return;
            }
            going.push_back(tokio::time::Instant::now());
        }
        queued.fetch_sub(data.len(), Relaxed);
    }
}

/// A big thing that [`send_big`] sends; says so of each part that came.
async fn read_big(s: &mut quinn::RecvStream, heard: &mut quinn::SendStream) -> Option<Vec<u8>> {
    let mut all = vec![0; 4];
    s.read_exact(&mut all).await.ok()?;
    let n = u32::from_le_bytes(all[..].try_into().ok()?) as usize;
    if n > MAX_MESSAGE {
        return None;
    }
    while all.len() < n + 4 {
        let at = all.len();
        let to = ((at / PART + 1) * PART).min(n + 4);
        all.resize(to, 0);
        s.read_exact(&mut all[at..]).await.ok()?;
        heard.write_all(&[0]).await.ok()?;
    }
    if n == 0 {
        heard.write_all(&[0]).await.ok()?;
    }
    all.drain(..4);
    Some(all)
}

/// Carry messages between one connection and its [`QuicLink`] until either
/// ends.
async fn carry(
    conn: quinn::Connection,
    mut tx: quinn::SendStream,
    mut rx: quinn::RecvStream,
    mut out: mpsc::UnboundedReceiver<Out>,
    inbox: mpsc::Sender<LinkEvent>,
    (queued, end): (Arc<AtomicUsize>, Arc<End>),
) {
    // Somebody who doesn't read can't keep us from closing.
    let overdue = async {
        end.now.notified().await;
        tokio::time::sleep(GOODBYE).await;
        let why = end.why.get().map_or("", |w| w);
        conn.close(0u8.into(), why.as_bytes());
    };
    let from_stream = async {
        while let Some(m) = read(&mut rx).await {
            if inbox.send(LinkEvent::Message(m)).await.is_err() {
                return;
            }
        }
        // Too long a message, or the stream ended: wait for the reason, or
        // end it ourselves.
        if tokio::time::timeout(Duration::from_secs(1), conn.closed())
            .await
            .is_err()
        {
            conn.close(2u8.into(), b"");
        }
    };
    let from_datagrams = async {
        while let Ok(d) = conn.read_datagram().await {
            // The game is behind: positions grow stale anyway.
            let _ = inbox.try_send(LinkEvent::Message(d.to_vec()));
        }
    };
    // Each shot on a stream of its own: a lost one holds up nothing.
    let from_alone = async {
        let mut coming = tokio::task::JoinSet::new();
        loop {
            tokio::select! {
                Some(_) = coming.join_next() => {}
                s = conn.accept_uni() => {
                    let Ok(mut s) = s else { break };
                    let inbox = inbox.clone();
                    coming.spawn(async move {
                        if let Ok(m) = s.read_to_end(MAX_ALONE).await {
                            let _ = inbox.try_send(LinkEvent::Message(m));
                        }
                    });
                }
            }
        }
    };
    let from_bulk = async {
        while let Ok((mut heard, mut s)) = conn.accept_bi().await {
            while let Some(m) = read_big(&mut s, &mut heard).await {
                if inbox.send(LinkEvent::Message(m)).await.is_err() {
                    return;
                }
            }
        }
    };
    let (big, big_rx) = mpsc::unbounded_channel();
    let bulk = send_big(&conn, big_rx, &queued);
    let sending = async {
        while let Some(o) = out.recv().await {
            let size = match &o {
                Out::Send(_, data) | Out::Alone(data) | Out::Bulk(data) => data.len(),
                Out::Close(_) => 0,
            };
            match o {
                Out::Send(false, data)
                    if conn.max_datagram_size().is_some_and(|m| data.len() <= m) =>
                {
                    let _ = conn.send_datagram(data.into());
                }
                Out::Send(_, data) => {
                    if !write(&mut tx, &data).await {
                        break;
                    }
                }
                Out::Bulk(data) => {
                    let _ = big.send(data);
                    continue;
                }
                Out::Alone(data) => {
                    let (conn, queued) = (conn.clone(), queued.clone());
                    tokio::spawn(async move {
                        // (It waits here if very many are on their way.)
                        if let Ok(mut s) = conn.open_uni().await {
                            if s.write_all(&data).await.is_ok() {
                                let _ = s.finish();
                            }
                        }
                        queued.fetch_sub(size, Relaxed);
                    });
                    continue;
                }
                Out::Close(reason) => {
                    // What was sent before still arrives.
                    let _ = tx.finish();
                    let _ = tokio::time::timeout(Duration::from_millis(500), tx.stopped()).await;
                    conn.close(0u8.into(), reason.as_bytes());
                    break;
                }
            }
            queued.fetch_sub(size, Relaxed);
        }
        // The game dropped the link without a word.
        conn.close(0u8.into(), b"");
    };
    tokio::join!(
        from_stream,
        from_datagrams,
        from_alone,
        from_bulk,
        sending_until(sending, &conn),
        sending_until(bulk, &conn),
        sending_until(overdue, &conn)
    );
    let reason = conn.close_reason().as_ref().map_or_else(String::new, why);
    let _ = inbox.send(LinkEvent::Closed(reason)).await;
}

/// `sending`, given up once the connection is over.
async fn sending_until(sending: impl std::future::Future<Output = ()>, conn: &quinn::Connection) {
    tokio::select! {
        () = sending => {}
        _ = conn.closed() => {}
    }
}

/// A socket on `port` for both kinds of internet address, or for the older
/// kind only where the computer has no other.
fn listen(port: u16) -> std::io::Result<std::net::UdpSocket> {
    use socket2::{Domain, Protocol, Socket, Type};
    let both = || -> std::io::Result<Socket> {
        let s = Socket::new(Domain::IPV6, Type::DGRAM, Some(Protocol::UDP))?;
        // (Windows gives 64 KB, which a full zone fills in a moment.)
        let _ = s.set_recv_buffer_size(ARRIVING);
        s.set_only_v6(false)?;
        Ok(s)
    };
    // The older kind's port must be free too: on Windows somebody else may
    // have it and the wider socket be given out all the same.
    let old = std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port))?;
    let Ok(wide) = both() else { return Ok(old) };
    drop(old);
    let any: SocketAddr = (Ipv6Addr::UNSPECIFIED, port).into();
    use std::io::ErrorKind::{AddrInUse, PermissionDenied};
    match wide.bind(&any.into()) {
        Ok(()) => Ok(wide.into()),
        // (And the other way round: Windows gives the older kind out though
        // another server has both. Its players would come to either.)
        Err(e) if matches!(e.kind(), AddrInUse | PermissionDenied) => Err(e),
        Err(_) => std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)),
    }
}

/// Nobody listens there.
pub fn is_free(port: u16) -> bool {
    listen(port).is_ok()
}

/// Listens for players.
pub struct Server {
    port: u16,
    waiting: mpsc::Receiver<QuicLink>,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Server {
    /// Listen on the first free port from `first` on.
    pub fn start(id: &Identity, first: u16) -> Result<Server, String> {
        Server::run(id, first, MOST_CONNECTIONS, true)
    }

    /// The same, for so many connections at most.
    /// Whose address changes has to connect again: `Link::from` holds.
    pub fn start_for(id: &Identity, first: u16, most: usize) -> Result<Server, String> {
        Server::run(id, first, most, false)
    }

    fn run(id: &Identity, first: u16, most: usize, moves: bool) -> Result<Server, String> {
        let mut config = server_config(id)?;
        config.migration(moves);
        let mut last = String::new();
        let mut found = None;
        for port in first..=first.saturating_add(PORTS - 1) {
            match listen(port) {
                Ok(s) => {
                    found = Some((s, port));
                    break;
                }
                Err(e) => last = e.to_string(),
            }
        }
        let (socket, port) =
            found.ok_or(format!("no network port is free from {first} on ({last})"))?;
        let (wait_tx, waiting) = mpsc::channel(16);
        let (stop, stopped) = tokio::sync::oneshot::channel();
        let rt = runtime().map_err(|e| e.to_string())?;
        let endpoint = {
            let _inside = rt.enter();
            quinn::Endpoint::new(
                quinn::EndpointConfig::default(),
                Some(config),
                socket,
                Arc::new(quinn::TokioRuntime),
            )
            .map_err(|e| format!("the network can't be used ({e})"))?
        };
        let thread = std::thread::Builder::new()
            .name(format!("lan-server-{port}"))
            .spawn(move || rt.block_on(serve(endpoint, wait_tx, stopped, most)))
            .map_err(|e| e.to_string())?;
        Ok(Server {
            port,
            waiting,
            stop: Some(stop),
            thread: Some(thread),
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Acceptor for Server {
    fn accept(&mut self) -> Option<Box<dyn Link>> {
        let l = self.waiting.try_recv().ok()?;
        Some(Box::new(l))
    }
}

/// Waits (briefly) until everybody has been told why it ended.
impl Drop for Server {
    fn drop(&mut self) {
        if let Some(s) = self.stop.take() {
            let _ = s.send(());
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Who is connected, by address, and how many may be.
struct Places(
    std::sync::Mutex<std::collections::HashMap<IpAddr, usize>>,
    usize,
);

/// Somebody's address as he is counted: a home has a whole range of the
/// newer kind.
pub fn one_home(a: IpAddr) -> IpAddr {
    match a.to_canonical() {
        IpAddr::V6(a) if !a.is_loopback() => {
            let s = a.segments();
            Ipv6Addr::new(s[0], s[1], s[2], s[3], 0, 0, 0, 0).into()
        }
        a => a,
    }
}

/// One connection's place, until it is dropped.
struct Place(Arc<Places>, IpAddr);

impl Places {
    fn take(all: &Arc<Places>, from: IpAddr) -> Option<Place> {
        let from = one_home(from);
        let mut m = all.0.lock().unwrap_or_else(|e| e.into_inner());
        let own = from.is_loopback();
        let most = all.1 + if own { OWN } else { 0 };
        let full = m.values().sum::<usize>() >= most;
        if full || !own && m.get(&from).is_some_and(|n| *n >= FROM_ONE) {
            return None;
        }
        *m.entry(from).or_default() += 1;
        Some(Place(all.clone(), from))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut m = self.0 .0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(n) = m.get_mut(&self.1) {
            *n -= 1;
            if *n == 0 {
                m.remove(&self.1);
            }
        }
    }
}

async fn serve(
    endpoint: quinn::Endpoint,
    waiting: mpsc::Sender<QuicLink>,
    mut stopped: tokio::sync::oneshot::Receiver<()>,
    most: usize,
) {
    let mut carrying = tokio::task::JoinSet::new();
    let places = Arc::new(Places(Default::default(), most));
    loop {
        tokio::select! {
            _ = &mut stopped => break,
            Some(_) = carrying.join_next() => {}
            incoming = endpoint.accept() => {
                let Some(incoming) = incoming else { break };
                // First he shows that he is where he says: a made-up
                // address must not take anybody's place.
                if !incoming.remote_address_validated() {
                    let _ = incoming.retry();
                    continue;
                }
                let Some(place) = Places::take(&places, incoming.remote_address().ip()) else {
                    incoming.refuse();
                    continue;
                };
                let waiting = waiting.clone();
                carrying.spawn(async move {
                    let _place = place;
                    let hello = async {
                        let conn = incoming.await.ok()?;
                        let (tx, rx) = conn.accept_bi().await.ok()?;
                        Some((conn, tx, rx))
                    };
                    // Somebody who connects and says nothing is let go.
                    let Ok(Some((conn, tx, rx))) =
                        tokio::time::timeout(Duration::from_secs(10), hello).await
                    else {
                        return;
                    };
                    let (mut l, out, inbox) = link();
                    l.from = Some(conn.remote_address());
                    let queued = (l.queued.clone(), l.end.clone());
                    if let Some(n) = number_of(&conn) {
                        let _ = l.connection.set(n);
                    }
                    let _ = l.conn.set(conn.clone());
                    if waiting.send(l).await.is_ok() {
                        carry(conn, tx, rx, out, inbox, queued).await;
                    }
                });
            }
        }
    }
    // Let the goodbyes go out, then close whatever is left.
    let _ = tokio::time::timeout(Duration::from_millis(700), async {
        while carrying.join_next().await.is_some() {}
    })
    .await;
    endpoint.close(0u8.into(), b"");
    let _ = tokio::time::timeout(Duration::from_millis(500), endpoint.wait_idle()).await;
}

/// Where to connect: an address, or a computer's name to look up.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    At(SocketAddr),
    Name(String, u16),
}

impl Target {
    /// "203.0.113.7", "203.0.113.7:7650", "[2001:db8::1]:7650" or a name,
    /// with a port or without (`port` then).
    pub fn read(text: &str, port: u16) -> Result<Target, String> {
        let t = text.trim();
        let bad = || {
            format!("\"{t}\" isn't an address. It looks like 192.168.1.20 or 192.168.1.20:{port}.")
        };
        if t.is_empty() {
            return Err(bad());
        }
        if let Ok(a) = t.parse::<SocketAddr>() {
            return Ok(Target::At(a));
        }
        if let Ok(a) = t.trim_matches(['[', ']']).parse::<IpAddr>() {
            return Ok(Target::At((a, port).into()));
        }
        let (name, port) = match t.rsplit_once(':') {
            Some((n, p)) => (n, p.parse().map_err(|_| bad())?),
            None => (t, port),
        };
        // An address with something missing or mistyped isn't a name.
        let fits = |c: char| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_';
        if !name.contains(|c: char| c.is_ascii_alphabetic()) || !name.chars().all(fits) {
            return Err(bad());
        }
        Ok(Target::Name(name.to_owned(), port))
    }

    pub fn port(&self) -> u16 {
        match self {
            Target::At(a) => a.port(),
            Target::Name(_, p) => *p,
        }
    }

    /// As one types it; [`Target::read`] reads it back.
    pub fn text(&self) -> String {
        match self {
            Target::At(a) => a.to_string(),
            Target::Name(n, p) => format!("{n}:{p}"),
        }
    }
}

impl From<SocketAddr> for Target {
    fn from(a: SocketAddr) -> Self {
        Target::At(a)
    }
}

/// Connect to a server. Returns at once: what goes wrong comes out of the
/// link as [`LinkEvent::Closed`], in words for the player.
pub fn connect(to: impl Into<Target>, expected: Option<Fingerprint>) -> Result<QuicLink, String> {
    connect_to(to.into(), expected, Reach::Anywhere)
}

/// Where a connection may lead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Anywhere,
    /// Not into this computer's own home: a stranger named the address.
    Outside,
}

/// Whether an address is of a home's own network, or this computer.
pub fn is_home(a: IpAddr) -> bool {
    match a.to_canonical() {
        IpAddr::V4(a) => a.is_private() || a.is_loopback() || a.is_link_local(),
        IpAddr::V6(a) => a.is_loopback() || a.is_unique_local() || a.is_unicast_link_local(),
    }
}

/// Whether anybody on the internet can go to this address.
pub fn is_outside(a: IpAddr) -> bool {
    let a = a.to_canonical();
    let odd = match a {
        IpAddr::V4(a) => {
            let [x, y, ..] = a.octets();
            // (100.64 on: many homes behind one provider's address.)
            a.is_broadcast() || x == 0 || x == 100 && (64..128).contains(&y)
        }
        IpAddr::V6(_) => false,
    };
    !(is_home(a) || odd || a.is_multicast() || a.is_unspecified())
}

pub fn connect_to(
    to: Target,
    expected: Option<Fingerprint>,
    reach: Reach,
) -> Result<QuicLink, String> {
    let config = client_config(expected)?;
    let (l, out, inbox) = link();
    let rt = runtime().map_err(|e| e.to_string())?;
    let (server, queued) = (l.server.clone(), (l.queued.clone(), l.end.clone()));
    let (number, stands) = (l.connection.clone(), l.conn.clone());
    let end = l.end.clone();
    std::thread::Builder::new()
        .name("lan-client".into())
        .spawn(move || {
            rt.block_on(async {
                // (Nobody waits for it any more: no need to go on trying.)
                let opened = tokio::select! {
                    o = open(to, config, reach) => o,
                    () = end.now.notified() => return,
                };
                match opened {
                    Ok((endpoint, conn, tx, rx)) => {
                        if let Some(n) = number_of(&conn) {
                            let _ = number.set(n);
                        }
                        let _ = stands.set(conn.clone());
                        let certs = (conn.peer_identity())
                            .and_then(|c| c.downcast::<Vec<CertificateDer<'static>>>().ok());
                        if let Some(c) = certs.as_ref().and_then(|c| c.first()) {
                            let _ = server.set(fingerprint_of(c));
                        }
                        carry(conn, tx, rx, out, inbox, queued).await;
                        let _ =
                            tokio::time::timeout(Duration::from_millis(500), endpoint.wait_idle())
                                .await;
                    }
                    Err(e) => {
                        let _ = inbox.send(LinkEvent::Closed(e)).await;
                    }
                }
            });
        })
        .map_err(|e| e.to_string())?;
    Ok(l)
}

async fn open(
    to: Target,
    config: quinn::ClientConfig,
    reach: Reach,
) -> Result<
    (
        quinn::Endpoint,
        quinn::Connection,
        quinn::SendStream,
        quinn::RecvStream,
    ),
    String,
> {
    const NO_ANSWER: &str = "No answer from the host. Is its game still running, and did its \
                             Windows firewall allow it?";
    let to = match to {
        Target::At(a) => a,
        // (Slow when there is no such computer: never on the game's thread.)
        Target::Name(name, port) => tokio::time::timeout(
            Duration::from_secs(8),
            tokio::net::lookup_host((name.as_str(), port)),
        )
        .await
        .ok()
        .and_then(Result::ok)
        .and_then(|l| {
            let all: Vec<SocketAddr> = l.collect();
            let old = all.iter().find(|a| a.is_ipv4());
            old.or(all.first()).copied()
        })
        .ok_or_else(|| {
            format!("Nothing is called \"{name}\". Is every letter, dot and dash right?")
        })?,
    };
    if reach == Reach::Outside && !is_outside(to.ip()) {
        return Err("That address leads into a home, not to the internet.".into());
    }
    let any: SocketAddr = match to {
        SocketAddr::V4(_) => (Ipv4Addr::UNSPECIFIED, 0).into(),
        SocketAddr::V6(_) => (Ipv6Addr::UNSPECIFIED, 0).into(),
    };
    let mut endpoint =
        quinn::Endpoint::client(any).map_err(|e| format!("The network can't be used: {e}"))?;
    endpoint.set_default_client_config(config);
    let connecting = endpoint
        .connect(to, "subspace-eternal")
        .map_err(|e| format!("That address can't be used: {e}"))?;
    let conn = tokio::time::timeout(Duration::from_secs(8), connecting)
        .await
        .map_err(|_| NO_ANSWER.to_owned())?
        .map_err(|e| match &e {
            quinn::ConnectionError::TimedOut => NO_ANSWER.to_owned(),
            quinn::ConnectionError::ApplicationClosed(_) => why(&e),
            quinn::ConnectionError::ConnectionClosed(c)
                if c.error_code == quinn::TransportErrorCode::CONNECTION_REFUSED =>
            {
                "Too many are connected to this zone right now. Try again later.".to_owned()
            }
            quinn::ConnectionError::TransportError(t) if t.to_string().contains("certificate") => {
                "Another server answered than the one in the list. Try again.".to_owned()
            }
            _ => format!("Couldn't connect: {e}"),
        })?;
    let (tx, rx) = conn
        .open_bi()
        .await
        .map_err(|e| format!("Couldn't connect: {e}"))?;
    Ok((endpoint, conn, tx, rx))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn wait<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(t) = f() {
                return t;
            }
            assert!(Instant::now() < end, "waited too long for {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn at(port: u16) -> SocketAddr {
        (Ipv4Addr::LOCALHOST, port).into()
    }

    fn joined(first: u16) -> (Server, Box<dyn Link>, QuicLink) {
        let id = Identity::make().unwrap();
        let mut s = Server::start(&id, first).unwrap();
        let mut c = connect(at(s.port()), Some(id.fingerprint())).unwrap();
        c.send(true, vec![1]);
        let l = wait("the player", || s.accept());
        (s, l, c)
    }

    #[test]
    fn both_kinds_of_address_connect() {
        let id = Identity::make().unwrap();
        let mut s = Server::start(&id, 47950).unwrap();
        let mut kinds = vec![at(s.port())];
        // (Not every computer has the newer kind.)
        if std::net::UdpSocket::bind((Ipv6Addr::LOCALHOST, 0)).is_ok() {
            kinds.push((Ipv6Addr::LOCALHOST, s.port()).into());
        }
        for to in kinds {
            let mut c = connect(to, Some(id.fingerprint())).unwrap();
            c.send(true, vec![7]);
            let mut l = wait("the player", || s.accept());
            assert_eq!(wait("hello", || l.poll()), LinkEvent::Message(vec![7]));
        }
    }

    /// A line of `rate` bytes a second to the player, 20 ms each way, with a
    /// queue of 64 KB, as a home's has.
    fn slow_line(to: u16, rate: f64) -> u16 {
        type Queue = std::collections::VecDeque<(Instant, SocketAddr, Vec<u8>)>;
        let s = std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = s.local_addr().unwrap().port();
        s.set_read_timeout(Some(Duration::from_millis(1))).unwrap();
        std::thread::spawn(move || {
            let way = Duration::from_millis(20);
            let (mut down, mut up) = (Queue::new(), Queue::new());
            let (mut who, mut free, mut b) = (None, Instant::now(), [0; 2000]);
            let end = Instant::now() + Duration::from_secs(30);
            while Instant::now() < end {
                if let Ok((n, from)) = s.recv_from(&mut b) {
                    let now = Instant::now();
                    if from.port() != to {
                        who = Some(from);
                        up.push_back((now + way, at(to), b[..n].to_vec()));
                    } else if let Some(who) = who {
                        free = free.max(now);
                        if (free - now).as_secs_f64() * rate < 65_536.0 {
                            free += Duration::from_secs_f64(n as f64 / rate);
                            down.push_back((free + way, who, b[..n].to_vec()));
                        }
                    }
                }
                for q in [&mut down, &mut up] {
                    while q.front().is_some_and(|x| x.0 <= Instant::now()) {
                        let (_, to, data) = q.pop_front().unwrap();
                        let _ = s.send_to(&data, to);
                    }
                }
            }
        });
        port
    }

    /// The copy of a record doesn't hold up the game (2027-01-02: a death took
    /// five seconds).
    #[test]
    fn big_things_go_behind_the_game() {
        let id = Identity::make().unwrap();
        let mut s = Server::start(&id, 48220).unwrap();
        let line = slow_line(s.port(), 250_000.0);
        let mut c = connect(at(line), Some(id.fingerprint())).unwrap();
        c.send(true, vec![1]);
        let mut l = wait("the player", || s.accept());
        let start = Instant::now();
        let mut took: [Vec<u128>; 3] = Default::default();
        let (mut next, mut given, mut got) = (Duration::ZERO, 0u32, 0u32);
        while start.elapsed() < Duration::from_secs(8) {
            while l.poll().is_some() {}
            if l.queued() <= 4 * 32 * 1024 {
                let mut big = vec![9; 32 * 1024];
                big[..4].copy_from_slice(&given.to_le_bytes());
                l.send_bulk(big);
                given += 1;
            }
            if start.elapsed() >= next {
                next += Duration::from_millis(50);
                for k in 0..3u8 {
                    let mut m = vec![k];
                    m.extend(start.elapsed().as_micros().to_le_bytes());
                    match k {
                        2 => l.send_alone(m),
                        k => l.send(k == 0, m),
                    }
                }
            }
            while let Some(LinkEvent::Message(m)) = c.poll() {
                if m.len() == 17 {
                    let sent = u128::from_le_bytes(m[1..].try_into().unwrap());
                    took[m[0] as usize].push((start.elapsed().as_micros() - sent) / 1000);
                } else {
                    assert_eq!(m[..4], got.to_le_bytes(), "in order");
                    got += 1;
                }
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        println!("{} KB in 8 s", got * 32);
        for (name, v) in ["death", "position", "shot"].iter().zip(&mut took) {
            v.sort();
            let (middle, late) = (v[v.len() / 2], v[v.len() * 95 / 100]);
            println!(
                "{name}: {middle} ms, 1 in 20 over {late} ms, {} came",
                v.len()
            );
            assert!(v.len() > 120 && middle < 120 && late < 400);
        }
        // It doesn't starve either.
        assert!(got * 32 > 500, "{} KB", got * 32);
    }

    #[test]
    fn a_port_in_use_is_left_alone() {
        // Of the older kind only, as another program may have it.
        let taken = std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 48050)).unwrap();
        let s = Server::start(&Identity::make().unwrap(), 48050).unwrap();
        assert_eq!(s.port(), 48051);
        drop(taken);
    }

    #[test]
    fn messages_both_ways_and_the_reason_at_the_end() {
        let (_s, mut l, mut c) = joined(47650);
        assert_eq!(
            wait("hello", || l.poll()),
            LinkEvent::Message(vec![1]),
            "the first message arrives"
        );
        let big: Vec<u8> = (0..60_000u32).map(|i| i as u8).collect();
        l.send(true, big.clone());
        assert_eq!(wait("the big one", || c.poll()), LinkEvent::Message(big));
        l.send(false, vec![7]);
        assert_eq!(wait("a datagram", || c.poll()), LinkEvent::Message(vec![7]));
        c.send(false, vec![8]);
        assert_eq!(wait("a datagram", || l.poll()), LinkEvent::Message(vec![8]));
        l.send(true, vec![9]);
        l.close("The host shut down this LAN beacon.");
        assert_eq!(
            wait("the last one", || c.poll()),
            LinkEvent::Message(vec![9])
        );
        assert_eq!(
            wait("goodbye", || c.poll()),
            LinkEvent::Closed("The host shut down this LAN beacon.".into())
        );
        assert_eq!(c.poll(), None);
    }

    #[test]
    fn a_dropped_link_ends_the_other_side() {
        let (_s, mut l, c) = joined(47750);
        assert_eq!(wait("hello", || l.poll()), LinkEvent::Message(vec![1]));
        drop(c);
        assert_eq!(
            wait("the end", || l.poll()),
            LinkEvent::Closed(String::new())
        );
    }

    #[test]
    fn the_wrong_server_is_refused_and_ports_move_on() {
        let id = Identity::make().unwrap();
        let a = Server::start(&id, 47850).unwrap();
        let b = Server::start(&id, 47850).unwrap();
        assert_ne!(a.port(), b.port());
        let mut c = connect(at(a.port()), Some([0; 32])).unwrap();
        let LinkEvent::Closed(e) = wait("refusal", || c.poll()) else {
            panic!("connected to the wrong server");
        };
        assert!(e.contains("Another server"), "{e}");
    }

    /// Nobody alone takes every place, and this computer always gets in.
    #[test]
    fn places_are_shared() {
        let all = Arc::new(Places(Default::default(), MOST_CONNECTIONS));
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        let (a, own) = (ip("203.0.113.7"), ip("127.0.0.1"));
        let mut his: Vec<_> = (0..40).filter_map(|_| Places::take(&all, a)).collect();
        assert_eq!(his.len(), FROM_ONE);
        // (The same one, as a listener for both kinds sees him.)
        assert!(Places::take(&all, ip("::ffff:203.0.113.7")).is_none());
        his.pop();
        assert!(Places::take(&all, a).is_some());
        // One home's many addresses of the newer kind.
        let many: Vec<_> = (0..40)
            .filter_map(|i| Places::take(&all, ip(&format!("2001:db8:1:2::{i:x}"))))
            .collect();
        assert_eq!(many.len(), FROM_ONE);
        let others: Vec<_> = (1..250)
            .filter_map(|i| Places::take(&all, ip(&format!("198.51.100.{i}"))))
            .collect();
        assert_eq!(his.len() + many.len() + others.len(), MOST_CONNECTIONS);
        let ours: Vec<_> = (0..20).filter_map(|_| Places::take(&all, own)).collect();
        assert_eq!(ours.len(), OWN);
        drop((his, many, others, ours));
        assert!(all.0.lock().unwrap().is_empty());
    }

    /// Somebody who doesn't read is let go all the same, and what may get
    /// lost doesn't pile up for him.
    #[test]
    fn who_doesnt_read_cant_hold_us() {
        let (_s, mut l, mut c) = joined(48150);
        for _ in 0..3000 {
            l.send(true, vec![7; 4000]);
        }
        let before = l.queued();
        assert!(before > LOOSE);
        for _ in 0..1000 {
            l.send(false, vec![7; 1000]);
        }
        assert!(l.queued() <= before);
        l.close("Too slow.");
        std::thread::sleep(GOODBYE + Duration::from_secs(1));
        let mut got = 0;
        let end = wait("the end", || loop {
            match c.poll()? {
                LinkEvent::Message(_) => got += 1,
                e => return Some(e),
            }
        });
        assert_eq!(end, LinkEvent::Closed("Too slow.".into()));
        assert!(got < 3000, "{got}");
    }

    #[test]
    fn addresses_are_read_and_told_apart() {
        for (t, back) in [
            ("203.0.113.7", "203.0.113.7:7650"),
            (" 203.0.113.7:99 ", "203.0.113.7:99"),
            ("2001:db8::1", "[2001:db8::1]:7650"),
            ("[2001:db8::1]:8", "[2001:db8::1]:8"),
            ("play.example.com", "play.example.com:7650"),
            ("a-b.ply.gg:41234", "a-b.ply.gg:41234"),
        ] {
            let a = Target::read(t, 7650).unwrap();
            assert_eq!(a.text(), back);
            assert_eq!(Target::read(&a.text(), 1), Ok(a));
        }
        for t in [
            "",
            "1.2.3",
            "a:b",
            "http://x.com",
            "x y",
            "x:99999",
            "2001:db8:::1",
        ] {
            assert!(Target::read(t, 7650).is_err(), "{t}");
        }
        for (a, home, out) in [
            ("127.0.0.1", true, false),
            ("192.168.1.9", true, false),
            ("100.70.1.1", false, false),
            ("::1", true, false),
            ("fd00::1", true, false),
            ("::ffff:10.0.0.1", true, false),
            ("0.0.0.0", false, false),
            ("255.255.255.255", false, false),
            ("224.0.0.1", false, false),
            ("203.0.113.7", false, true),
            ("2001:db8::1", false, true),
        ] {
            let a: IpAddr = a.parse().unwrap();
            assert_eq!((is_home(a), is_outside(a)), (home, out), "{a}");
        }
    }

    /// Who was sent by a stranger's word gets nowhere at home.
    #[test]
    fn a_strangers_address_cant_lead_home() {
        let id = Identity::make().unwrap();
        let mut s = Server::start(&id, 48250).unwrap();
        for to in [
            Target::At(at(s.port())),
            Target::Name("localhost".into(), s.port()),
        ] {
            let mut c = connect_to(to, None, Reach::Outside).unwrap();
            let LinkEvent::Closed(e) = wait("refusal", || c.poll()) else {
                panic!("it connected");
            };
            assert!(e.contains("into a home"), "{e}");
        }
        assert!(s.accept().is_none());
    }

    /// Given up before it stood: nothing goes on in the background.
    #[test]
    fn a_dropped_try_ends_at_once() {
        let silent = std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let c = connect(at(silent.local_addr().unwrap().port()), None).unwrap();
        let there = c.queued.clone();
        std::thread::sleep(Duration::from_millis(100));
        drop(c);
        // (Its thread holds the other end of this.)
        wait("the end", || (Arc::strong_count(&there) == 1).then_some(()));
    }

    #[test]
    fn the_last_port_can_be_used() {
        // (Unless some other program has it just now.)
        let Ok(s) = listen(65535) else { return };
        drop(s);
        let id = Identity::make().unwrap();
        assert_eq!(Server::start(&id, 65535).unwrap().port(), 65535);
    }

    #[test]
    fn junk_on_the_port_does_no_harm() {
        let id = Identity::make().unwrap();
        let mut s = Server::start(&id, 47950).unwrap();
        let junk = std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let mut r = crate::memory::Rng(9);
        for n in 0..500usize {
            let b: Vec<u8> = (0..n % 1300).map(|_| r.below(256) as u8).collect();
            let _ = junk.send_to(&b, at(s.port()));
        }
        let mut c = connect(at(s.port()), None).unwrap();
        c.send(true, vec![5]);
        let mut l = wait("the player", || s.accept());
        assert_eq!(wait("hello", || l.poll()), LinkEvent::Message(vec![5]));
    }

    #[test]
    fn stopping_the_server_is_quick_and_delivers_goodbyes() {
        let (s, mut l, mut c) = joined(48050);
        l.close("bye");
        let t = Instant::now();
        drop(s);
        assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
        assert_eq!(
            wait("goodbye", || c.poll()),
            LinkEvent::Closed("bye".into())
        );
    }

    #[test]
    fn names_are_looked_up() {
        let id = Identity::make().unwrap();
        let mut s = Server::start(&id, 48150).unwrap();
        let mut c = connect(Target::Name("localhost".into(), s.port()), None).unwrap();
        c.send(true, vec![5]);
        wait("the player", || s.accept());
        let mut c = connect(Target::Name("no such computer".into(), 1), None).unwrap();
        let LinkEvent::Closed(e) = wait("refusal", || c.poll()) else {
            panic!()
        };
        assert!(e.contains("no such computer"), "{e}");
    }

    /// Not a test: what a far connection does to us. Run with
    /// `cargo test --release -p net far_away -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement"]
    #[allow(clippy::type_complexity)]
    fn far_away() {
        use std::cmp::Reverse;
        use std::collections::BinaryHeap;
        for (delay, jitter, loss) in [(70u64, 0u64, 0u32), (70, 20, 0), (70, 20, 2), (70, 40, 5)] {
            let id = Identity::make().unwrap();
            let mut s = Server::start(&id, 48350).unwrap();
            let to = at(s.port());
            let way = std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
            let far = way.local_addr().unwrap();
            way.set_read_timeout(Some(Duration::from_millis(1)))
                .unwrap();
            let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let (st, bytes) = (stop.clone(), Arc::new(AtomicUsize::new(0)));
            let packets = Arc::new(AtomicUsize::new(0));
            let (by, pk) = (bytes.clone(), packets.clone());
            let t = std::thread::spawn(move || {
                let mut rng = crate::memory::Rng(5);
                let mut held: BinaryHeap<Reverse<(Instant, usize, Vec<u8>, SocketAddr)>> =
                    Default::default();
                let (mut who, mut n, mut b) = (None, 0, [0; 2000]);
                while !st.load(Relaxed) {
                    if let Ok((len, from)) = way.recv_from(&mut b) {
                        let dest = if from == to {
                            who
                        } else {
                            who = Some(from);
                            Some(to)
                        };
                        if from == to {
                            by.fetch_add(len + 28, Relaxed);
                            pk.fetch_add(1, Relaxed);
                        }
                        if let Some(d) = dest {
                            if rng.below(100) >= loss {
                                n += 1;
                                let ms = delay + u64::from(rng.below(jitter as u32 + 1));
                                held.push(Reverse((
                                    Instant::now() + Duration::from_millis(ms),
                                    n,
                                    b[..len].to_vec(),
                                    d,
                                )));
                            }
                        }
                    }
                    while held.peek().is_some_and(|h| h.0 .0 <= Instant::now()) {
                        let Reverse((_, _, d, to)) = held.pop().unwrap();
                        let _ = way.send_to(&d, to);
                    }
                }
            });
            let mut c = connect(far, Some(id.fingerprint())).unwrap();
            c.send(true, vec![1]);
            let mut l = wait("the player", || s.accept());
            // As a zone with 16 bots: their positions every 100 ms, and a
            // shot every 50 ms.
            let began = Instant::now();
            let now = |i: Instant| (i.elapsed().as_millis() as u32).to_le_bytes();
            let (mut loose, mut sure): (Vec<u32>, Vec<u32>) = Default::default();
            let (mut sent, mut tick) = ((0, 0), 0u64);
            bytes.store(0, Relaxed);
            packets.store(0, Relaxed);
            while began.elapsed() < Duration::from_secs(20) {
                while began.elapsed().as_millis() as u64 >= tick * 10 && tick < 1900 {
                    if tick % 10 == 0 {
                        for _ in 0..16 {
                            let mut m = vec![0];
                            m.extend(now(began));
                            m.resize(28, 0);
                            l.send(false, m);
                            sent.0 += 1;
                        }
                    }
                    if tick % 5 == 0 {
                        let mut m = vec![1];
                        m.extend(now(began));
                        m.resize(30, 0);
                        l.send_alone(m);
                        sent.1 += 1;
                    }
                    tick += 1;
                }
                while let Some(LinkEvent::Message(m)) = c.poll() {
                    let t = u32::from_le_bytes(m[1..5].try_into().unwrap());
                    let took = began.elapsed().as_millis() as u32 - t;
                    if m[0] == 0 {
                        loose.push(took)
                    } else {
                        sure.push(took)
                    }
                }
                let _ = l.poll();
                std::thread::sleep(Duration::from_millis(1));
            }
            stop.store(true, Relaxed);
            t.join().unwrap();
            let show = |v: &mut Vec<u32>, n: usize| {
                v.sort_unstable();
                let p = |q: usize| v[(v.len() - 1) * q / 100];
                format!(
                    "{:.1}% came; middle {} ms, 90% in {}, 99% in {}, worst {}",
                    v.len() as f32 * 100.0 / n as f32,
                    p(50),
                    p(90),
                    p(99),
                    p(100)
                )
            };
            println!("{delay} ms each way, +0-{jitter}, {loss}% lost: {:.0} kbit/s, {} packets/s\n  positions {}\n  shots     {}",
                bytes.load(Relaxed) as f32 * 8.0 / 19000.0, packets.load(Relaxed) / 19, show(&mut loose, sent.0), show(&mut sure, sent.1));
        }
    }
}
