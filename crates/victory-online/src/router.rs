//! Letting the session in from outside the home network.
//!
//! A home router passes nothing in from the internet unless told to. Most
//! can be told by a program on the home network (UPnP's "Internet Gateway
//! Device"): the host asks it to pass the session's UDP port on to this PC
//! for as long as it hosts, and takes that back when it stops. Friends
//! outside then join the router's outside address.
//!
//! This is the host's choice (`VICTORY_ONLINE_INTERNET=1`): it opens a door,
//! and a session behind it should have a password.
//!
//! How it goes, all on the home network: a search datagram (SSDP) to the
//! multicast address every such router listens on, and to the usual router
//! address; the router answers with where its description is; the
//! description (XML) names its port-mapping service and where to send
//! requests; the requests are small SOAP posts. No library: the few
//! messages are written and read here.
//!
//! It cannot help where the router's own outside address is not a public
//! one (another router in front, or a provider that shares addresses):
//! [`Gateway::outside_address`] tells, and [`is_public`] says which it is.
//! Then only a server everyone can reach helps (`xmem-online-server` on a
//! public machine), or a private network such as Tailscale.

use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

/// How long one request to the router may take.
const PATIENCE: Duration = Duration::from_secs(4);
/// What the mapping is called in the router's own list.
const DESCRIPTION: &str = "xmem online";

/// A router that maps ports for programs: where its requests go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gateway {
    /// `address:port` of the router's request server.
    host: String,
    /// The path requests are posted to.
    control: String,
    /// The service's full name, which every request repeats.
    service: String,
}

/// What a router said no with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub code: u32,
    pub text: String,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.code {
            0 => write!(f, "{}", self.text),
            code => write!(f, "the router refused ({code} {})", self.text),
        }
    }
}

fn refused(text: impl Into<String>) -> Refused {
    Refused {
        code: 0,
        text: text.into(),
    }
}

/// The text between `<name>` and `</name>` in `xml`, from `from` on.
fn tag<'a>(xml: &'a str, name: &str, from: usize) -> Option<(&'a str, usize)> {
    let open = format!("<{name}>");
    let start = xml.get(from..)?.find(&open)? + from + open.len();
    let end = xml[start..].find(&format!("</{name}>"))? + start;
    Some((xml[start..end].trim(), end))
}

/// `http://host[:port]/path` in its two parts.
fn split_url(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix("http://")?;
    let (host, path) = match rest.find('/') {
        Some(at) => (&rest[..at], &rest[at..]),
        None => (rest, "/"),
    };
    let host = if host.contains(':') {
        host.to_owned()
    } else {
        format!("{host}:80")
    };
    Some((host, path.to_owned()))
}

/// One request to `host`, answered and closed: the status and the body.
fn http(host: &str, request: &str) -> io::Result<(u16, String)> {
    let addr = host
        .to_socket_addrs()?
        .next()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no address"))?;
    let mut stream = TcpStream::connect_timeout(&addr, PATIENCE)?;
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    stream.write_all(request.as_bytes())?;
    let mut answer = Vec::new();
    // No more than a description's worth: a router's is a few KiB.
    stream.take(1 << 20).read_to_end(&mut answer)?;
    let answer = String::from_utf8_lossy(&answer);
    let status = answer
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let body = answer
        .split_once("\r\n\r\n")
        .map_or("", |(_, body)| body)
        .to_owned();
    Ok((status, body))
}

impl Gateway {
    /// The gateway whose description is at `location`, if it has a
    /// port-mapping service.
    pub fn at(location: &str) -> Option<Gateway> {
        let (host, path) = split_url(location)?;
        let request = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
        let (status, body) = http(&host, &request).ok()?;
        if status != 200 {
            return None;
        }
        Gateway::described(&host, &body)
    }

    /// The gateway `description` (its XML, served by `host`) tells of.
    fn described(host: &str, description: &str) -> Option<Gateway> {
        let mut from = 0;
        while let Some((service, after)) = tag(description, "serviceType", from) {
            from = after;
            if !service.contains(":service:WANIPConnection:")
                && !service.contains(":service:WANPPPConnection:")
            {
                continue;
            }
            // Its request path follows within the same service.
            let (control, _) = tag(description, "controlURL", after)?;
            let (host, control) = match split_url(control) {
                Some(absolute) => absolute,
                None if control.starts_with('/') => (host.to_owned(), control.to_owned()),
                None => (host.to_owned(), format!("/{control}")),
            };
            return Some(Gateway {
                host,
                control,
                service: service.to_owned(),
            });
        }
        None
    }

