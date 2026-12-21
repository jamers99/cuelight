//! Phones and tablets on the same Wi-Fi.
//!
//! The laptop always serves on 127.0.0.1. Turning the remote on also listens
//! on the laptop's local network addresses. A device there gets the pages
//! freely, but can only control the lights after it sends the six-digit join
//! code (typed, or carried in the QR code), which gives it a cookie.

use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::sync::{Arc, OnceLock};

use axum::extract::{Request, State as AxState};
use axum::http::{header, HeaderMap, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;

use crate::access::{same_secret, LanListener, JOIN_TRIES};
use crate::{build_router, App, AppState};

const COOKIE: &str = "lights_remote";

/// Which listener a request came in on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Via {
    /// 127.0.0.1: the laptop itself.
    Local,
    /// A local network address: a phone or tablet.
    Lan(SocketAddr),
}

fn private(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private() || v4.is_link_local(),
        IpAddr::V6(_) => false,
    }
}

/// Wi-Fi and home routers mostly use 192.168, so those go first; container
/// and VPN bridges (172.x) go last.
fn rank(ip: &IpAddr) -> u8 {
    match ip {
        IpAddr::V4(v4) => match v4.octets() {
            [192, 168, ..] => 0,
            [10, ..] => 1,
            [169, 254, ..] => 3,
            _ => 2,
        },
        IpAddr::V6(_) => 4,
    }
}

/// Container, VM and VPN interfaces: a phone on the Wi-Fi can't reach these
/// addresses, so they'd only clutter the join address (Docker's 172.17.0.1).
/// Names as Linux, macOS and Windows (friendly names) give them.
fn virtual_interface(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    const PREFIXES: &[&str] = &[
        "docker",
        "br-",
        "veth",
        "virbr",
        "vmnet",
        "vboxnet",
        "waydroid",
        "lxcbr",
        "lxdbr",
        "podman",
        "cni",
        "flannel",
        "tun",
        "tap",
        "wg",
        "tailscale",
        "zt",
        "utun",
        "awdl",
        "llw",
        "bridge",
        "anpi",
    ];
    const CONTAINS: &[&str] = &["vethernet", "virtualbox", "vmware", "hyper-v", "wsl"];
    PREFIXES.iter().any(|p| n.starts_with(p)) || CONTAINS.iter().any(|c| n.contains(c))
}

/// The addresses to listen on for phones, best first.
pub fn lan_addresses(app: &App) -> Vec<IpAddr> {
    if let Some(list) = &app.lan_addrs {
        return list.clone();
    }
    let all: Vec<(String, IpAddr)> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| !i.is_loopback())
        .map(|i| (i.name.clone(), i.ip()))
        .filter(|(_, ip)| private(ip))
        .collect();
    // Skip virtual interfaces, unless they're all there is.
    let real: Vec<IpAddr> = all
        .iter()
        .filter(|(name, _)| !virtual_interface(name))
        .map(|(_, ip)| *ip)
        .collect();
    let mut ips = if real.is_empty() {
        all.into_iter().map(|(_, ip)| ip).collect()
    } else {
        real
    };
    ips.sort_by_key(rank);
    ips.dedup();
    ips
}

/// Start listening for phones. Errors when there's no network to listen on.
pub fn open_listeners(app: &Arc<App>) -> Result<(), String> {
    close_listeners(app);
    let ips = lan_addresses(app);
    if ips.is_empty() {
        return Err(
            "This computer isn't on a local network, so phones can't reach it. Join the Wi-Fi and try again."
                .into(),
        );
    }
    let mut opened = Vec::new();
    let mut last_error = None;
    for ip in ips {
        let addr = SocketAddr::new(ip, app.port);
        let std_listener = match std::net::TcpListener::bind(addr) {
            Ok(l) => l,
            Err(e) => {
                last_error = Some(format!("couldn't listen on {addr}: {e}"));
                continue;
            }
        };
        if std_listener.set_nonblocking(true).is_err() {
            continue;
        }
        let Ok(listener) = tokio::net::TcpListener::from_std(std_listener) else {
            continue;
        };
        let router = build_router(app, Via::Lan(addr));
        let (tx, rx) = oneshot::channel::<()>();
        tokio::spawn(async move {
            let _ = axum::serve(listener, router)
                .with_graceful_shutdown(async {
                    let _ = rx.await;
                })
                .await;
        });
        opened.push(LanListener {
            addr,
            stop: Some(tx),
        });
    }
    if opened.is_empty() {
        return Err(last_error.unwrap_or_else(|| "couldn't listen on the network".into()));
    }
    let mut access = app.access();
    access.listeners = opened;
    access.remote_problem = None;
    Ok(())
}

