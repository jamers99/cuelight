//! Agents over MCP and phones over the "Wi-Fi" (127.0.0.2 stands in for the
//! laptop's network address), against the real server.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use server::Config;
use server::output::OutputKind;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lights-access-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Start from the church rig, as if it had been set up before (a first run
/// has an empty stage). Leaves a show that's already there alone.
fn seed_church_rig(data: &std::path::Path) {
    let path = data.join("shows/My show.json");
    if !path.exists() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        engine::showfile::save(&path, &engine::Show::church_rig("My show"), false).unwrap();
    }
}

fn config(data: &std::path::Path) -> Config {
    seed_church_rig(data);
    Config {
        port: 0,
        data_dir: data.to_path_buf(),
        show: None,
        ui_dir: None,
        output: Some(OutputKind::Sim),
        enttec_port: None,
        dev: false,
        lan_addrs: Some(vec!["127.0.0.2".parse().unwrap()]),
        controller: false,
    }
}

struct Http {
    status: u16,
    headers: String,
    body: String,
}

impl Http {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("{e}: {}", self.body))
    }
}

/// A tiny HTTP/1.1 client, enough for these tests.
async fn http(
    addr: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> Http {
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n");
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    if !body.is_empty() {
        req.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            body.len()
        ));
    }
    req.push_str("\r\n");
    req.push_str(body);
    stream.write_all(req.as_bytes()).await.unwrap();
    let mut raw = Vec::new();
    tokio::time::timeout(Duration::from_secs(10), stream.read_to_end(&mut raw))
        .await
        .expect("response in time")
        .unwrap();
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head[9..12].parse().unwrap();
    // Undo chunked encoding, which axum uses for some bodies.
    let body = if head.to_lowercase().contains("transfer-encoding: chunked") {
        let mut out = String::new();
        let mut rest = body;
        while let Some((size, after)) = rest.split_once("\r\n") {
            let n = usize::from_str_radix(size.trim(), 16).unwrap_or(0);
            if n == 0 {
                break;
            }
            out.push_str(&after[..n]);
            rest = &after[n + 2..];
        }
        out
    } else {
        body.to_string()
    };
    Http {
        status,
        headers: head.to_string(),
        body,
    }
}

async fn connect(addr: SocketAddr, headers: &[(&str, &str)]) -> Result<Ws, String> {
    let mut req = format!("ws://{addr}/ws").into_client_request().unwrap();
    for (k, v) in headers {
        let name: tokio_tungstenite::tungstenite::http::HeaderName = k.parse().unwrap();
        req.headers_mut().insert(name, v.parse().unwrap());
    }
    tokio_tungstenite::connect_async(req)
        .await
        .map(|(ws, _)| ws)
        .map_err(|e| e.to_string())
}

async fn next_of(ws: &mut Ws, kind: &str) -> Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let msg = tokio::time::timeout_at(deadline, ws.next())
            .await
            .unwrap_or_else(|_| panic!("no {kind} message"))
            .unwrap()
            .unwrap();
        if let Message::Text(t) = msg {
            let v: Value = serde_json::from_str(&t).unwrap();
            if v["type"] == kind {
                return v;
            }
        }
    }
}

async fn state_where(ws: &mut Ws, pred: impl Fn(&Value) -> bool) -> Value {
    for _ in 0..80 {
        let v = next_of(ws, "state").await;
        if pred(&v) {
            return v;
        }
    }
    panic!("state never matched");
}

async fn send(ws: &mut Ws, v: Value) {
    ws.send(Message::Text(v.to_string().into())).await.unwrap();
}

struct Mcp {
    addr: SocketAddr,
    token: String,
    next_id: u64,
}

