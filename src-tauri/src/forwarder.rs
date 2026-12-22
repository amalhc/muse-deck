//! Fixed local HTTP proxy for account WebViews.
//! Route changes abort active sockets; blocked mode never falls back to direct.
use std::{
    collections::HashMap,
    io::{self, Read, Write},
    net::{Shutdown, TcpListener, TcpStream, ToSocketAddrs},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};
use url::Url;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use zeroize::Zeroize;

#[derive(Clone, PartialEq, Eq)]
pub enum Upstream {
    Blocked,
    Direct,
    HttpConnect { host: String, port: u16, username: String, password: String },
}

impl Drop for Upstream {
    fn drop(&mut self) {
        if let Self::HttpConnect { username, password, .. } = self {
            username.zeroize();
            password.zeroize();
        }
    }
}

struct Inner {
    mode: Mutex<(Upstream, u64)>,
    active: Mutex<HashMap<u64, Vec<TcpStream>>>,
    next_id: AtomicU64,
}

pub struct Forwarder {
    port: u16,
    inner: Arc<Inner>,
}

impl Forwarder {
    pub fn start() -> Result<Arc<Self>, String> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .map_err(|e| format!("Cannot start local route proxy: {e}"))?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let inner = Arc::new(Inner {
            mode: Mutex::new((Upstream::Direct, 0)),
            active: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(1),
        });
        let accept_inner = Arc::clone(&inner);
        thread::Builder::new()
            .name("muse-deck-forwarder".into())
            .spawn(move || {
                for incoming in listener.incoming() {
                    if let Ok(client) = incoming {
                        let inner = Arc::clone(&accept_inner);
                        let id = inner.next_id.fetch_add(1, Ordering::Relaxed);
                        let _ = thread::Builder::new()
                            .name("muse-deck-proxy-client".into())
                            .spawn(move || handle_client(client, inner, id));
                    }
                }
            })
            .map_err(|e| format!("Cannot start local route worker: {e}"))?;
        Ok(Arc::new(Self { port, inner }))
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn proxy_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn set_mode(&self, mode: Upstream) {
        {
            let mut state = self.inner.mode.lock().unwrap_or_else(|e| e.into_inner());
            state.0 = mode;
            state.1 = state.1.wrapping_add(1);
        }
        let active = {
            let mut connections = self.inner.active.lock().unwrap_or_else(|e| e.into_inner());
            connections.drain().flat_map(|(_, sockets)| sockets).collect::<Vec<_>>()
        };
        for socket in active {
            let _ = socket.shutdown(Shutdown::Both);
        }
    }