pub fn close_listeners(app: &App) {
    let mut access = app.access();
    for mut l in access.listeners.drain(..) {
        if let Some(stop) = l.stop.take() {
            let _ = stop.send(());
        }
    }
    drop(access);
    // Close devices' open connections too.
    app.remote_gate.send_modify(|g| *g += 1);
}

/// Turn the remote on or off. Turning it on makes a new join code.
pub fn set_remote(app: &Arc<App>, on: bool) -> Result<(), String> {
    {
        let mut access = app.access();
        access.remote_on = on;
        access.join_failures = 0;
        access.reached = false;
        if on {
            access.join_code = crate::access::random_code();
        }
    }
    app.remember("remote_on", on.into());
    if on {
        if let Err(e) = open_listeners(app) {
            app.access().remote_problem = Some(e.clone());
            return Err(e);
        }
    } else {
        close_listeners(app);
        app.access().remote_problem = None;
    }
    Ok(())
}

/// Forget every paired phone and tablet; they need the code again.
pub fn forget_devices(app: &App) {
    let devices = {
        let mut access = app.access();
        access.devices.clear();
        access.join_code = crate::access::random_code();
        access.devices_json()
    };
    app.remember("remote_devices", devices);
    app.remote_gate.send_modify(|g| *g += 1);
}

fn cookie_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == COOKIE)
        .map(|(_, v)| v.to_string())
}

/// The device on the other end is a paired phone or tablet, and the remote is
/// still on.
pub fn device_ok(app: &App, headers: &HeaderMap) -> bool {
    let Some(token) = cookie_token(headers) else {
        return false;
    };
    let access = app.access();
    access.remote_on && access.devices.iter().any(|d| same_secret(d, &token))
}

/// The Host header names the address we're listening on, so a web page on
/// some other site can't reach us through a DNS trick.
fn host_ok(via: Via, headers: &HeaderMap, port: u16) -> bool {
    let Some(host) = headers.get(header::HOST).and_then(|h| h.to_str().ok()) else {
        return false;
    };
    match via {
        Via::Local => {
            host == format!("127.0.0.1:{port}")
                || host == format!("localhost:{port}")
                || host == "127.0.0.1"
                || host == "localhost"
        }
        Via::Lan(addr) => host == addr.to_string(),
    }
}

/// Note that something on the network got through to a phone listener. Until
/// that happens the laptop's screen can suggest the firewall is in the way:
/// the laptop can't test that itself, because its own requests to its network
/// address never pass through the firewall.
pub(crate) async fn mark_reached(AxState(app): AppState, req: Request, next: Next) -> Response {
    let first = !std::mem::replace(&mut app.access().reached, true);
    if first {
        app.bump();
    }
    next.run(req).await
}

/// How to let phones through the firewall on this computer, for the Connect
/// panel. The screens hold the words; this says which steps apply.
#[derive(Debug, Clone, Serialize)]
pub struct FirewallHelp {
    /// "linux", "windows", "macos" or another `std::env::consts::OS`.
    pub os: &'static str,
    /// On Linux: "ufw" or "firewalld", when one is found.
    pub tool: Option<&'static str>,
    /// A command to open the port, when there's one to give.
    pub command: Option<String>,
    /// The Linux package opened the port when it was installed, so the
    /// firewall is less likely to be the problem.
    pub opened: bool,
}

