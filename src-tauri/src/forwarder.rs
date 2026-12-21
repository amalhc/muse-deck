//! Fixed local SOCKS5 proxy for account WebViews.
//! Switching the upstream aborts live sockets; a blocked route never falls back to direct.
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Upstream {
    Blocked,
    Direct,
    Socks5 { host: String, port: u16 },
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
        Self::start_with_mode(Upstream::Direct)
    }

    pub fn start_with_mode(mode: Upstream) -> Result<Arc<Self>, String> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .map_err(|e| format!("Cannot start local route proxy: {e}"))?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let inner = Arc::new(Inner {
            mode: Mutex::new((mode, 0)),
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
        format!("socks5://127.0.0.1:{}", self.port)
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

fn handle_client(mut client: TcpStream, inner: Arc<Inner>, id: u64) {
    let timeout = Some(Duration::from_secs(15));
    let _ = client.set_read_timeout(timeout);
    let _ = client.set_write_timeout(timeout);

    let request = match socks5_handshake_and_read_request(&mut client) {
        Ok(request) => request,
        Err(_) => return,
    };

    let (mode, generation) = Forwarder::snapshot(&inner);
    let mut upstream_response: Option<Vec<u8>> = None;
    let mut upstream = match mode {
        Upstream::Blocked => {
            let _ = reply(&mut client, 0x02);
            return;
        }
        Upstream::Direct => match connect_direct(&request.host, request.port) {
            Ok(stream) => stream,
            Err(_) => {
                let _ = reply(&mut client, 0x05);
                return;
            }
        },
        Upstream::Socks5 { host, port } => match connect_upstream_socks5(&host, port, &request.raw) {
            Ok((stream, response)) => {
                if response.get(1).copied() != Some(0x00) {
                    let _ = client.write_all(&response);
                    return;
                }
                upstream_response = Some(response);
                stream
            }
            Err(_) => {
                let _ = reply(&mut client, 0x04);
                return;
            }
        },
    };

    let (current_mode, current_generation) = Forwarder::snapshot(&inner);
    if current_generation != generation || current_mode != mode {
        let _ = reply(&mut client, 0x02);
        let _ = upstream.shutdown(Shutdown::Both);
        return;
    }

    if let Some(response) = upstream_response {
        if client.write_all(&response).is_err() {
            let _ = upstream.shutdown(Shutdown::Both);
            return;
        }
    } else if reply(&mut client, 0x00).is_err() {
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

    // Re-check after registration to close the race with set_mode().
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

fn unregister(inner: &Inner, id: u64) {
    inner.active.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
}

struct SocksRequest {
    host: String,
    port: u16,
    raw: Vec<u8>,
}

fn socks5_handshake_and_read_request(stream: &mut TcpStream) -> io::Result<SocksRequest> {
    let mut greeting = [0u8; 2];
    stream.read_exact(&mut greeting)?;
    if greeting[0] != 5 || greeting[1] == 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid SOCKS5 greeting"));
    }
    let mut methods = vec![0u8; greeting[1] as usize];
    stream.read_exact(&mut methods)?;
    if !methods.contains(&0) {
        stream.write_all(&[5, 0xff])?;
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "SOCKS5 auth required"));
    }
    stream.write_all(&[5, 0])?;

    let mut head = [0u8; 4];
    stream.read_exact(&mut head)?;
    if head[0] != 5 || head[1] != 1 || head[2] != 0 {
        let _ = reply(stream, 0x07);
        return Err(io::Error::new(io::ErrorKind::Unsupported, "SOCKS5 command unsupported"));
    }
    let mut raw = head.to_vec();
    let host = match head[3] {
        1 => {
            let mut bytes = [0u8; 4];
            stream.read_exact(&mut bytes)?;
            raw.extend_from_slice(&bytes);
            std::net::Ipv4Addr::from(bytes).to_string()
        }
        3 => {
            let mut len = [0u8; 1];
            stream.read_exact(&mut len)?;
            raw.push(len[0]);
            let mut bytes = vec![0u8; len[0] as usize];
            stream.read_exact(&mut bytes)?;
            raw.extend_from_slice(&bytes);
            String::from_utf8(bytes).map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid domain"))?
        }
        4 => {
            let mut bytes = [0u8; 16];
            stream.read_exact(&mut bytes)?;
            raw.extend_from_slice(&bytes);
            std::net::Ipv6Addr::from(bytes).to_string()
        }
        _ => {
            let _ = reply(stream, 0x08);
            return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid address type"));
        }
    };
    let mut port = [0u8; 2];
    stream.read_exact(&mut port)?;
    raw.extend_from_slice(&port);
    Ok(SocksRequest {
        host,
        port: u16::from_be_bytes(port),
        raw,
    })
}

fn reply(stream: &mut TcpStream, status: u8) -> io::Result<()> {
    stream.write_all(&[5, status, 0, 1, 0, 0, 0, 0, 0, 0])
}

fn connect_direct(host: &str, port: u16) -> io::Result<TcpStream> {
    let addresses = (host, port).to_socket_addrs()?;
    let mut last_error = None;
    for address in addresses {
        match TcpStream::connect_timeout(&address, Duration::from_secs(15)) {
            Ok(stream) => return Ok(stream),
            Err(error) => last_error = Some(error),
        }
    }
    Err(last_error.unwrap_or_else(|| io::Error::new(io::ErrorKind::AddrNotAvailable, "host did not resolve")))
}

fn connect_upstream_socks5(host: &str, port: u16, request: &[u8]) -> io::Result<(TcpStream, Vec<u8>)> {
    let address = (host, port)
        .to_socket_addrs()?
        .next()
        .ok_or_else(|| io::Error::new(io::ErrorKind::AddrNotAvailable, "proxy host did not resolve"))?;
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(15))?;
    stream.set_read_timeout(Some(Duration::from_secs(15)))?;
    stream.set_write_timeout(Some(Duration::from_secs(15)))?;
    stream.write_all(&[5, 1, 0])?;
    let mut greeting = [0u8; 2];
    stream.read_exact(&mut greeting)?;
    if greeting != [5, 0] {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "upstream SOCKS5 auth unsupported"));
    }
    stream.write_all(request)?;
    let mut head = [0u8; 4];
    stream.read_exact(&mut head)?;
    if head[0] != 5 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid upstream SOCKS5 response"));
    }
    let mut response = head.to_vec();
    match head[3] {
        1 => {
            let mut rest = [0u8; 6];
            stream.read_exact(&mut rest)?;
            response.extend_from_slice(&rest);
        }
        3 => {
            let mut len = [0u8; 1];
            stream.read_exact(&mut len)?;
            response.push(len[0]);
            let mut rest = vec![0u8; len[0] as usize + 2];
            stream.read_exact(&mut rest)?;
            response.extend_from_slice(&rest);
        }
        4 => {
            let mut rest = [0u8; 18];
            stream.read_exact(&mut rest)?;
            response.extend_from_slice(&rest);
        }
        _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid upstream address type")),
    }
    Ok((stream, response))
}
