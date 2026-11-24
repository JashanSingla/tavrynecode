//! Reaching this machine from another one.
//!
//! This module holds the small, testable pieces of the reachability story:
//! finding the local address, checking whether a host:port accepts connections,
//! and opening a listener that covers both address families. Router port
//! mapping and relay probing build on these primitives.

use std::net::{
    IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket,
};
use std::time::Duration;

use socket2::{Domain, Protocol, Socket, Type};

use crate::error::{CollabError, Result};

/// The machine's preferred outbound address.
///
/// A UDP socket is connected but no packet is sent; the kernel only picks the
/// route, which gives us the address other machines on that route will see.
pub fn local_ipv4() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(8, 8, 8, 8), 80)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !ip.is_unspecified() && !ip.is_loopback() => Some(ip),
        _ => None,
    }
}

/// The machine's preferred IPv6 address, if it has a usable route.
pub fn local_ipv6() -> Option<Ipv6Addr> {
    let socket = UdpSocket::bind((Ipv6Addr::UNSPECIFIED, 0)).ok()?;
    socket
        .connect("[2001:4860:4860::8888]:80".parse::<SocketAddr>().ok()?)
        .ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V6(ip) if !ip.is_unspecified() && !ip.is_loopback() => Some(ip),
        _ => None,
    }
}

/// The best address to put in an invite, IPv4 first.
pub fn local_ip() -> Option<IpAddr> {
    local_ipv4()
        .map(IpAddr::V4)
        .or_else(|| local_ipv6().map(IpAddr::V6))
}

/// Addresses a peer on the same network can try.
///
/// Interface enumeration would need another dependency; the kernel's preferred
/// route for each family is enough for the common one-NIC case, and callers can
/// merge in relay or UPnP addresses afterwards.
pub fn lan_addresses() -> Vec<IpAddr> {
    let mut out = Vec::new();
    if let Some(ip) = local_ipv4() {
        out.push(IpAddr::V4(ip));
    }
    if let Some(ip) = local_ipv6() {
        if !out.contains(&IpAddr::V6(ip)) {
            out.push(IpAddr::V6(ip));
        }
    }
    out
}

/// The first global IPv6 address this machine can route through.
pub fn public_ipv6() -> Option<Ipv6Addr> {
    let ip = local_ipv6()?;
    is_global_v6(&ip).then_some(ip)
}

/// True for the 2000::/3 range, the globally routable IPv6 space.
pub fn is_global_v6(ip: &Ipv6Addr) -> bool {
    (ip.segments()[0] & 0xe000) == 0x2000
}

/// True for private, loopback, link-local and carrier-grade NAT IPv4 space.
pub fn is_private_v4(ip: &Ipv4Addr) -> bool {
    let octets = ip.octets();
    ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_unspecified()
        || (octets[0] == 100 && (octets[1] & 0xc0) == 64)
}

/// Try to open a TCP connection to `host:port`.
///
/// Every resolved address is tried, including IPv6 literals written with or
/// without brackets. A zero timeout is treated as 1 ms so the call always makes
/// progress; errors mean "not reachable", never a panic.
pub fn reachable(host: &str, port: u16, timeout: Duration) -> bool {
    let host = host.trim();
    let host = host
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or(host);
    let timeout = timeout.max(Duration::from_millis(1));
    let Ok(addresses) = (host, port).to_socket_addrs() else {
        return false;
    };
    addresses
        .into_iter()
        .any(|address| TcpStream::connect_timeout(&address, timeout).is_ok())
}

/// A v4 listener plus, when the platform allows it, a v6-only listener on the
/// same port.
///
/// Binding the v6 socket with `IPV6_V6ONLY` is the portable way to have both
/// families: without it Linux would accept v4 through the v6 socket and the
/// second bind would fail, while other systems default the flag differently.
#[derive(Debug)]
pub struct DualStackListener {
    v4: TcpListener,
    v6: Option<TcpListener>,
    port: u16,
}