    fn snapshot(inner: &Inner) -> (Upstream, u64) {
        inner.mode.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

struct HttpRequest {
    host: String,
    port: u16,
    connect: bool,
    forwarded_headers: Vec<u8>,
}

fn handle_client(mut client: TcpStream, inner: Arc<Inner>, id: u64) {
    let timeout = Some(Duration::from_secs(20));
    let _ = client.set_read_timeout(timeout);
    let _ = client.set_write_timeout(timeout);

    let request = match read_http_request(&mut client) {
        Ok(request) => request,
        Err(_) => {
            let _ = write_http_error(&mut client, 400, "Bad Request");
            return;
        }
    };

    let (mode, generation) = Forwarder::snapshot(&inner);
    // Never let remote WebView content bypass the selected route to reach host-local services.
    // Tauri IPC is handled by the native bridge and does not need this proxy exception.
    if !route_allows_loopback(&request.host, &mode) {
        let _ = write_http_error(&mut client, 403, "Loopback Access Denied");
        return;
    }
    let mut upstream = match &mode {
        Upstream::Blocked => {
            let _ = write_http_error(&mut client, 503, "Route Blocked");
            return;
        }
        Upstream::Direct => match connect_direct_guarded(&request.host, request.port, &inner, generation, &mode) {
            Ok(stream) => stream,
            Err(_) => {
                let _ = write_http_error(&mut client, 502, "Bad Gateway");
                return;
            }
        },
        Upstream::HttpConnect { host, port, username, password } => {
            match connect_upstream_http(host, *port, username, password, &request.host, request.port) {
                Ok(stream) => stream,
                Err(_) => {
                    let _ = write_http_error(&mut client, 502, "VPN Upstream Unavailable");
                    return;
                }
            }
        }
    };

    let (current_mode, current_generation) = Forwarder::snapshot(&inner);
    if current_generation != generation || current_mode != mode {
        let _ = write_http_error(&mut client, 503, "Route Changed");
        let _ = upstream.shutdown(Shutdown::Both);
        return;
    }

    let _ = client.set_read_timeout(None);
    let _ = client.set_write_timeout(None);
    let _ = upstream.set_read_timeout(None);
    let _ = upstream.set_write_timeout(None);

    if request.connect {
        if client.write_all(b"HTTP/1.1 200 Connection Established\r\nProxy-Agent: Muse-Deck\r\n\r\n").is_err() {
            let _ = upstream.shutdown(Shutdown::Both);
            return;
        }
    } else if upstream.write_all(&request.forwarded_headers).is_err() {
        let _ = write_http_error(&mut client, 502, "Bad Gateway");
        let _ = upstream.shutdown(Shutdown::Both);
        return;
    }

    let mut tracked = Vec::new();
    if let Ok(clone) = client.try_clone() {
        tracked.push(clone);
    }
    if let Ok(clone) = upstream.try_clone() {
        tracked.push(clone);
    }
    {
        let mut active = inner.active.lock().unwrap_or_else(|e| e.into_inner());
        active.insert(id, tracked);
    }

    let (current_mode, current_generation) = Forwarder::snapshot(&inner);
    if current_generation != generation || current_mode != mode {
        unregister(&inner, id);
        let _ = client.shutdown(Shutdown::Both);
        let _ = upstream.shutdown(Shutdown::Both);
        return;
    }

    let mut client_to_upstream = match client.try_clone() {
        Ok(stream) => stream,
        Err(_) => {
            unregister(&inner, id);
            return;
        }
    };
    let mut upstream_to_client = match upstream.try_clone() {
        Ok(stream) => stream,
        Err(_) => {
            unregister(&inner, id);
            return;
        }
    };
    let mut client_read = client;
    let mut upstream_read = upstream;
    let worker = thread::spawn(move || {
        let _ = io::copy(&mut client_to_upstream, &mut upstream_read);
        let _ = upstream_read.shutdown(Shutdown::Write);
    });
    let _ = io::copy(&mut upstream_to_client, &mut client_read);
    let _ = client_read.shutdown(Shutdown::Write);
    let _ = worker.join();
    unregister(&inner, id);
}

fn read_http_request(stream: &mut TcpStream) -> io::Result<HttpRequest> {
    let mut header = Vec::with_capacity(1024);
    while header.len() < 16 * 1024 {
        let mut byte = [0u8; 1];
        stream.read_exact(&mut byte)?;
        header.push(byte[0]);
        if header.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    if !header.ends_with(b"\r\n\r\n") {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "HTTP proxy headers too large"));
    }
    let text = std::str::from_utf8(&header)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "HTTP proxy headers are not UTF-8"))?;
    let mut lines = text.split("\r\n");
    let request_line = lines.next().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing request line"))?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing HTTP method"))?;
    let target = parts.next().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing HTTP target"))?;
    let version = parts.next().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing HTTP version"))?;
    if parts.next().is_some() || !version.starts_with("HTTP/1.") {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid HTTP request line"));
    }

    let connect = method.eq_ignore_ascii_case("CONNECT");
    let (host, port, origin_target) = if connect {
        let (host, port) = parse_authority(target)?;
        (host, port, String::new())
    } else {
        let url = Url::parse(target)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "proxy request must use an absolute HTTP URL"))?;
        if url.scheme() != "http" || url.host_str().is_none() || !url.username().is_empty() || url.password().is_some() {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "only absolute HTTP URLs are supported without CONNECT"));
        }
        let host = url.host_str().unwrap().trim_start_matches('[').trim_end_matches(']').to_string();
        let port = url.port().unwrap_or(80);
        if port == 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid port"));
        }
        let mut path = if url.path().is_empty() { "/".to_string() } else { url.path().to_string() };
        if let Some(query) = url.query() {
            path.push('?');
            path.push_str(query);
        }
        (host, port, path)
    };

    let mut forwarded = Vec::new();
    if !connect {
        forwarded.extend_from_slice(format!("{method} {origin_target} {version}\r\n").as_bytes());
        for line in lines {
            if line.is_empty() {
                break;
            }
            let lower = line.to_ascii_lowercase();
            if lower.starts_with("proxy-connection:") || lower.starts_with("proxy-authorization:") {
                continue;
            }
            forwarded.extend_from_slice(line.as_bytes());
            forwarded.extend_from_slice(b"\r\n");
        }
        forwarded.extend_from_slice(b"Connection: close\r\n\r\n");
    }

    Ok(HttpRequest {
        host,
        port,
        connect,
        forwarded_headers: forwarded,
    })
}