    /// One request of the service: `action` with its `arguments` in order.
    fn ask(&self, action: &str, arguments: &[(&str, String)]) -> Result<String, Refused> {
        let mut inner = String::new();
        for (name, value) in arguments {
            inner.push_str(&format!("<{name}>{value}</{name}>"));
        }
        let body = format!(
            "<?xml version=\"1.0\"?>\
             <s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" \
             s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\">\
             <s:Body><u:{action} xmlns:u=\"{service}\">{inner}</u:{action}></s:Body></s:Envelope>",
            service = self.service
        );
        let request = format!(
            "POST {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: text/xml; charset=\"utf-8\"\r\n\
             SOAPAction: \"{service}#{action}\"\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n{body}",
            path = self.control,
            host = self.host,
            service = self.service,
            len = body.len()
        );
        let (status, answer) =
            http(&self.host, &request).map_err(|e| refused(format!("the router did not answer: {e}")))?;
        if status == 200 {
            return Ok(answer);
        }
        Err(Refused {
            code: tag(&answer, "errorCode", 0)
                .and_then(|(c, _)| c.parse().ok())
                .unwrap_or(u32::from(status)),
            text: tag(&answer, "errorDescription", 0)
                .map_or_else(|| "no reason given".to_owned(), |(t, _)| t.to_owned()),
        })
    }

    /// The router's address as the internet sees it.
    pub fn outside_address(&self) -> Option<IpAddr> {
        let answer = self.ask("GetExternalIPAddress", &[]).ok()?;
        tag(&answer, "NewExternalIPAddress", 0)?.0.parse().ok()
    }

    /// Has the router pass UDP `port` from outside on to `to` (this PC) for
    /// `lease_s` seconds, or until [`Gateway::close`]. A router that only
    /// keeps mappings without an end (its error 725) is asked for that.
    pub fn open(&self, port: u16, to: Ipv4Addr, lease_s: u32) -> Result<(), Refused> {
        let map = |lease: u32| {
            self.ask(
                "AddPortMapping",
                &[
                    ("NewRemoteHost", String::new()),
                    ("NewExternalPort", port.to_string()),
                    ("NewProtocol", "UDP".into()),
                    ("NewInternalPort", port.to_string()),
                    ("NewInternalClient", to.to_string()),
                    ("NewEnabled", "1".into()),
                    ("NewPortMappingDescription", DESCRIPTION.into()),
                    ("NewLeaseDuration", lease.to_string()),
                ],
            )
        };
        match map(lease_s) {
            Err(Refused { code: 725, .. }) => map(0).map(|_| ()),
            other => other.map(|_| ()),
        }
    }

    /// Takes the mapping of UDP `port` back.
    pub fn close(&self, port: u16) -> Result<(), Refused> {
        self.ask(
            "DeletePortMapping",
            &[
                ("NewRemoteHost", String::new()),
                ("NewExternalPort", port.to_string()),
                ("NewProtocol", "UDP".into()),
            ],
        )
        .map(|_| ())
    }

    /// The router's own address on the home network.
    pub fn address(&self) -> Option<IpAddr> {
        self.host.to_socket_addrs().ok()?.next().map(|a| a.ip())
    }
}

/// This PC's address on the network that leads to `towards` (no packet is
/// sent: the system only says which of its addresses it would use).
pub fn local_address(towards: IpAddr) -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect(SocketAddr::new(towards, 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !ip.is_unspecified() && !ip.is_loopback() => Some(ip),
        _ => None,
    }
}

/// This PC's address on its home network: the one its way out starts from.
pub fn home_address() -> Option<Ipv4Addr> {
    // Any address beyond the home network shows the way out; nothing is sent.
    local_address(IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1)))
}

/// Whether `address` can be reached from anywhere on the internet: not a
/// home network's, not a provider's shared range, not this machine's own.
pub fn is_public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(ip) => {
            let o = ip.octets();
            !(ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_unspecified()
                || ip.is_broadcast()
                || ip.is_multicast()
                // 100.64.0.0/10: shared by a provider among its customers
                // (and used by private networks such as Tailscale).
                || (o[0] == 100 && (64..128).contains(&o[1])))
        }
        IpAddr::V6(ip) => !(ip.is_loopback() || ip.is_unspecified() || ip.is_multicast()),
    }
}