pub fn firewall_help(port: u16) -> FirewallHelp {
    let os = std::env::consts::OS;
    let tool = if os == "linux" {
        linux_firewall()
    } else {
        None
    };
    // The Linux packages install a "Cuelight" profile for each firewall, for
    // the default port. Use it when it's there: the rule then reads as
    // Cuelight, and goes with the profile when the app is removed.
    let profile = |path: &str| port == crate::DEFAULT_PORT && Path::new(path).exists();
    let opened = os == "linux" && profile(OPENED_NOTE);
    let command = match (os, tool) {
        (_, Some("ufw")) if profile(UFW_PROFILE) => Some("sudo ufw allow Cuelight".to_string()),
        (_, Some("ufw")) => Some(format!("sudo ufw allow {port}/tcp")),
        (_, Some("firewalld")) if profile(FIREWALLD_SERVICE) => Some(
            "sudo firewall-cmd --permanent --add-service=cuelight && sudo firewall-cmd --reload"
                .to_string(),
        ),
        (_, Some("firewalld")) => Some(format!(
            "sudo firewall-cmd --permanent --add-port={port}/tcp && sudo firewall-cmd --reload"
        )),
        ("windows", _) => Some(format!(
            "netsh advfirewall firewall add rule name=\"Cuelight\" dir=in action=allow protocol=TCP localport={port} profile=private"
        )),
        _ => None,
    };
    FirewallHelp {
        os,
        tool,
        command,
        opened,
    }
}

/// Where the Linux packages put the firewall profiles (see `packaging/linux`).
const UFW_PROFILE: &str = "/etc/ufw/applications.d/cuelight";
const FIREWALLD_SERVICE: &str = "/usr/lib/firewalld/services/cuelight.xml";
/// Written by `packaging/linux/cuelight-firewall` when the package opened the
/// default port at install time, and removed when it closes it again.
const OPENED_NOTE: &str = "/var/lib/cuelight/firewall";

/// Which Linux firewall is in charge, from files anyone can read (asking the
/// tools themselves needs root). Looked up once.
fn linux_firewall() -> Option<&'static str> {
    static FOUND: OnceLock<Option<&'static str>> = OnceLock::new();
    *FOUND.get_or_init(|| {
        let has = |names: &[&str]| {
            ["/usr/sbin", "/usr/bin", "/sbin", "/bin"]
                .iter()
                .any(|d| names.iter().any(|n| Path::new(d).join(n).exists()))
        };
        let ufw_on = std::fs::read_to_string("/etc/ufw/ufw.conf")
            .is_ok_and(|c| c.lines().any(|l| l.trim() == "ENABLED=yes"));
        if ufw_on {
            Some("ufw")
        } else if has(&["firewall-cmd"]) {
            Some("firewalld")
        } else if has(&["ufw"]) {
            Some("ufw")
        } else {
            None
        }
    })
}

/// May this request control the lights?
pub fn allowed(app: &App, via: Via, headers: &HeaderMap) -> bool {
    if !host_ok(via, headers, app.port) {
        return false;
    }
    match via {
        Via::Local => crate::origin_ok(app, headers),
        Via::Lan(addr) => {
            let origin_ok = match headers.get(header::ORIGIN) {
                None => true,
                Some(o) => o.to_str().ok() == Some(format!("http://{addr}").as_str()),
            };
            origin_ok && device_ok(app, headers)
        }
    }
}

/// What the page needs to know before connecting.
pub(crate) async fn session_info(
    AxState(app): AppState,
    Extension(via): Extension<Via>,
    headers: HeaderMap,
) -> Response {
    let local = matches!(via, Via::Local);
    let paired = local || device_ok(&app, &headers);
    let remote_on = app.access().remote_on;
    Json(serde_json::json!({
        "remote": !local,
        "paired": paired,
        "remote_on": remote_on,
    }))
    .into_response()
}

#[derive(Deserialize)]
pub(crate) struct JoinBody {
    code: String,
}

