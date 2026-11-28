//! UDP client for RetroArch's Network Command interface (`READ_CORE_MEMORY` /
//! `WRITE_CORE_MEMORY`). Confirmed by an earlier manual spike that the
//! `melondsds_libretro` core exposes ARM9 main RAM (not VRAM/palette/OAM)
//! through this interface - this client is the Rust half of that bridge.
//!
//! Protocol (plain text over UDP, default port 55355):
//!   request:  "READ_CORE_MEMORY <hex_addr> <length>\n"
//!   response: "READ_CORE_MEMORY <hex_addr> <space-separated hex bytes>\n"
//!   on failure the payload is empty or contains an error string instead of
//!   hex bytes (e.g. "no descriptor for address" when the core doesn't map
//!   that region) - treat anything that doesn't parse as hex as a failure.

use std::io;
use std::net::UdpSocket;
use std::time::Duration;

pub struct RetroArchClient {
    socket: UdpSocket,
}

impl RetroArchClient {
    /// `addr` is RetroArch's network command endpoint, e.g. "127.0.0.1:55355".
    pub fn connect(addr: &str) -> io::Result<Self> {
        let socket = UdpSocket::bind("0.0.0.0:0")?;
        socket.connect(addr)?;
        socket.set_read_timeout(Some(Duration::from_millis(500)))?;
        Ok(Self { socket })
    }

    pub fn read_core_memory(&self, address: u32, length: usize) -> io::Result<Vec<u8>> {
        let cmd = format!("READ_CORE_MEMORY {:x} {}\n", address, length);
        self.socket.send(cmd.as_bytes())?;

        let mut buf = vec![0u8; 64 * 1024];
        let n = self.socket.recv(&mut buf)?;
        let resp = String::from_utf8_lossy(&buf[..n]);
        parse_read_response(&resp)
    }

    pub fn write_core_memory(&self, address: u32, data: &[u8]) -> io::Result<()> {
        let hex: String = data.iter().map(|b| format!("{:02x}", b)).collect();
        let cmd = format!("WRITE_CORE_MEMORY {:x} {}\n", address, hex);
        self.socket.send(cmd.as_bytes())?;

        // RetroArch's write ack (if any) isn't needed for correctness here -
        // best-effort drain so a stale reply doesn't desync the next read.
        let mut buf = [0u8; 256];
        let _ = self.socket.recv(&mut buf);
        Ok(())
    }
}

fn parse_read_response(resp: &str) -> io::Result<Vec<u8>> {
    let resp = resp.trim();
    let mut parts = resp.splitn(3, ' ');
    let tag = parts.next().unwrap_or("");
    let _addr = parts.next().unwrap_or("");
    let payload = parts.next().unwrap_or("").trim();

    if tag != "READ_CORE_MEMORY" {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("unexpected response: {resp}"),
        ));
    }
    if payload.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "empty payload (core has no descriptor for this address)",
        ));
    }

    payload
        .split_whitespace()
        .map(|h| u8::from_str_radix(h, 16))
        .collect::<Result<Vec<u8>, _>>()
        .map_err(|e| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("non-hex payload '{payload}': {e}"),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_successful_read_response() {
        let resp = "READ_CORE_MEMORY 2000000 12 34 ab cd\n";
        assert_eq!(
            parse_read_response(resp).unwrap(),
            vec![0x12, 0x34, 0xab, 0xcd]
        );
    }

    #[test]
    fn rejects_empty_payload() {
        let resp = "READ_CORE_MEMORY 2000000 \n";
        assert!(parse_read_response(resp).is_err());
    }

    #[test]
    fn rejects_non_hex_payload() {
        let resp = "READ_CORE_MEMORY 2000000 no descriptor for address\n";
        assert!(parse_read_response(resp).is_err());
    }

    #[test]
    fn rejects_unmapped_address_error_format() {
        // Exact format observed live against RetroArch 1.22.2 + melonDS core
        // for an address outside any mapped region.
        let resp = "READ_CORE_MEMORY 4000000 -1 no descriptor for address\n";
        assert!(parse_read_response(resp).is_err());
    }

    #[test]
    fn parses_uppercase_hex_bytes() {
        // Real RetroArch responses use uppercase hex pairs, e.g. reading the
        // White 2 (USA) cartridge game-code mirror returns ASCII "IRDO".
        let resp = "READ_CORE_MEMORY 2fffe0c 49 52 44 4F\n";
        assert_eq!(parse_read_response(resp).unwrap(), b"IRDO".to_vec());
    }
}