fn is_loopback_host(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host.to_ascii_lowercase().ends_with(".localhost")
        || host.parse::<std::net::IpAddr>().map(|ip| ip.is_loopback()).unwrap_or(false)
}

fn route_allows_loopback(host: &str, _mode: &Upstream) -> bool {
    // Account WebViews must never reach host-local services through this proxy,
    // even in Direct mode. The trusted shell uses Tauri IPC, not proxy loopback.
    !is_loopback_host(host)
}

fn valid_host(host: &str) -> bool {
    if host.parse::<std::net::IpAddr>().is_ok() {
        return true;
    }
    let host = host.strip_suffix('.').unwrap_or(host);
    !host.is_empty()
        && host.len() <= 253
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
}

fn parse_authority(value: &str) -> io::Result<(String, u16)> {
    if let Some(rest) = value.strip_prefix('[') {
        let end = rest.find(']').ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid IPv6 authority"))?;
        let host = &rest[..end];
        if host.parse::<std::net::Ipv6Addr>().is_err() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid IPv6 address"));
        }
        let port = rest[end + 1..].strip_prefix(':')
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing port"))?;
        let port = port.parse::<u16>().map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid port"))?;
        if port == 0 { return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid port")); }
        return Ok((host.to_string(), port));
    }
    let (host, port) = value.rsplit_once(':')
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "authority must include port"))?;
    if !valid_host(host) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid host"));
    }
    let port = port.parse::<u16>().map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid port"))?;
    if port == 0 { return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid port")); }
    Ok((host.to_string(), port))
}

fn write_http_error(stream: &mut TcpStream, code: u16, reason: &str) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {code} {reason}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
    )
}

fn unregister(inner: &Inner, id: u64) {
    inner.active.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
}

fn connect_direct_guarded(
    host: &str,
    port: u16,
    inner: &Inner,
    expected_generation: u64,
    expected_mode: &Upstream,
) -> io::Result<TcpStream> {
    let addresses = (host, port).to_socket_addrs()?;
    let mut last_error = None;
    let mut loopback_rejected = false;
    for address in addresses {
        if address.ip().is_loopback() {
            loopback_rejected = true;
            continue;
        }
        let (mode, generation) = Forwarder::snapshot(inner);
        if generation != expected_generation || &mode != expected_mode {
            return Err(io::Error::new(io::ErrorKind::ConnectionAborted, "route changed during DNS resolution"));
        }
        match TcpStream::connect_timeout(&address, Duration::from_secs(5)) {
            Ok(stream) => {
                let (mode, generation) = Forwarder::snapshot(inner);
                if generation != expected_generation || &mode != expected_mode {
                    let _ = stream.shutdown(Shutdown::Both);
                    return Err(io::Error::new(io::ErrorKind::ConnectionAborted, "route changed during direct connect"));
                }
                return Ok(stream);
            }
            Err(error) => last_error = Some(error),
        }
    }
    if loopback_rejected && last_error.is_none() {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "loopback destinations are blocked"));
    }
    Err(last_error.unwrap_or_else(|| io::Error::new(io::ErrorKind::AddrNotAvailable, "host did not resolve to a usable address")))
}

