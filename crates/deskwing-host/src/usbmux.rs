//! Client for Apple's USB multiplexer.
//!
//! "Apple Mobile Device Service", installed with iTunes or the Apple Devices
//! app, listens on a local TCP port. Once it accepts a `Connect` request, the
//! same socket becomes a raw tunnel to a TCP port on the iPad.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

use serde::{Deserialize, Serialize};

const MUXER_ADDR: SocketAddr = SocketAddr::new(std::net::IpAddr::V4(Ipv4Addr::LOCALHOST), 27015);
const TIMEOUT: Duration = Duration::from_secs(3);
const HEADER_LEN: usize = 16;
const MAX_REPLY_LEN: usize = 1024 * 1024;
const VERSION_PLIST: u32 = 1;
const MESSAGE_PLIST: u32 = 8;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("service USB d'Apple introuvable : installe iTunes, voir docs/installation.md")]
    ServiceUnavailable,
    #[error("branche l'iPad en USB et touche « Faire confiance » sur l'iPad")]
    NoDevice,
    #[error("l'app Deskwing n'est pas ouverte sur l'iPad")]
    AppNotRunning,
    #[error("l'iPad a été débranché")]
    DeviceGone,
    #[error("le service USB d'Apple a répondu avec le code {0}")]
    Refused(u64),
    #[error("échange avec le service USB d'Apple impossible : {0}")]
    Io(#[from] io::Error),
    #[error("réponse illisible du service USB d'Apple : {0}")]
    Plist(#[from] plist::Error),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub id: u64,
    pub serial: String,
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct Request {
    message_type: &'static str,
    client_version_string: &'static str,
    prog_name: &'static str,
    #[serde(rename = "DeviceID", skip_serializing_if = "Option::is_none")]
    device_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    port_number: Option<u16>,
}

impl Request {
    fn new(message_type: &'static str) -> Self {
        Self {
            message_type,
            client_version_string: concat!("deskwing-", env!("CARGO_PKG_VERSION")),
            prog_name: "deskwing",
            device_id: None,
            port_number: None,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ConnectReply {
    number: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct DeviceListReply {
    device_list: Vec<DeviceEntry>,
}

#[derive(Deserialize)]
struct DeviceEntry {
    #[serde(rename = "DeviceID")]
    id: u64,
    #[serde(rename = "Properties")]
    properties: DeviceProperties,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct DeviceProperties {
    connection_type: String,
    serial_number: String,
}

/// Lists the devices plugged in by cable. Devices paired over Wi-Fi are ignored.
pub fn list_devices() -> Result<Vec<Device>, Error> {
    list_devices_at(MUXER_ADDR)
}

/// Opens a tunnel to a TCP port of the device.
pub fn connect(device: &Device, port: u16) -> Result<TcpStream, Error> {
    connect_at(MUXER_ADDR, device, port)
}

fn list_devices_at(muxer: SocketAddr) -> Result<Vec<Device>, Error> {
    let mut stream = open(muxer)?;
    let reply: DeviceListReply = exchange(&mut stream, &Request::new("ListDevices"))?;
    Ok(reply
        .device_list
        .into_iter()
        .filter(|entry| entry.properties.connection_type == "USB")
        .map(|entry| Device {
            id: entry.id,
            serial: entry.properties.serial_number,
        })
        .collect())
}

fn connect_at(muxer: SocketAddr, device: &Device, port: u16) -> Result<TcpStream, Error> {
    let mut stream = open(muxer)?;
    let request = Request {
        device_id: Some(device.id),
        // The service expects the port in network byte order, even in a plist.
        port_number: Some(port.to_be()),
        ..Request::new("Connect")
    };
    let reply: ConnectReply = exchange(&mut stream, &request)?;
    match reply.number {
        0 => {
            stream.set_read_timeout(None)?;
            stream.set_write_timeout(None)?;
            Ok(stream)
        }
        2 => Err(Error::DeviceGone),
        3 => Err(Error::AppNotRunning),
        code => Err(Error::Refused(code)),
    }
}

fn open(muxer: SocketAddr) -> Result<TcpStream, Error> {
    let stream =
        TcpStream::connect_timeout(&muxer, TIMEOUT).map_err(|_| Error::ServiceUnavailable)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    stream.set_nodelay(true)?;
    Ok(stream)
}

fn exchange<R: serde::de::DeserializeOwned>(
    stream: &mut TcpStream,
    request: &Request,
) -> Result<R, Error> {
    let mut body = Vec::new();
    plist::to_writer_xml(&mut body, request)?;
    write_packet(stream, &body)?;
    Ok(plist::from_bytes(&read_packet(stream)?)?)
}

fn write_packet(writer: &mut impl Write, body: &[u8]) -> io::Result<()> {
    let mut packet = Vec::with_capacity(HEADER_LEN + body.len());
    let len = (HEADER_LEN + body.len()) as u32;
    for field in [len, VERSION_PLIST, MESSAGE_PLIST, 1] {
        packet.extend(field.to_le_bytes());
    }
    packet.extend(body);
    writer.write_all(&packet)
}

fn read_packet(reader: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut header = [0; HEADER_LEN];
    reader.read_exact(&mut header)?;
    let len = u32::from_le_bytes([header[0], header[1], header[2], header[3]]) as usize;
    if !(HEADER_LEN..=MAX_REPLY_LEN).contains(&len) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("invalid packet length {len}"),
        ));
    }
    let mut body = vec![0; len - HEADER_LEN];
    reader.read_exact(&mut body)?;
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread::{self, JoinHandle};

    /// Accepts one client, answers with `reply`, then echoes four bytes when
    /// the reply opens a tunnel. Returns the request it received.
    fn fake_muxer(reply: &'static str, echo: bool) -> (SocketAddr, JoinHandle<plist::Dictionary>) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let request = plist::from_bytes(&read_packet(&mut stream).unwrap()).unwrap();
            let body = format!("<plist version=\"1.0\"><dict>{reply}</dict></plist>");
            write_packet(&mut stream, body.as_bytes()).unwrap();
            if echo {
                let mut data = [0; 4];
                stream.read_exact(&mut data).unwrap();
                stream.write_all(&data).unwrap();
            }
            request
        });
        (addr, server)
    }

    fn ipad() -> Device {
        Device {
            id: 7,
            serial: "ABC".into(),
        }
    }

    #[test]
    fn lists_only_cabled_devices() {
        let (addr, server) = fake_muxer(
            "<key>DeviceList</key><array>
              <dict><key>DeviceID</key><integer>7</integer><key>Properties</key><dict>
                <key>ConnectionType</key><string>USB</string>
                <key>SerialNumber</key><string>ABC</string></dict></dict>
              <dict><key>DeviceID</key><integer>8</integer><key>Properties</key><dict>
                <key>ConnectionType</key><string>Network</string>
                <key>SerialNumber</key><string>ABC</string></dict></dict>
            </array>",
            false,
        );
        assert_eq!(list_devices_at(addr).unwrap(), [ipad()]);
        let request = server.join().unwrap();
        assert_eq!(request["MessageType"].as_string(), Some("ListDevices"));
    }

    #[test]
    fn connect_turns_the_socket_into_a_tunnel() {
        let (addr, server) = fake_muxer("<key>Number</key><integer>0</integer>", true);
        let mut tunnel = connect_at(addr, &ipad(), 7891).unwrap();
        tunnel.write_all(b"ping").unwrap();
        let mut echoed = [0; 4];
        tunnel.read_exact(&mut echoed).unwrap();
        assert_eq!(&echoed, b"ping");

        let request = server.join().unwrap();
        assert_eq!(request["DeviceID"].as_unsigned_integer(), Some(7));
        // 7891 is 0x1ED3, sent as 0xD31E.
        assert_eq!(request["PortNumber"].as_unsigned_integer(), Some(0xD31E));
    }

    #[test]
    fn reports_a_closed_app() {
        let (addr, server) = fake_muxer("<key>Number</key><integer>3</integer>", false);
        assert!(matches!(
            connect_at(addr, &ipad(), 7891),
            Err(Error::AppNotRunning)
        ));
        server.join().unwrap();
    }

    #[test]
    fn reports_a_missing_service() {
        // Bind then drop, so that nothing listens on the port.
        let addr = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .unwrap()
            .local_addr()
            .unwrap();
        assert!(matches!(
            list_devices_at(addr),
            Err(Error::ServiceUnavailable)
        ));
    }
}