impl DualStackListener {
    /// Bind `0.0.0.0:port` and, if possible, `[::]:port`.
    ///
    /// Port `0` asks the kernel for a free port; the IPv6 listener is then
    /// opened on the port the IPv4 listener received.
    pub fn bind(port: u16) -> Result<Self> {
        let v4 = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).map_err(|error| {
            CollabError::session(format!("could not open a port for the session: {error}"))
        })?;
        let actual = v4
            .local_addr()
            .map_err(|error| {
                CollabError::session(format!("could not read the bound port: {error}"))
            })?
            .port();
        let v6 = bind_v6_only(actual).ok();
        Ok(Self {
            v4,
            v6,
            port: actual,
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn has_ipv6(&self) -> bool {
        self.v6.is_some()
    }

    pub fn v4(&self) -> &TcpListener {
        &self.v4
    }

    pub fn v6(&self) -> Option<&TcpListener> {
        self.v6.as_ref()
    }

    /// Move the two listeners out, for hosts that accept on a thread per
    /// family.
    pub fn into_parts(self) -> (TcpListener, Option<TcpListener>) {
        (self.v4, self.v6)
    }

    pub fn set_nonblocking(&self, nonblocking: bool) -> Result<()> {
        self.v4.set_nonblocking(nonblocking)?;
        if let Some(listener) = &self.v6 {
            listener.set_nonblocking(nonblocking)?;
        }
        Ok(())
    }
}

/// Bind a v6-only listener on `port`.
///
/// Returns an error on systems without IPv6, which callers treat as "IPv4
/// only".
pub fn bind_v6_only(port: u16) -> Result<TcpListener> {
    let socket = Socket::new(Domain::IPV6, Type::STREAM, Some(Protocol::TCP))?;
    // Keep this socket IPv6-only: the IPv4 listener already owns v4 traffic.
    socket.set_only_v6(true).map_err(|error| {
        CollabError::session(format!("could not make the IPv6 listener v6-only: {error}"))
    })?;
    #[cfg(unix)]
    {
        let _ = socket.set_reuse_address(true);
    }
    let address = SocketAddr::from((Ipv6Addr::UNSPECIFIED, port));
    socket.bind(&address.into()).map_err(|error| {
        CollabError::session(format!("could not bind the IPv6 listener: {error}"))
    })?;
    socket
        .listen(128)
        .map_err(|error| CollabError::session(format!("could not listen on IPv6: {error}")))?;
    Ok(socket.into())
}

/// Convenience wrapper around [`DualStackListener::bind`].
pub fn bind_dual_stack(port: u16) -> Result<DualStackListener> {
    DualStackListener::bind(port)
}

/// How a guest reached the host, used to label the connection in the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathKind {
    Lan,
    Internet,
    Relay,
    RelayPublic,
}

/// Classify an address string without doing any network I/O.
pub fn path_kind(address: &str) -> PathKind {
    let host = if let Some(rest) = address.strip_prefix('[') {
        rest.split_once(']').map(|(host, _)| host).unwrap_or(rest)
    } else {
        address
            .rsplit_once(':')
            .map(|(host, _)| host)
            .unwrap_or(address)
    };
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) if is_private_v4(&ip) => PathKind::Lan,
        Ok(IpAddr::V4(_)) | Ok(IpAddr::V6(_)) => PathKind::Internet,
        Err(_) => PathKind::Lan,
    }
}

/// State of one way in from the outside world.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Trying,
    Ready(String),
    No(String),
    Off,
}

/// A snapshot of the ways guests can reach the host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reach {
    pub lan: Option<String>,
    pub ipv6: State,
    pub upnp: State,
    pub relay: State,
}

impl Reach {
    pub fn local_only(lan: Option<String>) -> Self {
        Self {
            lan,
            ipv6: State::Off,
            upnp: State::Off,
            relay: State::Off,
        }
    }

    /// Invite addresses, network first and loopback last.
    pub fn addresses(&self, port: u16) -> Vec<String> {
        let mut addresses = Vec::new();
        if let Some(lan) = &self.lan {
            addresses.push(format!("{lan}:{port}"));
        }
        for state in [&self.upnp, &self.ipv6, &self.relay] {
            if let State::Ready(address) = state {
                addresses.push(address.clone());
            }
        }
        addresses.push(format!("127.0.0.1:{port}"));
        addresses
    }

    pub fn checking(&self) -> bool {
        [&self.ipv6, &self.upnp, &self.relay]
            .iter()
            .any(|state| matches!(state, State::Trying))
    }