fn connect_upstream_http(host: &str, port: u16, username: &str, password: &str, target_host: &str, target_port: u16) -> io::Result<TcpStream> {
    let address = (host, port)
        .to_socket_addrs()?
        .next()
        .ok_or_else(|| io::Error::new(io::ErrorKind::AddrNotAvailable, "proxy host did not resolve"))?;
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(15))?;
    stream.set_read_timeout(Some(Duration::from_secs(15)))?;
    stream.set_write_timeout(Some(Duration::from_secs(15)))?;
    let authority = if target_host.parse::<std::net::Ipv6Addr>().is_ok() {
        format!("[{target_host}]:{target_port}")
    } else {
        format!("{target_host}:{target_port}")
    };
    let credentials = zeroize::Zeroizing::new(format!("{username}:{password}"));
    let authorization = zeroize::Zeroizing::new(STANDARD.encode(credentials.as_bytes()));
    write!(
        stream,
        "CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\nProxy-Authorization: Basic {}\r\nProxy-Connection: Keep-Alive\r\n\r\n",
        authorization.as_str()
    )?;
    stream.flush()?;

    let mut headers = Vec::with_capacity(256);
    while headers.len() < 8192 {
        let mut byte = [0u8; 1];
        stream.read_exact(&mut byte)?;
        headers.push(byte[0]);
        if headers.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    if !headers.ends_with(b"\r\n\r\n") {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "HTTP CONNECT response headers too large"));
    }
    let first_line = String::from_utf8_lossy(&headers);
    let status = first_line
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|value| value.parse::<u16>().ok());
    if status != Some(200) {
        return Err(io::Error::new(io::ErrorKind::ConnectionRefused, "upstream HTTP CONNECT was not accepted"));
    }
    stream.set_read_timeout(None)?;
    stream.set_write_timeout(None)?;
    Ok(stream)
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    #[test]
    fn blocked_route_rejects_connect_requests() {
        let proxy = Forwarder::start().unwrap();
        proxy.set_mode(Upstream::Blocked);
        let mut client = TcpStream::connect(("127.0.0.1", proxy.port())).unwrap();
        client
            .write_all(b"CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\n\r\n")
            .unwrap();
        let mut response = String::new();
        client.read_to_string(&mut response).unwrap();
        assert!(response.starts_with("HTTP/1.1 503 Route Blocked"));
    }

    #[test]
    fn parses_ipv4_and_ipv6_connect_authorities() {
        assert_eq!(parse_authority("example.com:443").unwrap(), ("example.com".into(), 443));
        assert_eq!(parse_authority("[2001:db8::1]:8443").unwrap(), ("2001:db8::1".into(), 8443));
        assert!(parse_authority("example.com").is_err());
        assert!(parse_authority("[not-ipv6]:443").is_err());
    }
}

#[cfg(test)]
mod extended_tests {
    use super::*;
    use std::io::{Read, Write};

    #[test]
    fn loopback_targets_stay_local_during_blocked_routes() {
        assert!(is_loopback_host("localhost"));
        assert!(is_loopback_host("ipc.localhost"));
        assert!(is_loopback_host("127.0.0.1"));
        assert!(is_loopback_host("::1"));
        assert!(!is_loopback_host("example.com"));
    }

    #[test]
    fn loopback_ip_addresses_are_detected_after_dns_resolution() {
        assert!("127.0.0.1".parse::<std::net::IpAddr>().unwrap().is_loopback());
        assert!("::1".parse::<std::net::IpAddr>().unwrap().is_loopback());
        assert!(!"192.168.1.1".parse::<std::net::IpAddr>().unwrap().is_loopback());
    }