impl Mcp {
    async fn rpc(&mut self, method: &str, params: Value) -> Http {
        self.next_id += 1;
        let body =
            json!({"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params});
        let auth = format!("Bearer {}", self.token);
        http(
            self.addr,
            "POST",
            "/mcp",
            &[
                ("Authorization", &auth),
                ("Accept", "application/json, text/event-stream"),
            ],
            &body.to_string(),
        )
        .await
    }

    /// Call a tool; returns (text, is_error).
    async fn tool(&mut self, name: &str, args: Value) -> (String, bool) {
        let r = self
            .rpc("tools/call", json!({"name": name, "arguments": args}))
            .await;
        assert_eq!(r.status, 200, "{}", r.body);
        let v = r.json();
        let res = &v["result"];
        (
            res["content"][0]["text"].as_str().unwrap_or("").to_string(),
            res["isError"].as_bool().unwrap_or(false),
        )
    }
}

#[tokio::test]
async fn agents_set_up_a_show_over_mcp() {
    let dir = temp_dir("mcp");
    let running = server::start(config(&dir)).await.unwrap();
    let addr = running.addr;
    let mut ws = connect(addr, &[]).await.unwrap();
    let first = next_of(&mut ws, "state").await;
    let token = first["meta"]["agents"]["token"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        first["meta"]["agents"]["connect_command"]
            .as_str()
            .unwrap()
            .contains(&token)
    );

    // Off by default.
    let mut mcp = Mcp {
        addr,
        token: token.clone(),
        next_id: 0,
    };
    let r = mcp
        .rpc("initialize", json!({"protocolVersion": "2025-06-18"}))
        .await;
    assert_eq!(r.status, 403);
    assert!(r.body.contains("turned off"), "{}", r.body);

    send(&mut ws, json!({"type": "set_agents", "on": true})).await;
    state_where(&mut ws, |v| v["meta"]["agents"]["on"] == true).await;

    // Wrong token.
    let mut bad = Mcp {
        addr,
        token: "nope".into(),
        next_id: 0,
    };
    assert_eq!(bad.rpc("tools/list", json!({})).await.status, 403);

    // Other web pages can't, even with the token.
    let r = http(
        addr,
        "POST",
        "/mcp",
        &[
            ("Authorization", &format!("Bearer {token}")),
            ("Origin", "https://evil.example"),
        ],
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
    )
    .await;
    assert_eq!(r.status, 403);

    let r = mcp.rpc("initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}})).await;
    assert_eq!(r.status, 200);
    let init = r.json();
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    assert!(
        init["result"]["instructions"]
            .as_str()
            .unwrap()
            .contains("record_cue")
    );

    // Notifications get 202 and no body.
    let r = http(
        addr,
        "POST",
        "/mcp",
        &[("Authorization", &format!("Bearer {token}"))],
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
    )
    .await;
    assert_eq!(r.status, 202);

    let list = mcp.rpc("tools/list", json!({})).await.json();
    let names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    for want in [
        "get_show",
        "add_lights",
        "set_lights",
        "record_cue",
        "search_fixtures",
    ] {
        assert!(names.contains(&want), "{want} missing from {names:?}");
    }

    // Patch four more lights from QLC+'s library.
    let (found, err) = mcp
        .tool("search_fixtures", json!({"query": "generic rgb"}))
        .await;
    assert!(!err, "{found}");
    let (added, err) = mcp
        .tool(
            "add_lights",
            json!({"manufacturer": "Generic", "model": "Generic RGB", "mode": "RGB", "count": 4, "name": "Cyc", "group": "Cyc"}),
        )
        .await;
    assert!(!err, "{added}");
    assert!(added.starts_with("Added 4 lights"), "{added}");

    // A wrong mode explains itself.
    let (msg, err) = mcp
        .tool(
            "add_lights",
            json!({"manufacturer": "Generic", "model": "Generic RGB", "mode": "Nope"}),
        )
        .await;
    assert!(err && msg.contains("modes are"), "{msg}");

    // Aim one beam; giving only beam_x keeps the default depth.
    let (msg, err) = mcp
        .tool("update_light", json!({"id": "q12-ll", "beam_x": 0.5}))
        .await;
    assert!(!err, "{msg}");
    let st = state_where(&mut ws, |v| {
        v["state"]["show"]["lights"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l["id"] == "q12-ll" && !l["beam"].is_null())
    })
    .await;
    let l = st["state"]["show"]["lights"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["id"] == "q12-ll")
        .unwrap()
        .clone();
    assert_eq!(l["beam"]["x"], 0.5);
    assert!(l["beam"]["y"].as_f64().unwrap() > 0.2);

    // Build two cues.
    let (msg, err) = mcp
        .tool(
            "set_lights",
            json!({"groups": ["Cyc"], "intensity": 80, "color": "deep blue", "clear_others": true}),
        )
        .await;
    assert!(!err, "{msg}");
    let (msg, err) = mcp
        .tool("record_cue", json!({"name": "Night sky", "fade": 5}))
        .await;
    assert!(!err && msg.contains("cue 1"), "{msg}");
    let (msg, err) = mcp
        .tool("set_lights", json!({"groups": ["Left stand", "Right stand"], "intensity": 100, "color": "warm white"}))
        .await;
    assert!(!err, "{msg}");
    let (msg, err) = mcp.tool("record_cue", json!({"name": "Morning"})).await;
    assert!(!err && msg.contains("cue 2"), "{msg}");

    let (show, _) = mcp.tool("get_show", json!({})).await;
    let show: Value = serde_json::from_str(&show).unwrap();
    assert_eq!(show["lights"].as_array().unwrap().len(), 10);
    assert_eq!(show["cues"][0]["name"], "Night sky");
    assert_eq!(show["cues"][0]["fade"], 5.0);
    let night = &show["cues"][0]["lights_on"];
    assert_eq!(night.as_object().unwrap().len(), 4, "only the cyc: {night}");
    assert_eq!(show["cues"][1]["lights_on"].as_object().unwrap().len(), 10);

    // The app's screens see the agent's work and its activity line. The
    // activity line is noted just after the cue lands, so wait for both
    // rather than taking the first state with two cues.
    let st = state_where(&mut ws, |v| {
        v["state"]["show"]["cues"].as_array().unwrap().len() == 2
            && v["meta"]["agents"]["activity"]
                .as_array()
                .unwrap()
                .iter()
                .any(|a| a["text"].as_str().unwrap().contains("Recorded cue 2"))
    })
    .await;
    assert_eq!(st["meta"]["agents"]["busy"], true);

    // Show mode: agents can look but not change anything.
    send(&mut ws, json!({"type": "set_show_mode", "on": true})).await;
    state_where(&mut ws, |v| v["meta"]["show_mode"] == true).await;
    let (msg, err) = mcp.tool("record_cue", json!({})).await;
    assert!(err && msg.contains("Show mode"), "{msg}");
    let (_, err) = mcp.tool("get_stage", json!({})).await;
    assert!(!err);
    send(&mut ws, json!({"type": "set_show_mode", "on": false})).await;
    state_where(&mut ws, |v| v["meta"]["show_mode"] == false).await;

    // Agents can't start a line check, or change the lights during one.
    let tools = mcp.rpc("tools/list", json!({})).await.body;
    assert!(!tools.contains("start_line_check") && !tools.contains("cable_order"));
    let (msg, err) = mcp.tool("start_line_check", json!({})).await;
    assert!(err && msg.contains("no tool"), "{msg}");
    let running_check = |v: &Value| v["state"]["line_check"].is_object();
    send(&mut ws, json!({"type": "start_line_check"})).await;
    state_where(&mut ws, running_check).await;
    let (stage, _) = mcp.tool("get_stage", json!({})).await;
    assert!(stage.contains("\"line_check\": true"), "{stage}");
    let (msg, err) = mcp
        .tool("set_lights", json!({"all": true, "intensity": 50}))
        .await;
    assert!(err && msg.contains("line check"), "{msg}");
    send(&mut ws, json!({"type": "stop_line_check"})).await;
    state_where(&mut ws, |v| !running_check(v)).await;

    // The app's "Color lights" and "White lights" buttons work as groups too.
    let (show, _) = mcp.tool("get_show", json!({})).await;
    let show: Value = serde_json::from_str(&show).unwrap();
    let groups = show["groups"].as_array().unwrap();
    assert!(groups.contains(&json!("Color lights")), "{groups:?}");
    assert!(groups.contains(&json!("White lights")), "{groups:?}");
    let lights = show["lights"].as_array().unwrap();
    let count = |color: bool| lights.iter().filter(|l| l["color"] == color).count();
    let (msg, err) = mcp
        .tool(
            "set_lights",
            json!({"groups": ["color lights"], "intensity": 60, "color": "Amber", "clear_others": true}),
        )
        .await;
    assert!(!err, "{msg}");
    assert_eq!(
        msg,
        format!("Set {} lights to 60% amber, others off", count(true))
    );
    let (msg, err) = mcp
        .tool(
            "set_lights",
            json!({"groups": ["White lights"], "intensity": 40}),
        )
        .await;
    assert!(
        !err && msg.starts_with(&format!("Set {} light", count(false))),
        "{msg}"
    );
    let (msg, err) = mcp
        .tool("set_lights", json!({"groups": ["Nope"], "intensity": 40}))
        .await;
    assert!(err && msg.contains("\"Color lights\""), "{msg}");
    let (msg, _) = mcp
        .tool(
            "set_lights",
            json!({"lights": ["q12-ll"], "color": "#ff8000"}),
        )
        .await;
    assert!(msg.ends_with("#ff8000"), "{msg}");
    let (msg, err) = mcp.tool("record_cue", json!({"name": "Amber"})).await;
    assert!(!err && !msg.contains("off in this cue"), "{msg}");

    // A cue with every light off says so.
    let (msg, err) = mcp
        .tool("set_lights", json!({"all": true, "intensity": 0}))
        .await;
    assert!(!err, "{msg}");
    let (msg, err) = mcp.tool("record_cue", json!({"name": "Dark"})).await;
    assert!(!err && msg.contains("Every light is off"), "{msg}");

    // Copying a cue puts the copy right below it.
    let (msg, err) = mcp.tool("copy_cue", json!({"number": 1})).await;
    assert_eq!(msg, "Copied cue 1 to cue 2 \"Night sky copy\"");
    assert!(!err);
    let (show, _) = mcp.tool("get_show", json!({})).await;
    let show: Value = serde_json::from_str(&show).unwrap();
    assert_eq!(show["cues"][1]["name"], "Night sky copy");
    assert_eq!(show["cues"][1]["fade"], 5.0);
    assert_eq!(show["cues"][1]["lights_on"], show["cues"][0]["lights_on"]);

    // A new show for another stage starts empty when asked.
    let (msg, err) = mcp
        .tool(
            "new_show",
            json!({"name": "Fellowship hall", "keep_lights": false}),
        )
        .await;
    assert!(!err && msg.ends_with("with an empty stage"), "{msg}");
    let (show, _) = mcp.tool("get_show", json!({})).await;
    let show: Value = serde_json::from_str(&show).unwrap();
    assert_eq!(show["lights"], json!([]), "{show}");

    // Stop agents.
    send(&mut ws, json!({"type": "set_agents", "on": false})).await;
    state_where(&mut ws, |v| v["meta"]["agents"]["on"] == false).await;
    assert_eq!(mcp.rpc("tools/list", json!({})).await.status, 403);

    running.shutdown().await;

    // The token is the same next time, so Claude Code's setup keeps working.
    let running = server::start(config(&dir)).await.unwrap();
    let mut ws = connect(running.addr, &[]).await.unwrap();
    let again = next_of(&mut ws, "state").await;
    assert_eq!(again["meta"]["agents"]["token"], token);
    running.shutdown().await;
}

#[tokio::test]
async fn phones_join_with_the_code() {
    let dir = temp_dir("remote");
    let running = server::start(config(&dir)).await.unwrap();
    let port = running.addr.port();
    let lan: SocketAddr = format!("127.0.0.2:{port}").parse().unwrap();
    let mut laptop = connect(running.addr, &[]).await.unwrap();
    next_of(&mut laptop, "state").await;

    // Nothing listens on the network until the remote is on.
    assert!(tokio::net::TcpStream::connect(lan).await.is_err());

    send(&mut laptop, json!({"type": "set_remote", "on": true})).await;
    let st = state_where(&mut laptop, |v| v["meta"]["remote"]["on"] == true).await;
    let remote = &st["meta"]["remote"];
    assert_eq!(remote["urls"][0], format!("http://{lan}/"));
    let code = remote["join_code"].as_str().unwrap().to_string();
    // Nothing has come in from the network yet, and the laptop gets firewall help.
    assert_eq!(remote["reached"], false);
    assert!(remote["firewall"]["os"].is_string(), "{remote}");

    // The QR code is for the laptop only.
    let qr = http(running.addr, "GET", "/api/remote/qr.svg", &[], "").await;
    assert_eq!(qr.status, 200);
    assert!(qr.body.contains("<svg"));
    assert_eq!(
        http(lan, "GET", "/api/remote/qr.svg", &[], "").await.status,
        404
    );
    assert_eq!(http(lan, "POST", "/mcp", &[], "{}").await.status, 404);

    // A phone that hasn't joined can't connect.
    let origin = format!("http://{lan}");
    assert!(connect(lan, &[("Origin", &origin)]).await.is_err());
    let s = http(lan, "GET", "/api/session", &[], "").await.json();
    assert_eq!(s["remote"], true);
    assert_eq!(s["paired"], false);
    // The laptop's screen hears that a phone got through.
    state_where(&mut laptop, |v| v["meta"]["remote"]["reached"] == true).await;

    let wrong = http(
        lan,
        "POST",
        "/api/join",
        &[("Origin", &origin)],
        r#"{"code":"000000x"}"#,
    )
    .await;
    assert_eq!(wrong.status, 401);
    let ok = http(
        lan,
        "POST",
        "/api/join",
        &[("Origin", &origin)],
        &json!({"code": code}).to_string(),
    )
    .await;
    assert_eq!(ok.status, 200, "{}", ok.body);
    let cookie = ok
        .headers
        .lines()
        .find_map(|l| l.strip_prefix("set-cookie: "))
        .and_then(|c| c.split(';').next())
        .unwrap()
        .to_string();
    assert!(cookie.starts_with("lights_remote="));

    let s = http(lan, "GET", "/api/session", &[("Cookie", &cookie)], "")
        .await
        .json();
    assert_eq!(s["paired"], true);

    // Joined: it can run the show, but doesn't see secrets.
    let mut phone = connect(lan, &[("Origin", &origin), ("Cookie", &cookie)])
        .await
        .unwrap();
    let st = next_of(&mut phone, "state").await;
    assert!(st["meta"]["agents"]["token"].is_null());
    assert!(st["meta"]["remote"]["join_code"].is_null());
    send(&mut phone, json!({"type": "set_master", "value": 0.5})).await;
    state_where(&mut laptop, |v| v["state"]["master"] == 0.5).await;
    send(
        &mut phone,
        json!({"type": "set_fade_override", "seconds": 2}),
    )
    .await;
    state_where(&mut laptop, |v| v["state"]["fade_override"] == 2.0).await;
    send(&mut phone, json!({"type": "set_fade_override"})).await;
    state_where(&mut laptop, |v| v["state"]["fade_override"].is_null()).await;
    // It can switch show mode on and off.
    send(&mut phone, json!({"type": "set_show_mode", "on": true})).await;
    state_where(&mut laptop, |v| v["meta"]["show_mode"] == true).await;
    send(&mut phone, json!({"type": "set_show_mode", "on": false})).await;
    state_where(&mut laptop, |v| v["meta"]["show_mode"] == false).await;
    send(&mut phone, json!({"type": "set_agents", "on": true})).await;
    let err = next_of(&mut phone, "error").await;
    assert!(err["message"].as_str().unwrap().contains("only the laptop"));
    send(
        &mut phone,
        json!({"type": "set_output", "output": "enttec"}),
    )
    .await;
    let err = next_of(&mut phone, "error").await;
    assert!(err["message"].as_str().unwrap().contains("only the laptop"));

    // Fixture search needs the cookie too.
    assert_eq!(
        http(lan, "GET", "/api/fixtures?q=generic", &[], "")
            .await
            .status,
        403
    );
    let found = http(
        lan,
        "GET",
        "/api/fixtures?q=generic%20rgb",
        &[("Cookie", &cookie)],
        "",
    )
    .await;
    assert_eq!(found.status, 200);
    assert!(
        found
            .json()
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["model"] == "Generic RGB")
    );

    // A phone can start a line check, but not in show mode.
    send(&mut phone, json!({"type": "set_show_mode", "on": true})).await;
    state_where(&mut phone, |v| v["meta"]["show_mode"] == true).await;
    send(&mut phone, json!({"type": "start_line_check"})).await;
    let err = next_of(&mut phone, "error").await;
    assert!(err["message"].as_str().unwrap().contains("show mode"));
    send(&mut phone, json!({"type": "set_show_mode", "on": false})).await;
    state_where(&mut laptop, |v| v["meta"]["show_mode"] == false).await;
    send(&mut phone, json!({"type": "start_line_check"})).await;
    send(&mut phone, json!({"type": "hold_line_check", "on": true})).await;
    let held = |v: &Value| v["state"]["line_check"]["held"] == true;
    state_where(&mut laptop, held).await;
    // The phone goes to sleep: the check waits, and the laptop can stop it.
    drop(phone);
    tokio::time::sleep(Duration::from_secs(3)).await;
    let mut other = connect(running.addr, &[]).await.unwrap();
    let st = next_of(&mut other, "state").await;
    assert!(held(&st) && st["state"]["line_check"]["ended"].is_null());
    send(&mut other, json!({"type": "stop_line_check"})).await;
    state_where(&mut laptop, |v| v["state"]["line_check"].is_null()).await;
    // Back again, the phone can stop one too.
    let mut phone = connect(lan, &[("Origin", &origin), ("Cookie", &cookie)])
        .await
        .unwrap();
    send(&mut phone, json!({"type": "start_line_check"})).await;
    state_where(&mut laptop, |v| v["state"]["line_check"].is_object()).await;
    send(&mut phone, json!({"type": "stop_line_check"})).await;
    state_where(&mut laptop, |v| v["state"]["line_check"].is_null()).await;

    // Forgetting devices drops the phone straight away.
    send(&mut laptop, json!({"type": "forget_devices"})).await;
    let err = next_of(&mut phone, "error").await;
    assert!(
        err["message"]
            .as_str()
            .unwrap()
            .contains("turned the remote off")
    );
    assert!(
        connect(lan, &[("Origin", &origin), ("Cookie", &cookie)])
            .await
            .is_err()
    );

    // Turning it off stops listening.
    send(&mut laptop, json!({"type": "set_remote", "on": false})).await;
    state_where(&mut laptop, |v| v["meta"]["remote"]["on"] == false).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(tokio::net::TcpStream::connect(lan).await.is_err());

    running.shutdown().await;
}

#[tokio::test]
async fn too_many_wrong_codes_lock_the_door() {
    let dir = temp_dir("lockout");
    let running = server::start(config(&dir)).await.unwrap();
    let lan: SocketAddr = format!("127.0.0.2:{}", running.addr.port())
        .parse()
        .unwrap();
    let mut laptop = connect(running.addr, &[]).await.unwrap();
    next_of(&mut laptop, "state").await;
    send(&mut laptop, json!({"type": "set_remote", "on": true})).await;
    let st = state_where(&mut laptop, |v| v["meta"]["remote"]["on"] == true).await;
    let code = st["meta"]["remote"]["join_code"]
        .as_str()
        .unwrap()
        .to_string();
    let wrong = if code == "111111" { "222222" } else { "111111" };
    for _ in 0..20 {
        let r = http(
            lan,
            "POST",
            "/api/join",
            &[],
            &json!({"code": wrong}).to_string(),
        )
        .await;
        assert_eq!(r.status, 401);
    }
    let r = http(
        lan,
        "POST",
        "/api/join",
        &[],
        &json!({"code": code}).to_string(),
    )
    .await;
    assert_eq!(r.status, 429);
    running.shutdown().await;
}

#[tokio::test]
async fn fixture_search_on_the_laptop() {
    let dir = temp_dir("fixtures");
    let running = server::start(config(&dir)).await.unwrap();
    let r = http(
        running.addr,
        "GET",
        "/api/fixtures?q=chauvet%20slimpar&limit=5",
        &[],
        "",
    )
    .await;
    assert_eq!(r.status, 200, "{}", r.body);
    let list = r.json();
    let list = list.as_array().unwrap();
    assert!(!list.is_empty() && list.len() <= 5);
    assert_eq!(list[0]["built_in"], true);
    // A page on another site can't use it.
    let r = http(
        running.addr,
        "GET",
        "/api/fixtures?q=x",
        &[("Origin", "https://evil.example")],
        "",
    )
    .await;
    assert_eq!(r.status, 403);
    running.shutdown().await;
}
