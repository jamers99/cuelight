//! Runs the real server on a free port with the simulator and talks to it
//! over the WebSocket like the screens do.

use std::path::PathBuf;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use server::Config;
use server::output::OutputKind;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lights-server-{name}-{}", std::process::id()));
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
    bare_config(data)
}

/// No show yet, like a first run.
fn bare_config(data: &std::path::Path) -> Config {
    let ui = data.join("ui");
    std::fs::create_dir_all(&ui).unwrap();
    std::fs::write(
        ui.join("index.html"),
        "<!doctype html><title>test page</title>",
    )
    .unwrap();
    Config {
        port: 0,
        data_dir: data.to_path_buf(),
        show: None,
        ui_dir: Some(ui),
        output: Some(OutputKind::Sim),
        enttec_port: None,
        dev: false,
        lan_addrs: Some(vec!["127.0.0.2".parse().unwrap()]),
        controller: false,
    }
}

async fn connect(url: &str) -> Ws {
    let (ws, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    ws
}

async fn send(ws: &mut Ws, v: Value) {
    ws.send(Message::Text(v.to_string().into())).await.unwrap();
}

/// Next message of a kind, skipping others.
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

/// Wait for a state message that passes `pred`.
async fn state_where(ws: &mut Ws, pred: impl Fn(&Value) -> bool) -> Value {
    for _ in 0..50 {
        let v = next_of(ws, "state").await;
        if pred(&v) {
            return v;
        }
    }
    panic!("state never matched");
}

async fn frame_where(ws: &mut Ws, pred: impl Fn(&Value) -> bool) -> Value {
    for _ in 0..200 {
        let v = next_of(ws, "frame").await;
        if pred(&v) {
            return v;
        }
    }
    panic!("frame never matched");
}

fn near(v: &Value, x: f64) -> bool {
    v.as_f64().is_some_and(|f| (f - x).abs() < 1e-4)
}

fn light<'a>(frame: &'a Value, id: &str) -> &'a Value {
    frame["frame"]["lights"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["id"] == id)
        .unwrap()
}

#[tokio::test]
async fn record_go_and_see_it_on_the_stage() {
    let data = temp_dir("go");
    let running = server::start(config(&data)).await.unwrap();
    let url = format!("ws://{}/ws", running.addr);
    let mut ws = connect(&url).await;

    let first = next_of(&mut ws, "state").await;
    assert_eq!(
        first["state"]["show"]["lights"].as_array().unwrap().len(),
        6
    );
    assert_eq!(first["meta"]["output"], "sim");
    assert_eq!(first["meta"]["show_file"], "My show");
    // The bundled controller profile is known, and none is plugged in.
    assert_eq!(first["meta"]["controllers"][0], "APC mini mk2");
    assert!(first["meta"]["controller"].is_null());

    // Build cue 1: left-left Q12 red.
    send(
        &mut ws,
        json!({"type":"set_live","lights":["q12-ll"],"intensity":1.0,"color":{"r":255,"g":0,"b":0}}),
    )
    .await;
    send(&mut ws, json!({"type":"record_cue","name":"Red"})).await;
    // Cue 2: fresnels.
    send(
        &mut ws,
        json!({"type":"set_live","lights":["q12-ll"],"intensity":0.0}),
    )
    .await;
    send(
        &mut ws,
        json!({"type":"set_live","lights":["fresnel-l","fresnel-r"],"intensity":1.0}),
    )
    .await;
    send(&mut ws, json!({"type":"record_cue"})).await;
    send(&mut ws, json!({"type":"set_cue_fade","index":1,"fade":0.2})).await;
    let st = state_where(&mut ws, |v| {
        v["state"]["show"]["cues"].as_array().unwrap().len() == 2
            && near(&v["state"]["show"]["cues"][1]["fade"], 0.2)
    })
    .await;
    assert_eq!(st["state"]["current"], 1);

    send(&mut ws, json!({"type":"goto_cue","index":0})).await;
    let f = frame_where(&mut ws, |f| light(f, "q12-ll")["intensity"] == 1.0).await;
    assert_eq!(light(&f, "q12-ll")["r"], 255);
    assert_eq!(light(&f, "fresnel-l")["intensity"], 0.0);
    // DMX: Q12 at 11 is red at full with its dimmer up.
    assert_eq!(f["dmx"][10], 255);
    assert_eq!(f["dmx"][17], 255);

    tokio::time::sleep(Duration::from_millis(300)).await;
    send(&mut ws, json!({"type":"go"})).await;
    let f = frame_where(&mut ws, |f| light(f, "fresnel-l")["intensity"] == 1.0).await;
    assert_eq!(light(&f, "q12-ll")["intensity"], 0.0);
    assert_eq!(f["dmx"][0], 255);

    // Blackout masks the output; master scales it.
    send(&mut ws, json!({"type":"set_blackout","on":true})).await;
    frame_where(&mut ws, |f| light(f, "fresnel-l")["intensity"] == 0.0).await;
    send(&mut ws, json!({"type":"set_blackout","on":false})).await;
    send(&mut ws, json!({"type":"set_master","value":0.5})).await;
    let f = frame_where(&mut ws, |f| f["dmx"][0] == 128).await;
    assert_eq!(f["frame"]["levels"]["fresnel-l"]["intensity"], 1.0);

    running.shutdown().await;
    // A clean exit saves and removes the crash marker.
    assert!(data.join("shows/My show.json").exists());
    assert!(!data.join("resume.json").exists());
    let _ = std::fs::remove_dir_all(data);
}

