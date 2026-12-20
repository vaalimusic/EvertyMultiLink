use multilink_core::{HeaderCustomMask, HeaderMaskPart};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RelayKey {
    pub target_host: String,
    pub target_port: u16,
    pub mask_json: String,
    pub socks_port: u16,
}

struct RelayHandle {
    local_port: u16,
    stop: Arc<AtomicBool>,
}

impl Drop for RelayHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Manages local loopback TCP preamble adapters for Xray `fm` (`header-custom`) nodes.
/// Outbound connections are dialled through dedicated Mihomo loopback SOCKS5 listeners
/// (`DIRECT` for normal nodes, or the node's `dialer-proxy` runtime name for chains),
/// preventing TUN capture loops and guaranteeing no silent bypass of chained relays.
#[derive(Default)]
pub struct HeaderCustomHub {
    direct_socks_port: Option<u16>,
    relay_socks_ports: HashMap<String, u16>,
    relays: HashMap<RelayKey, RelayHandle>,
}

impl HeaderCustomHub {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reserve or reuse a free loopback port for Mihomo's `DIRECT` SOCKS5 listener.
    pub fn direct_socks_port(&mut self) -> Result<u16, String> {
        if let Some(port) = self.direct_socks_port {
            return Ok(port);
        }
        let port = pick_free_loopback_port()?;
        self.direct_socks_port = Some(port);
        Ok(port)
    }

    /// Reserve or reuse a free loopback port for a specific `dialer-proxy` relay runtime name.
    pub fn relay_socks_port(&mut self, relay_runtime_name: &str) -> Result<u16, String> {
        if let Some(&port) = self.relay_socks_ports.get(relay_runtime_name) {
            return Ok(port);
        }
        let port = pick_free_loopback_port()?;
        self.relay_socks_ports
            .insert(relay_runtime_name.to_owned(), port);
        Ok(port)
    }

    /// Ensure a local TCP relay listener is running for `key` and return its local port.
    pub fn ensure_relay(&mut self, key: RelayKey, mask: HeaderCustomMask) -> Result<u16, String> {
        if let Some(existing) = self.relays.get(&key) {
            if !existing.stop.load(Ordering::Relaxed) {
                return Ok(existing.local_port);
            }
        }
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .map_err(|e| format!("Не удалось открыть локальный порт header-custom: {e}"))?;
        let local_port = listener
            .local_addr()
            .map_err(|e| format!("Ошибка адреса локального адаптера header-custom: {e}"))?
            .port();
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("Ошибка настройки адаптера header-custom: {e}"))?;

        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();
        let target_host = key.target_host.clone();
        let target_port = key.target_port;
        let socks_port = key.socks_port;
        let mask = Arc::new(mask);

        thread::Builder::new()
            .name(format!("everty-hc-{local_port}"))
            .spawn(move || {
                while !stop_thread.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((client, _)) => {
                            let host = target_host.clone();
                            let mask = mask.clone();
                            let _ = thread::spawn(move || {
                                let _ = handle_connection(client, socks_port, &host, target_port, &mask);
                            });
                        }
                        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(50));
                        }
                        Err(_) => {
                            thread::sleep(Duration::from_millis(100));
                        }
                    }
                }
            })
            .map_err(|e| format!("Не удалось запустить поток адаптера header-custom: {e}"))?;

        self.relays.insert(key, RelayHandle { local_port, stop });
        Ok(local_port)
    }

    /// Stop any relay listeners that are no longer referenced by the active config.
    pub fn retain_active(&mut self, active_keys: &HashSet<RelayKey>, active_relays: &HashSet<String>, need_direct: bool) {
        self.relays.retain(|k, _| active_keys.contains(k));
        self.relay_socks_ports.retain(|k, _| active_relays.contains(k));
        if !need_direct {
            self.direct_socks_port = None;
        }
    }
}

fn pick_free_loopback_port() -> Result<u16, String> {
    let l = TcpListener::bind(("127.0.0.1", 0))
        .map_err(|e| format!("Не удалось подобрать свободный порт SOCKS для header-custom: {e}"))?;
    let port = l
        .local_addr()
        .map_err(|e| format!("Ошибка порта SOCKS для header-custom: {e}"))?
        .port();
    drop(l);
    Ok(port)
}