    #[test]
    fn loopback_targets_are_not_allowed_to_bypass_blocked_or_tunneled_routes() {
        let blocked = Upstream::Blocked;
        let tunneled = Upstream::HttpConnect {
            host: "127.0.0.1".into(),
            port: 25344,
            username: "user".into(),
            password: "pass".into(),
        };
        assert!(!route_allows_loopback("localhost", &blocked));
        assert!(!route_allows_loopback("127.0.0.1", &tunneled));
        assert!(!route_allows_loopback("localhost", &Upstream::Direct));
        assert!(!route_allows_loopback("::1", &Upstream::Direct));
        assert!(route_allows_loopback("example.com", &blocked));
    }


    #[test]
    fn direct_route_forwards_http_requests_to_loopback_origin() {
        let origin = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin_port = origin.local_addr().unwrap().port();
        let origin_worker = thread::spawn(move || {
            let (mut stream, _) = origin.accept().unwrap();
            let mut headers = Vec::new();
            while !headers.ends_with(b"\r\n\r\n") {
                let mut byte = [0u8; 1];
                stream.read_exact(&mut byte).unwrap();
                headers.push(byte[0]);
            }
            assert!(String::from_utf8(headers).unwrap().starts_with("GET /hello HTTP/1.1"));
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok").unwrap();
        });

        let proxy = Forwarder::start().unwrap();
        let mut client = TcpStream::connect(("127.0.0.1", proxy.port())).unwrap();
        write!(client,
            "GET http://127.0.0.1:{origin_port}/hello HTTP/1.1\r\nHost: 127.0.0.1:{origin_port}\r\n\r\n"
        ).unwrap();
        client.shutdown(Shutdown::Write).unwrap();
        let mut response = String::new();
        client.read_to_string(&mut response).unwrap();
        assert!(response.starts_with("HTTP/1.1 200 OK"));
        assert!(response.ends_with("ok"));
        origin_worker.join().unwrap();
    }

    #[test]
    fn authenticates_http_connect_to_wireguard_sidecar() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let worker = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut headers = Vec::new();
            while !headers.ends_with(b"\r\n\r\n") {
                let mut byte = [0u8; 1];
                stream.read_exact(&mut byte).unwrap();
                headers.push(byte[0]);
            }
            let headers = String::from_utf8(headers).unwrap();
            assert!(headers.contains("CONNECT example.com:443"));
            assert!(headers.contains("Proxy-Authorization: Basic dXNlcjpwYXNz"));
            stream.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").unwrap();
            let mut payload = [0u8; 4];
            stream.read_exact(&mut payload).unwrap();
            assert_eq!(&payload, b"ping");
            stream.write_all(b"pong").unwrap();
        });
        let mut tunnel = connect_upstream_http("127.0.0.1", port, "user", "pass", "example.com", 443).unwrap();
        tunnel.write_all(b"ping").unwrap();
        let mut response = [0u8; 4];
        tunnel.read_exact(&mut response).unwrap();
        assert_eq!(&response, b"pong");
        worker.join().unwrap();
    }

    #[test]
    fn converts_absolute_http_proxy_urls_to_origin_form() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let worker = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            read_http_request(&mut stream).unwrap()
        });
        let mut client = TcpStream::connect(address).unwrap();
        client.write_all(
            b"GET http://example.com/path?q=1 HTTP/1.1\r\nHost: example.com\r\nProxy-Authorization: secret\r\n\r\n"
        ).unwrap();
        let request = worker.join().unwrap();
        assert_eq!(request.host, "example.com");
        assert_eq!(request.port, 80);
        assert!(!request.connect);
        let forwarded = String::from_utf8(request.forwarded_headers).unwrap();
        assert!(forwarded.starts_with("GET /path?q=1 HTTP/1.1"));
        assert!(!forwarded.to_ascii_lowercase().contains("proxy-authorization"));
    }
}