#[tokio::test]
async fn fade_override_slows_blackout_and_starts_off() {
    let data = temp_dir("override");
    let running = server::start(config(&data)).await.unwrap();
    let mut ws = connect(&format!("ws://{}/ws", running.addr)).await;
    let st = next_of(&mut ws, "state").await;
    assert!(st["state"]["fade_override"].is_null());
    send(
        &mut ws,
        json!({"type":"set_live","lights":["fresnel-l"],"intensity":1.0}),
    )
    .await;
    frame_where(&mut ws, |f| f["dmx"][0] == 255).await;

    // With 10 s picked, blackout fades instead of cutting.
    send(&mut ws, json!({"type":"set_fade_override","seconds":10})).await;
    state_where(&mut ws, |v| v["state"]["fade_override"] == 10.0).await;
    send(&mut ws, json!({"type":"set_blackout","on":true})).await;
    state_where(&mut ws, |v| v["state"]["blackout"] == true).await;
    // Partway down: neither full nor dark.
    frame_where(&mut ws, |f| {
        (1..255).contains(&f["dmx"][0].as_u64().unwrap())
    })
    .await;
    // Snap finishes it.
    send(&mut ws, json!({"type":"set_fade_override","seconds":0})).await;
    frame_where(&mut ws, |f| f["dmx"][0] == 0).await;
    drop(ws);
    running.shutdown().await;

    // It's never kept: off again after a restart.
    let running = server::start(config(&data)).await.unwrap();
    let mut ws = connect(&format!("ws://{}/ws", running.addr)).await;
    let st = next_of(&mut ws, "state").await;
    assert!(st["state"]["fade_override"].is_null());
    running.shutdown().await;
    let _ = std::fs::remove_dir_all(data);
}

#[tokio::test]
async fn bad_commands_get_a_plain_error() {
    let data = temp_dir("errors");
    let running = server::start(config(&data)).await.unwrap();
    let mut ws = connect(&format!("ws://{}/ws", running.addr)).await;
    next_of(&mut ws, "state").await;
    send(&mut ws, json!({"type":"goto_cue","index":5})).await;
    let e = next_of(&mut ws, "error").await;
    assert_eq!(e["message"], "there's no cue 6");
    send(&mut ws, json!({"type":"launch_rockets"})).await;
    let e = next_of(&mut ws, "error").await;
    assert!(e["message"].as_str().unwrap().starts_with("bad message"));
    running.shutdown().await;
    let _ = std::fs::remove_dir_all(data);
}

#[tokio::test]
async fn other_websites_cant_connect() {
    let data = temp_dir("origin");
    let running = server::start(config(&data)).await.unwrap();
    let url = format!("ws://{}/ws", running.addr);

    let mut req = url.clone().into_client_request().unwrap();
    req.headers_mut()
        .insert("Origin", "https://evil.example".parse().unwrap());
    assert!(tokio_tungstenite::connect_async(req).await.is_err());

    let mut req = url.into_client_request().unwrap();
    let own = format!("http://127.0.0.1:{}", running.addr.port());
    req.headers_mut().insert("Origin", own.parse().unwrap());
    assert!(tokio_tungstenite::connect_async(req).await.is_ok());

    running.shutdown().await;
    let _ = std::fs::remove_dir_all(data);
}