fn socks5_connect(socks_port: u16, target_host: &str, target_port: u16) -> std::io::Result<TcpStream> {
    let addr = SocketAddr::from(([127, 0, 0, 1], socks_port));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5))?;
    let _ = stream.set_nodelay(true);
    stream.set_read_timeout(Some(Duration::from_secs(8)))?;
    stream.set_write_timeout(Some(Duration::from_secs(8)))?;

    // Greeting: VER=5, NMETHODS=1, NO_AUTH=0
    stream.write_all(&[0x05, 0x01, 0x00])?;
    let mut greet = [0u8; 2];
    stream.read_exact(&mut greet)?;
    if greet != [0x05, 0x00] {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "SOCKS5 handshake rejected",
        ));
    }

    // CONNECT request
    let mut req = Vec::with_capacity(22 + target_host.len());
    req.extend_from_slice(&[0x05, 0x01, 0x00]);
    match target_host.parse::<IpAddr>() {
        Ok(IpAddr::V4(v4)) => {
            req.push(0x01);
            req.extend_from_slice(&v4.octets());
        }
        Ok(IpAddr::V6(v6)) => {
            req.push(0x04);
            req.extend_from_slice(&v6.octets());
        }
        Err(_) => {
            let bytes = target_host.as_bytes();
            if bytes.len() > 255 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "Domain too long for SOCKS5",
                ));
            }
            req.push(0x03);
            req.push(bytes.len() as u8);
            req.extend_from_slice(bytes);
        }
    }
    req.extend_from_slice(&target_port.to_be_bytes());
    stream.write_all(&req)?;

    let mut hdr = [0u8; 4];
    stream.read_exact(&mut hdr)?;
    if hdr[0] != 0x05 || hdr[1] != 0x00 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::ConnectionRefused,
            format!("SOCKS5 connect failed with code {}", hdr[1]),
        ));
    }
    // Consume BND.ADDR + BND.PORT
    match hdr[3] {
        0x01 => {
            let mut buf = [0u8; 6];
            stream.read_exact(&mut buf)?;
        }
        0x04 => {
            let mut buf = [0u8; 18];
            stream.read_exact(&mut buf)?;
        }
        0x03 => {
            let mut len = [0u8; 1];
            stream.read_exact(&mut len)?;
            let mut buf = vec![0u8; len[0] as usize + 2];
            stream.read_exact(&mut buf)?;
        }
        _ => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Invalid SOCKS5 reply atyp",
            ));
        }
    }
    Ok(stream)
}

fn fill_random_range(out: &mut Vec<u8>, len: usize, min: u8, max: u8) {
    let span = (max as u16 - min as u16) + 1;
    let mut produced = 0;
    while produced < len {
        for b in Uuid::new_v4().as_bytes() {
            if produced >= len {
                break;
            }
            out.push(min + ((*b as u16) % span) as u8);
            produced += 1;
        }
    }
}

fn send_preamble_and_verify(remote: &mut TcpStream, mask: &HeaderCustomMask) -> std::io::Result<()> {
    let mut buf = Vec::new();
    for part in &mask.client_parts {
        match part {
            HeaderMaskPart::Hex { bytes, delay_ms } => {
                if *delay_ms > 0 {
                    if !buf.is_empty() {
                        remote.write_all(&buf)?;
                        remote.flush()?;
                        buf.clear();
                    }
                    thread::sleep(Duration::from_millis(*delay_ms));
                }
                buf.extend_from_slice(bytes);
            }
            HeaderMaskPart::Rand {
                len,
                min,
                max,
                delay_ms,
            } => {
                if *delay_ms > 0 {
                    if !buf.is_empty() {
                        remote.write_all(&buf)?;
                        remote.flush()?;
                        buf.clear();
                    }
                    thread::sleep(Duration::from_millis(*delay_ms));
                }
                fill_random_range(&mut buf, *len, *min, *max);
            }
        }
    }
    if !buf.is_empty() {
        remote.write_all(&buf)?;
        remote.flush()?;
    }
    if !mask.expected_server.is_empty() {
        let mut ack = vec![0u8; mask.expected_server.len()];
        remote.read_exact(&mut ack)?;
        if ack != mask.expected_server {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "header-custom server preamble mismatch",
            ));
        }
    }
    Ok(())
}

fn handle_connection(
    client: TcpStream,
    socks_port: u16,
    target_host: &str,
    target_port: u16,
    mask: &HeaderCustomMask,
) -> std::io::Result<()> {
    // On macOS/BSD, accepted sockets inherit O_NONBLOCK from the listener.
    client.set_nonblocking(false)?;
    let _ = client.set_nodelay(true);
    let mut remote = socks5_connect(socks_port, target_host, target_port)?;
    remote.set_nonblocking(false)?;
    send_preamble_and_verify(&mut remote, mask)?;
    remote.set_read_timeout(None)?;
    remote.set_write_timeout(None)?;
    client.set_read_timeout(None)?;
    client.set_write_timeout(None)?;

    let mut c_read = client.try_clone()?;
    let mut r_write = remote.try_clone()?;
    let t = thread::spawn(move || {
        let _ = std::io::copy(&mut c_read, &mut r_write);
        let _ = r_write.shutdown(std::net::Shutdown::Write);
    });
    let mut r_read = remote;
    let mut c_write = client;
    let _ = std::io::copy(&mut r_read, &mut c_write);
    let _ = c_write.shutdown(std::net::Shutdown::Write);
    let _ = t.join();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_range_respects_bounds() {
        let mut out = Vec::new();
        fill_random_range(&mut out, 64, b'a', b'z');
        assert_eq!(out.len(), 64);
        assert!(out.iter().all(|b| (b'a'..=b'z').contains(b)));
    }
}