/// Looks for a router on the home network that maps ports, for at most
/// `wait`.
pub fn find(wait: Duration) -> Option<Gateway> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.set_read_timeout(Some(Duration::from_millis(250))).ok()?;
    let mut to: Vec<SocketAddr> = vec!["239.255.255.250:1900".parse().expect("an address")];
    // Also asked directly: the router is nearly always the first address of
    // the home network, and some systems do not let multicast out.
    if let Some(home) = home_address() {
        let o = home.octets();
        to.push(SocketAddr::from(([o[0], o[1], o[2], 1], 1900)));
    }
    for kind in [
        "urn:schemas-upnp-org:device:InternetGatewayDevice:1",
        "urn:schemas-upnp-org:device:InternetGatewayDevice:2",
        "urn:schemas-upnp-org:service:WANIPConnection:1",
    ] {
        let search = format!(
            "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 1\r\nST: {kind}\r\n\r\n"
        );
        for addr in &to {
            let _ = socket.send_to(search.as_bytes(), addr);
        }
    }
    let until = Instant::now() + wait;
    let mut tried: Vec<String> = Vec::new();
    let mut buffer = [0u8; 2048];
    while Instant::now() < until {
        let Ok((len, _)) = socket.recv_from(&mut buffer) else {
            continue;
        };
        let answer = String::from_utf8_lossy(&buffer[..len]);
        let Some(location) = answer.lines().find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.trim().eq_ignore_ascii_case("location").then(|| value.trim().to_owned())
        }) else {
            continue;
        };
        if tried.contains(&location) {
            continue;
        }
        if let Some(gateway) = Gateway::at(&location) {
            return Some(gateway);
        }
        tried.push(location);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    const DESCRIPTION_XML: &str = "<?xml version=\"1.0\"?><root><device>\
        <deviceType>urn:schemas-upnp-org:device:InternetGatewayDevice:1</deviceType>\
        <serviceList><service><serviceType>urn:schemas-upnp-org:service:Layer3Forwarding:1</serviceType>\
        <controlURL>/ctl/L3F</controlURL></service></serviceList>\
        <deviceList><device><deviceList><device><serviceList><service>\
        <serviceType>urn:schemas-upnp-org:service:WANIPConnection:1</serviceType>\
        <serviceId>urn:upnp-org:serviceId:WANIPConn1</serviceId>\
        <controlURL>/ctl/IPConn</controlURL><eventSubURL>/evt/IPConn</eventSubURL>\
        </service></serviceList></device></deviceList></device></deviceList></device></root>";

    /// A router of this test's own: it serves the description above, keeps
    /// what it is asked to map, and refuses a mapping with an end if
    /// `permanent_only`.
    fn router(permanent_only: bool) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let host = listener.local_addr().expect("addr").to_string();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&asked);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream);
                let mut head = String::new();
                let mut length = 0usize;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = v.trim().parse().unwrap_or(0);
                    }
                    head.push_str(&line);
                }
                let mut body = vec![0u8; length];
                let _ = reader.read_exact(&mut body);
                let body = String::from_utf8_lossy(&body).into_owned();
                let (status, answer) = if head.starts_with("GET /desc.xml") {
                    ("200 OK", DESCRIPTION_XML.to_owned())
                } else if !head.starts_with("POST /ctl/IPConn") {
                    ("404 Not Found", String::new())
                } else if body.contains("GetExternalIPAddress") {
                    (
                        "200 OK",
                        "<s:Envelope><s:Body><u:GetExternalIPAddressResponse>\
                         <NewExternalIPAddress>203.0.113.7</NewExternalIPAddress>\
                         </u:GetExternalIPAddressResponse></s:Body></s:Envelope>"
                            .to_owned(),
                    )
                } else if body.contains("AddPortMapping")
                    && permanent_only
                    && !body.contains("<NewLeaseDuration>0</NewLeaseDuration>")
                {
                    (
                        "500 Internal Server Error",
                        "<s:Envelope><s:Body><s:Fault><detail><UPnPError><errorCode>725</errorCode>\
                         <errorDescription>OnlyPermanentLeasesSupported</errorDescription>\
                         </UPnPError></detail></s:Fault></s:Body></s:Envelope>"
                            .to_owned(),
                    )
                } else {
                    log.lock().unwrap().push(body);
                    ("200 OK", "<s:Envelope><s:Body/></s:Envelope>".to_owned())
                };
                let mut stream = reader.into_inner();
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                    answer.len()
                );
            }
        });
        (host, asked)
    }

    #[test]
    fn a_router_is_known_by_its_description() {
        let gateway = Gateway::described("192.168.1.1:5000", DESCRIPTION_XML).expect("a gateway");
        assert_eq!(
            gateway,
            Gateway {
                host: "192.168.1.1:5000".into(),
                control: "/ctl/IPConn".into(),
                service: "urn:schemas-upnp-org:service:WANIPConnection:1".into(),
            }
        );
        // One that maps nothing is none.
        assert_eq!(Gateway::described("h:1", "<root><serviceType>urn:x:service:Other:1</serviceType></root>"), None);
        // A request path given in full keeps its own host.
        let full = DESCRIPTION_XML.replace("/ctl/IPConn", "http://10.0.0.1:49152/ctl");
        let gateway = Gateway::described("192.168.1.1:5000", &full).expect("a gateway");
        assert_eq!((gateway.host.as_str(), gateway.control.as_str()), ("10.0.0.1:49152", "/ctl"));
    }

    #[test]
    fn a_port_is_opened_and_taken_back() {
        let (host, asked) = router(false);
        let gateway = Gateway::at(&format!("http://{host}/desc.xml")).expect("the router");
        assert_eq!(gateway.outside_address(), Some("203.0.113.7".parse().unwrap()));
        gateway.open(47600, Ipv4Addr::new(192, 168, 1, 20), 7200).expect("opened");
        gateway.close(47600).expect("closed");
        let asked = asked.lock().unwrap();
        assert_eq!(asked.len(), 2);
        for part in [
            "<u:AddPortMapping xmlns:u=\"urn:schemas-upnp-org:service:WANIPConnection:1\">",
            "<NewExternalPort>47600</NewExternalPort>",
            "<NewProtocol>UDP</NewProtocol>",
            "<NewInternalPort>47600</NewInternalPort>",
            "<NewInternalClient>192.168.1.20</NewInternalClient>",
            "<NewLeaseDuration>7200</NewLeaseDuration>",
        ] {
            assert!(asked[0].contains(part), "{part} in {}", asked[0]);
        }
        assert!(asked[1].contains("<u:DeletePortMapping") && asked[1].contains("<NewExternalPort>47600</NewExternalPort>"));
    }

    #[test]
    fn a_router_that_keeps_mappings_without_an_end_is_asked_for_that() {
        let (host, asked) = router(true);
        let gateway = Gateway::at(&format!("http://{host}/desc.xml")).expect("the router");
        gateway.open(47600, Ipv4Addr::new(192, 168, 1, 20), 7200).expect("opened");
        let asked = asked.lock().unwrap();
        assert_eq!(asked.len(), 1);
        assert!(asked[0].contains("<NewLeaseDuration>0</NewLeaseDuration>"));
    }

    #[test]
    fn a_router_that_is_not_there_is_no_gateway_and_a_no_says_why() {
        assert_eq!(Gateway::at("http://127.0.0.1:1/desc.xml"), None);
        assert_eq!(Gateway::at("not a url"), None);
        let (host, _) = router(false);
        let wrong = Gateway {
            host,
            control: "/nowhere".into(),
            service: "urn:schemas-upnp-org:service:WANIPConnection:1".into(),
        };
        let no = wrong.open(1, Ipv4Addr::LOCALHOST, 0).expect_err("refused");
        assert_eq!(no.code, 404);
    }

    #[test]
    fn only_addresses_the_internet_can_reach_are_public() {
        for (address, public) in [
            ("203.0.113.7", true),
            ("8.8.8.8", true),
            ("192.168.1.20", false),
            ("10.1.2.3", false),
            ("172.20.0.1", false),
            ("100.64.0.1", false),
            ("100.101.102.103", false),
            ("100.128.0.1", true),
            ("127.0.0.1", false),
            ("169.254.1.1", false),
        ] {
            assert_eq!(is_public(address.parse().unwrap()), public, "{address}");
        }
    }
}