/// A phone sends the join code and gets a cookie back.
pub(crate) async fn join(
    AxState(app): AppState,
    Extension(via): Extension<Via>,
    headers: HeaderMap,
    Json(body): Json<JoinBody>,
) -> Response {
    let Via::Lan(addr) = via else {
        return Json(serde_json::json!({"ok": true})).into_response();
    };
    if !host_ok(via, &headers, app.port) {
        return (StatusCode::FORBIDDEN, "wrong address").into_response();
    }
    if let Some(o) = headers.get(header::ORIGIN) {
        if o.to_str().ok() != Some(format!("http://{addr}").as_str()) {
            return (StatusCode::FORBIDDEN, "wrong page").into_response();
        }
    }
    let token = {
        let mut access = app.access();
        if !access.remote_on {
            return (
                StatusCode::FORBIDDEN,
                "The remote is turned off on the laptop.",
            )
                .into_response();
        }
        if access.join_failures >= JOIN_TRIES {
            return (
                StatusCode::TOO_MANY_REQUESTS,
                "Too many wrong codes. Turn the remote off and on again on the laptop for a new code.",
            )
                .into_response();
        }
        let code: String = body.code.chars().filter(|c| c.is_ascii_digit()).collect();
        if !same_secret(&code, &access.join_code) {
            access.join_failures += 1;
            return (StatusCode::UNAUTHORIZED, "That code isn't right.").into_response();
        }
        let token = access.pair_device();
        let devices = access.devices_json();
        drop(access);
        app.remember("remote_devices", devices);
        token
    };
    app.bump();
    (
        [(
            header::SET_COOKIE,
            format!("{COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age=31536000"),
        )],
        Json(serde_json::json!({"ok": true})),
    )
        .into_response()
}

/// The QR code for the first network address, carrying the join code.
pub(crate) async fn qr(
    AxState(app): AppState,
    Extension(via): Extension<Via>,
    headers: HeaderMap,
) -> Response {
    if !allowed(&app, via, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let (url, code) = {
        let access = app.access();
        let Some(first) = access.listeners.first() else {
            return (StatusCode::NOT_FOUND, "the remote is off").into_response();
        };
        (format!("http://{}/", first.addr), access.join_code.clone())
    };
    let link = format!("{url}#join={code}");
    let Ok(qr) = qrcode::QrCode::new(link.as_bytes()) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let svg = qr
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(240, 240)
        .quiet_zone(true)
        .build();
    (
        [
            (header::CONTENT_TYPE, "image/svg+xml"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        svg,
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_container_vm_and_vpn_interfaces() {
        for name in [
            "docker0",
            "br-3f2a9c",
            "veth12ab",
            "virbr0",
            "waydroid0",
            "tailscale0",
            "wg0",
            "utun3",
            "bridge100",
            "vEthernet (WSL)",
            "VirtualBox Host-Only Network",
            "VMware Network Adapter VMnet8",
        ] {
            assert!(virtual_interface(name), "{name}");
        }
        for name in [
            "wlp243s0",
            "wlan0",
            "eth0",
            "enp0s31f6",
            "en0",
            "Wi-Fi",
            "Ethernet",
            "br0",
        ] {
            assert!(!virtual_interface(name), "{name}");
        }
    }

    #[test]
    fn firewall_commands_use_the_port() {
        let help = firewall_help(7701);
        assert_eq!(help.os, std::env::consts::OS);
        if let Some(c) = &help.command {
            assert!(c.contains("7701"), "{c}");
        }
    }

    #[test]
    fn reads_the_cookie() {
        let mut h = HeaderMap::new();
        h.insert(
            header::COOKIE,
            "a=1; lights_remote=abc; b=2".parse().unwrap(),
        );
        assert_eq!(cookie_token(&h).as_deref(), Some("abc"));
    }

    #[test]
    fn host_must_be_ours() {
        let mut h = HeaderMap::new();
        h.insert(header::HOST, "127.0.0.1:7700".parse().unwrap());
        assert!(host_ok(Via::Local, &h, 7700));
        h.insert(header::HOST, "evil.example:7700".parse().unwrap());
        assert!(!host_ok(Via::Local, &h, 7700));
        let lan: SocketAddr = "192.168.1.5:7700".parse().unwrap();
        h.insert(header::HOST, "192.168.1.5:7700".parse().unwrap());
        assert!(host_ok(Via::Lan(lan), &h, 7700));
        assert!(!host_ok(Via::Local, &h, 7700));
    }

    #[test]
    fn wifi_addresses_come_first() {
        let mut ips: Vec<IpAddr> = ["172.17.0.1", "10.0.0.4", "192.168.1.5"]
            .iter()
            .map(|s| s.parse().unwrap())
            .collect();
        ips.sort_by_key(rank);
        assert_eq!(ips[0].to_string(), "192.168.1.5");
        assert_eq!(ips[2].to_string(), "172.17.0.1");
    }
}