#[tokio::test]
async fn serves_the_screens() {
    let data = temp_dir("pages");
    let running = server::start(config(&data)).await.unwrap();
    let mut stream = tokio::net::TcpStream::connect(running.addr).await.unwrap();
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    stream
        .write_all(b"GET /some/page HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .await
        .unwrap();
    let mut body = String::new();
    stream.read_to_string(&mut body).await.unwrap();
    assert!(body.contains("test page"), "{body}");
    running.shutdown().await;
    let _ = std::fs::remove_dir_all(data);
}

#[tokio::test]
async fn picks_up_at_the_same_cue_after_a_crash() {
    let data = temp_dir("crash");
    // First run: two cues, sitting on cue 2, master at 0.7.
    let running = server::start(config(&data)).await.unwrap();
    let mut ws = connect(&format!("ws://{}/ws", running.addr)).await;
    next_of(&mut ws, "state").await;
    send(
        &mut ws,
        json!({"type":"set_live","lights":["q12-rr"],"intensity":1.0}),
    )
    .await;
    send(&mut ws, json!({"type":"record_cue","name":"One"})).await;
    send(
        &mut ws,
        json!({"type":"set_live","lights":["fresnel-r"],"intensity":0.6}),
    )
    .await;
    send(&mut ws, json!({"type":"record_cue","name":"Two"})).await;
    send(&mut ws, json!({"type":"set_master","value":0.7})).await;
    send(&mut ws, json!({"type":"save"})).await;
    state_where(&mut ws, |v| {
        v["meta"]["unsaved"] == false && near(&v["state"]["master"], 0.7)
    })
    .await;
    drop(ws);
    // Simulate a crash: keep the resume file the clean exit would delete.
    let resume = std::fs::read(data.join("resume.json")).unwrap();
    running.shutdown().await;
    std::fs::write(data.join("resume.json"), resume).unwrap();

    let running = server::start(config(&data)).await.unwrap();
    let mut ws = connect(&format!("ws://{}/ws", running.addr)).await;
    let st = next_of(&mut ws, "state").await;
    assert_eq!(st["state"]["current"], 1);
    assert!((st["state"]["master"].as_f64().unwrap() - 0.7).abs() < 1e-6);
    let note = st["meta"]["resumed"].as_str().unwrap();
    assert!(note.contains("cue 2 (Two)"), "{note}");
    // Lights are on straight away, with no fade up from dark.
    let f = next_of(&mut ws, "frame").await;
    assert!(near(&f["frame"]["levels"]["fresnel-r"]["intensity"], 0.6));
    // On stage that's 0.6 x the 0.7 master, to the nearest DMX step.
    assert!(near(&light(&f, "fresnel-r")["intensity"], 107.0 / 255.0));

    send(&mut ws, json!({"type":"dismiss_resumed"})).await;
    state_where(&mut ws, |v| v["meta"]["resumed"].is_null()).await;
    running.shutdown().await;
    let _ = std::fs::remove_dir_all(data);
}

#[tokio::test]
async fn save_as_open_and_new() {
    let data = temp_dir("files");
    let running = server::start(config(&data)).await.unwrap();
    let mut ws = connect(&format!("ws://{}/ws", running.addr)).await;
    next_of(&mut ws, "state").await;
    send(
        &mut ws,
        json!({"type":"set_live","lights":["q12-ll"],"intensity":1.0}),
    )
    .await;
    send(&mut ws, json!({"type":"record_cue","name":"Only"})).await;
    send(&mut ws, json!({"type":"save_as","name":"Nehemiah"})).await;
    state_where(&mut ws, |v| v["meta"]["show_file"] == "Nehemiah").await;
    send(&mut ws, json!({"type":"new_show","name":"Christmas"})).await;
    let st = state_where(&mut ws, |v| v["meta"]["show_file"] == "Christmas").await;
    assert_eq!(st["state"]["show"]["cues"].as_array().unwrap().len(), 0);
    assert_eq!(st["state"]["show"]["lights"].as_array().unwrap().len(), 6);
    let shows = st["meta"]["shows"].as_array().unwrap();
    assert!(shows.contains(&json!("Nehemiah")) && shows.contains(&json!("Christmas")));
    send(&mut ws, json!({"type":"open","name":"Nehemiah"})).await;
    let st = state_where(&mut ws, |v| v["meta"]["show_file"] == "Nehemiah").await;
    assert_eq!(st["state"]["show"]["cues"][0]["name"], "Only");
    send(&mut ws, json!({"type":"save_as","name":"../escape"})).await;
    let e = next_of(&mut ws, "error").await;
    assert!(e["message"].as_str().unwrap().contains("can't contain"));
    running.shutdown().await;
    let _ = std::fs::remove_dir_all(data);
}

#[tokio::test]
async fn a_show_that_wont_open_is_left_alone() {
    let data = temp_dir("broken");
    let broken = data.join("shows/My show.json");
    std::fs::create_dir_all(broken.parent().unwrap()).unwrap();
    std::fs::write(&broken, "not a show").unwrap();
    std::fs::write(data.join("shows/My show (new).json"), "taken").unwrap();
    let running = server::start(bare_config(&data)).await.unwrap();
    let mut ws = connect(&format!("ws://{}/ws", running.addr)).await;
    let st = next_of(&mut ws, "state").await;
    // A new, empty show beside it, and a note saying why.
    assert_eq!(st["meta"]["show_file"], "My show (new 2)");
    assert_eq!(st["state"]["show"]["lights"], json!([]));
    let problem = st["meta"]["open_problem"].as_str().unwrap();
    assert!(problem.contains("Couldn't open \"My show\""), "{problem}");
    // Changes save to the new show, never over the old file.
    send(&mut ws, json!({"type":"set_show_name","name":"Rescue"})).await;
    state_where(&mut ws, |v| {
        v["meta"]["unsaved"] == false && v["state"]["show"]["name"] == "Rescue"
    })
    .await;
    send(&mut ws, json!({"type":"dismiss_open_problem"})).await;
    state_where(&mut ws, |v| v["meta"]["open_problem"].is_null()).await;
    running.shutdown().await;
    assert_eq!(std::fs::read_to_string(&broken).unwrap(), "not a show");
    let _ = std::fs::remove_dir_all(data);
}

#[tokio::test]
async fn first_run_has_an_empty_stage() {
    let data = temp_dir("first-run");
    let running = server::start(bare_config(&data)).await.unwrap();
    let mut ws = connect(&format!("ws://{}/ws", running.addr)).await;
    let st = next_of(&mut ws, "state").await;
    assert_eq!(st["meta"]["show_file"], "My show");
    assert_eq!(st["state"]["show"]["lights"], json!([]));
    running.shutdown().await;
    let _ = std::fs::remove_dir_all(data);
}

#[tokio::test]
async fn new_show_can_start_with_an_empty_stage() {
    let data = temp_dir("new-empty");
    let running = server::start(config(&data)).await.unwrap();
    let mut ws = connect(&format!("ws://{}/ws", running.addr)).await;
    next_of(&mut ws, "state").await;
    send(
        &mut ws,
        json!({"type":"new_show","name":"Elsewhere","keep_lights":false}),
    )
    .await;
    let st = state_where(&mut ws, |v| v["meta"]["show_file"] == "Elsewhere").await;
    assert_eq!(st["state"]["show"]["lights"], json!([]));
    // The show it came from keeps its lights.
    send(&mut ws, json!({"type":"open","name":"My show"})).await;
    let st = state_where(&mut ws, |v| v["meta"]["show_file"] == "My show").await;
    assert_eq!(st["state"]["show"]["lights"].as_array().unwrap().len(), 6);
    running.shutdown().await;
    let _ = std::fs::remove_dir_all(data);
}

#[tokio::test]
async fn renaming_the_show_renames_its_file() {
    let data = temp_dir("rename");
    let running = server::start(config(&data)).await.unwrap();
    let mut ws = connect(&format!("ws://{}/ws", running.addr)).await;
    next_of(&mut ws, "state").await;
    send(&mut ws, json!({"type":"save"})).await;
    send(&mut ws, json!({"type":"save"})).await;
    state_where(&mut ws, |v| v["meta"]["unsaved"] == false).await;
    send(&mut ws, json!({"type":"new_show","name":"Easter"})).await;
    send(&mut ws, json!({"type":"open","name":"My show"})).await;
    send(&mut ws, json!({"type":"rename_show","name":"Christmas"})).await;
    let st = state_where(&mut ws, |v| v["meta"]["show_file"] == "Christmas").await;
    assert_eq!(st["state"]["show"]["name"], "Christmas");
    assert_eq!(st["meta"]["shows"], json!(["Christmas", "Easter"]));
    let shows = data.join("shows");
    assert!(!shows.join("My show.json").exists());
    assert!(
        std::fs::read_to_string(shows.join("Christmas.json"))
            .unwrap()
            .contains("Christmas")
    );
    assert!(shows.join("Christmas.json.bak1").exists());
    assert!(!shows.join("My show.json.bak1").exists());

    send(&mut ws, json!({"type":"rename_show","name":"Easter"})).await;
    let e = next_of(&mut ws, "error").await;
    assert!(e["message"].as_str().unwrap().contains("already a show"));
    running.shutdown().await;
    let _ = std::fs::remove_dir_all(data);
}

#[tokio::test]
async fn deleting_a_show_sets_its_file_aside() {
    let data = temp_dir("delete");
    let running = server::start(config(&data)).await.unwrap();
    let mut ws = connect(&format!("ws://{}/ws", running.addr)).await;
    next_of(&mut ws, "state").await;
    send(&mut ws, json!({"type":"new_show","name":"Easter"})).await;
    send(&mut ws, json!({"type":"new_show","name":"Christmas"})).await;
    // A second save keeps a backup.
    send(&mut ws, json!({"type":"save"})).await;
    state_where(&mut ws, |v| {
        v["meta"]["shows"].as_array().unwrap().len() == 3
    })
    .await;
    let shows = data.join("shows");
    assert!(shows.join("Christmas.json.bak1").exists());
    let last_show = || {
        let settings = std::fs::read_to_string(data.join("settings.json")).unwrap();
        serde_json::from_str::<serde_json::Value>(&settings).unwrap()["last_show"]
            .as_str()
            .unwrap()
            .to_string()
    };

    // A show that isn't open just goes; the open one stays, and a restart
    // comes back to it rather than to an empty "Easter".
    send(&mut ws, json!({"type":"open","name":"My show"})).await;
    send(&mut ws, json!({"type":"delete_show","name":"Easter"})).await;
    let st = state_where(&mut ws, |v| {
        v["meta"]["shows"] == json!(["Christmas", "My show"])
    })
    .await;
    assert_eq!(st["meta"]["show_file"], "My show");
    assert!(last_show().ends_with("My show.json"));
    assert!(!shows.join("Easter.json").exists());
    assert!(shows.join("Easter.json.bak").exists());

    // The open show is saved first, then goes with its backups, and the
    // first other one opens.
    send(&mut ws, json!({"type":"open","name":"Christmas"})).await;
    state_where(&mut ws, |v| v["meta"]["show_file"] == "Christmas").await;
    send(&mut ws, json!({"type":"record_cue","name":"Late change"})).await;
    send(&mut ws, json!({"type":"delete_show","name":"Christmas"})).await;
    let st = state_where(&mut ws, |v| v["meta"]["show_file"] == "My show").await;
    assert_eq!(st["meta"]["shows"], json!(["My show"]));
    assert!(
        std::fs::read_to_string(shows.join("Christmas.json.bak"))
            .unwrap()
            .contains("Late change")
    );
    assert!(shows.join("Christmas.json.bak.bak1").exists());
    assert!(!shows.join("Christmas.json.bak1").exists());
    assert!(last_show().ends_with("My show.json"));

    // A second show of the same name doesn't write over the first.
    send(&mut ws, json!({"type":"new_show","name":"Christmas"})).await;
    state_where(&mut ws, |v| v["meta"]["show_file"] == "Christmas").await;
    send(&mut ws, json!({"type":"delete_show","name":"Christmas"})).await;
    state_where(&mut ws, |v| v["meta"]["show_file"] == "My show").await;
    assert!(shows.join("Christmas.json.bak").exists());
    assert!(shows.join("Christmas (2).json.bak").exists());

    // With none left, a new show opens on the same stage.
    send(&mut ws, json!({"type":"delete_show","name":"My show"})).await;
    let st = state_where(&mut ws, |v| {
        v["meta"]["show_file"] == "My show"
            && v["state"]["show"]["cues"] == json!([])
            && shows.join("My show.json.bak").exists()
    })
    .await;
    assert_eq!(st["meta"]["shows"], json!(["My show"]));
    assert_eq!(st["state"]["show"]["lights"].as_array().unwrap().len(), 6);
    assert!(shows.join("My show.json").exists());

    send(&mut ws, json!({"type":"delete_show","name":"Nope"})).await;
    let e = next_of(&mut ws, "error").await;
    assert!(e["message"].as_str().unwrap().contains("no show called"));

    // Not in show mode.
    send(&mut ws, json!({"type":"set_show_mode","on":true})).await;
    send(&mut ws, json!({"type":"delete_show","name":"My show"})).await;
    let e = next_of(&mut ws, "error").await;
    assert!(e["message"].as_str().unwrap().contains("show mode"));
    send(&mut ws, json!({"type":"set_show_mode","on":false})).await;
    running.shutdown().await;
    let _ = std::fs::remove_dir_all(data);
}

#[tokio::test]
async fn renaming_a_show_from_elsewhere_keeps_it_there() {
    let data = temp_dir("rename-elsewhere");
    let elsewhere = data.join("elsewhere");
    let mut cfg = bare_config(&data);
    cfg.show = Some(elsewhere.join("Pageant.json"));
    let running = server::start(cfg).await.unwrap();
    let mut ws = connect(&format!("ws://{}/ws", running.addr)).await;
    next_of(&mut ws, "state").await;
    send(&mut ws, json!({"type":"rename_show","name":"Nativity"})).await;
    state_where(&mut ws, |v| {
        v["meta"]["show_file"] == "Nativity" && v["meta"]["unsaved"] == false
    })
    .await;
    running.shutdown().await;
    assert!(elsewhere.join("Nativity.json").exists());
    assert!(!data.join("shows/Nativity.json").exists());
    let _ = std::fs::remove_dir_all(data);
}

#[tokio::test]
async fn autosaves_after_a_change() {
    let data = temp_dir("autosave");
    let running = server::start(config(&data)).await.unwrap();
    let mut ws = connect(&format!("ws://{}/ws", running.addr)).await;
    next_of(&mut ws, "state").await;
    send(&mut ws, json!({"type":"set_show_name","name":"Autosaved"})).await;
    state_where(&mut ws, |v| v["meta"]["unsaved"] == true).await;
    state_where(&mut ws, |v| v["meta"]["unsaved"] == false).await;
    let saved = std::fs::read_to_string(data.join("shows/My show.json")).unwrap();
    assert!(saved.contains("Autosaved"));
    running.shutdown().await;
    let _ = std::fs::remove_dir_all(data);
}

#[tokio::test]
async fn remembers_the_output_after_a_restart() {
    let data = temp_dir("output");
    let running = server::start(config(&data)).await.unwrap();
    let mut ws = connect(&format!("ws://{}/ws", running.addr)).await;
    send(&mut ws, json!({"type": "set_output", "output": "enttec"})).await;
    state_where(&mut ws, |v| v["meta"]["output"] == "enttec").await;
    drop(ws);
    running.shutdown().await;

    // No --sim or --enttec this time: it should pick the box again.
    let mut again = config(&data);
    again.output = None;
    let running = server::start(again).await.unwrap();
    let mut ws = connect(&format!("ws://{}/ws", running.addr)).await;
    let state = next_of(&mut ws, "state").await;
    assert_eq!(state["meta"]["output"], "enttec");
    drop(ws);
    running.shutdown().await;
}

#[tokio::test]
async fn saved_colors_are_shared_and_kept() {
    let data = temp_dir("colors");
    let running = server::start(config(&data)).await.unwrap();
    let mut ws = connect(&format!("ws://{}/ws", running.addr)).await;
    let st = next_of(&mut ws, "state").await;
    assert_eq!(st["meta"]["colors"], json!([]));

    send(
        &mut ws,
        json!({"type":"save_color","name":"Candle","color":{"r":255,"g":128,"b":0}}),
    )
    .await;
    send(
        &mut ws,
        json!({"type":"save_color","name":"Sky","color":{"r":0,"g":120,"b":255}}),
    )
    .await;
    state_where(&mut ws, |v| {
        v["meta"]["colors"].as_array().unwrap().len() == 2
    })
    .await;
    send(&mut ws, json!({"type":"delete_color","name":"sky"})).await;
    send(
        &mut ws,
        json!({"type":"save_color","name":"  ","color":{"r":0,"g":0,"b":0}}),
    )
    .await;
    let err = next_of(&mut ws, "error").await;
    assert!(err["message"].as_str().unwrap().contains("name"));

    // A new show still has them, and so does the next start.
    send(&mut ws, json!({"type":"new_show","name":"Easter"})).await;
    state_where(&mut ws, |v| v["meta"]["show_file"] == "Easter").await;
    running.shutdown().await;

    let running = server::start(config(&data)).await.unwrap();
    let mut ws = connect(&format!("ws://{}/ws", running.addr)).await;
    let st = next_of(&mut ws, "state").await;
    assert_eq!(
        st["meta"]["colors"],
        json!([{"name":"Candle","color":{"r":255,"g":128,"b":0}}])
    );
    running.shutdown().await;
    let _ = std::fs::remove_dir_all(data);
}

/// One cue live, saved, and nothing left to write.
async fn settled_on_a_cue(ws: &mut Ws) -> Value {
    next_of(ws, "state").await;
    for cmd in [
        json!({"type":"set_live","lights":["q12-ll"],"intensity":1.0}),
        json!({"type":"record_cue","name":"One"}),
        json!({"type":"set_live","lights":["fresnel-r"],"intensity":0.6}),
        json!({"type":"set_master","value":0.5}),
        json!({"type":"save"}),
    ] {
        send(ws, cmd).await;
    }
    state_where(ws, |v| {
        v["meta"]["unsaved"] == false && near(&v["state"]["master"], 0.5)
    })
    .await;
    frame_where(ws, |f| f["dmx"][17] == 128 && f["dmx"][50] == 77).await
}

fn check_on(v: &Value) -> &str {
    v["state"]["line_check"]["light"].as_str().unwrap_or("")
}

#[tokio::test]
async fn a_line_check_covers_the_stage_and_leaves_no_trace() {
    let data = temp_dir("linecheck");
    let running = server::start(config(&data)).await.unwrap();
    let mut ws = connect(&format!("ws://{}/ws", running.addr)).await;
    let before = settled_on_a_cue(&mut ws).await;
    let files = || {
        (
            std::fs::read_to_string(data.join("resume.json")).unwrap(),
            std::fs::read_to_string(data.join("shows/My show.json")).unwrap(),
        )
    };
    let saved = files();

    // It starts with the first light alone at full, whatever master says, and
    // moves on by itself.
    send(&mut ws, json!({"type":"start_line_check"})).await;
    let st = state_where(&mut ws, |v| check_on(v) == "fresnel-l").await;
    assert_eq!(st["state"]["line_check"]["count"], 6);
    let f = frame_where(&mut ws, |f| f["dmx"][0] == 255).await;
    assert_eq!(light(&f, "q12-ll")["intensity"], 0.0);
    state_where(&mut ws, |v| check_on(v) == "q12-ll").await;

    // Longer than autosave waits, and there's still nothing to save.
    send(&mut ws, json!({"type":"hold_line_check","on":true})).await;
    tokio::time::sleep(Duration::from_millis(2200)).await;
    send(
        &mut ws,
        json!({"type":"mark_line_check","light":"q12-ll","dark":true}),
    )
    .await;
    let st = state_where(&mut ws, |v| {
        v["state"]["line_check"]["dark"][0]["light"] == "q12-ll"
    })
    .await;
    assert_eq!(st["state"]["line_check"]["dark"][0]["before"], "fresnel-l");
    assert_eq!(st["meta"]["unsaved"], false);
    assert_eq!(st["state"]["current"], 0);
    assert_eq!(st["state"]["live"], json!(["fresnel-r"]));
    assert_eq!(files(), saved);

    // A crash now comes back at the cue, not in the check.
    let crash = temp_dir("linecheck-crash");
    std::fs::create_dir_all(crash.join("shows")).unwrap();
    std::fs::write(crash.join("shows/My show.json"), &saved.1).unwrap();
    std::fs::write(
        crash.join("resume.json"),
        files()
            .0
            .replace(data.to_str().unwrap(), crash.to_str().unwrap()),
    )
    .unwrap();
    let again = server::start(config(&crash)).await.unwrap();
    let mut other = connect(&format!("ws://{}/ws", again.addr)).await;
    let st = next_of(&mut other, "state").await;
    assert_eq!(st["state"]["current"], 0);
    assert!(st["state"]["line_check"].is_null());
    let f = next_of(&mut other, "frame").await;
    assert_eq!((&f["dmx"][0], &f["dmx"][17]), (&json!(0), &json!(128)));
    again.shutdown().await;
    let _ = std::fs::remove_dir_all(crash);

    // Stopping puts every channel back.
    send(&mut ws, json!({"type":"stop_line_check"})).await;
    frame_where(&mut ws, |f| f["dmx"] == before["dmx"]).await;
    assert_eq!(files(), saved);
    running.shutdown().await;
    let _ = std::fs::remove_dir_all(data);
}

#[tokio::test]
async fn show_mode_ends_a_line_check_and_blocks_a_new_one() {
    let data = temp_dir("linecheck-show");
    let running = server::start(config(&data)).await.unwrap();
    let mut ws = connect(&format!("ws://{}/ws", running.addr)).await;
    let before = settled_on_a_cue(&mut ws).await;
    send(&mut ws, json!({"type":"start_line_check"})).await;
    send(&mut ws, json!({"type":"hold_line_check","on":true})).await;
    state_where(&mut ws, |v| v["state"]["line_check"]["held"] == true).await;

    send(&mut ws, json!({"type":"set_show_mode","on":true})).await;
    let st = state_where(&mut ws, |v| v["meta"]["show_mode"] == true).await;
    assert!(st["state"]["line_check"].is_null());
    assert_eq!(st["state"]["current"], 0);
    frame_where(&mut ws, |f| f["dmx"] == before["dmx"]).await;

    send(&mut ws, json!({"type":"start_line_check"})).await;
    let e = next_of(&mut ws, "error").await;
    assert_eq!(e["message"], "turn off show mode to run a line check");
    let f = next_of(&mut ws, "frame").await;
    assert_eq!(f["dmx"], before["dmx"]);

    // Off again, and it works. Opening a show ends it too.
    send(&mut ws, json!({"type":"set_show_mode","on":false})).await;
    state_where(&mut ws, |v| v["meta"]["show_mode"] == false).await;
    send(&mut ws, json!({"type":"start_line_check"})).await;
    state_where(&mut ws, |v| check_on(v) == "fresnel-l").await;
    send(&mut ws, json!({"type":"new_show","name":"Other"})).await;
    let st = state_where(&mut ws, |v| v["meta"]["show_file"] == "Other").await;
    assert!(st["state"]["line_check"].is_null());
    running.shutdown().await;
    let _ = std::fs::remove_dir_all(data);
}

#[tokio::test]
async fn cable_order_is_saved_and_goes_with_the_lights() {
    let data = temp_dir("cable");
    let running = server::start(config(&data)).await.unwrap();
    let mut ws = connect(&format!("ws://{}/ws", running.addr)).await;
    let st = next_of(&mut ws, "state").await;
    let mut order = st["state"]["cable_order"].as_array().unwrap().clone();
    assert_eq!(order[0], "fresnel-l");
    order.reverse();
    send(&mut ws, json!({"type":"set_cable_order","lights":order})).await;
    state_where(&mut ws, |v| v["meta"]["unsaved"] == true).await;
    state_where(&mut ws, |v| v["meta"]["unsaved"] == false).await;
    let saved = std::fs::read(data.join("shows/My show.json")).unwrap();
    let saved: Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(saved["cable_order"], json!(order));
    // A new show on the same lights has them plugged in the same way.
    send(&mut ws, json!({"type":"new_show","name":"Next"})).await;
    let st = state_where(&mut ws, |v| v["meta"]["show_file"] == "Next").await;
    assert_eq!(st["state"]["cable_order"], json!(order));
    running.shutdown().await;
    let _ = std::fs::remove_dir_all(data);
}