    pub fn internet(&self) -> bool {
        [&self.upnp, &self.relay]
            .iter()
            .any(|state| matches!(state, State::Ready(_)))
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::{Ipv4Addr, Ipv6Addr, Shutdown, TcpListener, TcpStream};
    use std::time::Duration;

    use super::{
        PathKind, Reach, State, bind_dual_stack, is_global_v6, is_private_v4, lan_addresses,
        local_ip, path_kind, reachable,
    };

    #[test]
    fn address_classes() {
        assert!(is_global_v6(&"2001:db8::1".parse().unwrap()));
        assert!(is_global_v6(&"2400:9800:1::5".parse().unwrap()));
        assert!(!is_global_v6(&"fe80::1".parse().unwrap()));
        assert!(!is_global_v6(&"fd00::1".parse().unwrap()));
        assert!(
            is_private_v4(&"100.72.3.4".parse().unwrap()),
            "carrier-grade NAT"
        );
        assert!(is_private_v4(&"192.168.1.1".parse().unwrap()));
        assert!(is_private_v4(&Ipv4Addr::LOCALHOST));
        assert!(!is_private_v4(&"100.128.0.1".parse().unwrap()));
        assert!(!is_private_v4(&"36.72.10.20".parse().unwrap()));
        assert!(!is_private_v4(&"8.8.8.8".parse().unwrap()));
    }

    #[test]
    fn local_addresses_are_never_loopback_or_unspecified() {
        if let Some(ip) = local_ip() {
            assert!(!ip.is_loopback(), "{ip}");
            assert!(!ip.is_unspecified(), "{ip}");
        }
        for ip in lan_addresses() {
            assert!(!ip.is_loopback(), "{ip}");
            assert!(!ip.is_unspecified(), "{ip}");
        }
    }

    #[test]
    fn reachable_finds_a_loopback_listener_and_misses_a_closed_port() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let _ = stream.shutdown(Shutdown::Both);
        });
        assert!(reachable("127.0.0.1", port, Duration::from_millis(500)));
        handle.join().unwrap();

        let closed = TcpListener::bind("127.0.0.1:0").unwrap();
        let closed_port = closed.local_addr().unwrap().port();
        drop(closed);
        assert!(!reachable(
            "127.0.0.1",
            closed_port,
            Duration::from_millis(200)
        ));
        assert!(!reachable("not a host", 1, Duration::from_millis(50)));
    }

    #[test]
    fn a_dual_stack_listener_accepts_ipv4() {
        let listener = bind_dual_stack(0).unwrap();
        let port = listener.port();
        assert_ne!(port, 0);
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.v4().accept().unwrap();
            let mut buffer = [0u8; 4];
            stream.read_exact(&mut buffer).unwrap();
            stream.write_all(&buffer).unwrap();
        });
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.write_all(b"ping").unwrap();
        let mut back = [0u8; 4];
        stream.read_exact(&mut back).unwrap();
        assert_eq!(&back, b"ping");
        handle.join().unwrap();
    }

    #[test]
    fn a_v6_only_listener_is_available_when_ipv6_is() {
        let listener = match bind_dual_stack(0) {
            Ok(listener) => listener,
            Err(_) => return,
        };
        if let Some(v6) = listener.v6() {
            assert_eq!(v6.local_addr().unwrap().port(), listener.port());
            let address = std::net::SocketAddr::from((Ipv6Addr::LOCALHOST, listener.port()));
            if let Ok(stream) = TcpStream::connect_timeout(&address, Duration::from_millis(300)) {
                v6.set_nonblocking(false).unwrap();
                let (accepted, _) = v6.accept().unwrap();
                drop(accepted);
                let _ = stream.shutdown(Shutdown::Both);
            }
        }
    }

    #[test]
    fn invite_addresses_put_the_network_first_and_skip_what_failed() {
        let reach = Reach {
            lan: Some("192.168.1.5".into()),
            ipv6: State::No("none".into()),
            upnp: State::Ready("36.1.2.3:47615".into()),
            relay: State::Ready("bore.pub:41000".into()),
        };
        assert_eq!(
            reach.addresses(47615),
            [
                "192.168.1.5:47615",
                "36.1.2.3:47615",
                "bore.pub:41000",
                "127.0.0.1:47615"
            ]
        );
        assert!(reach.internet() && !reach.checking());
        assert!(!Reach::local_only(None).internet());
    }

    #[test]
    fn path_kind_labels_lan_and_internet() {
        assert_eq!(path_kind("192.168.1.5:47615"), PathKind::Lan);
        assert_eq!(path_kind("36.1.2.3:47615"), PathKind::Internet);
        assert_eq!(path_kind("[::1]:47615"), PathKind::Internet);
        assert_eq!(path_kind("relay.example.com:7835"), PathKind::Lan);
    }
}
