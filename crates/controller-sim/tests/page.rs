//! The page and its WebSocket, end to end, with the MIDI ports swapped for
//! a channel.

use std::sync::{mpsc, Mutex};
use std::time::Duration;

use controller_sim::{router, Sim};
use controllers::Profile;
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::Message;

#[tokio::test(flavor = "multi_thread")]
async fn the_page_presses_pads_and_shows_their_lights() {
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let sim = Sim::new(Profile::bundled().remove(0), move |m| {
        tx.lock().unwrap().send(m).unwrap();
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = router(sim.clone());
    tokio::spawn(async move { axum::serve(listener, app).await });

    // The page and the profile it draws.
    let page = http_get(addr, "/").await;
    assert!(page.contains("(on screen)"));
    let profile = http_get(addr, "/profile").await;
    assert!(profile.contains("\"APC mini mk2\""));

    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/ws"))
        .await
        .unwrap();
    // First the pad lights as they are (none yet).
    let first = next_text(&mut ws).await;
    assert_eq!(first, r#"{"leds":{}}"#);

    // GO on the page goes to the app as MIDI.
    ws.send(Message::text(r#"{"type":"press","note":6}"#))
        .await
        .unwrap();
    ws.send(Message::text(r#"{"type":"fader","cc":56,"value":64}"#))
        .await
        .unwrap();
    ws.send(Message::text("not json")).await.unwrap();
    let got: Vec<[u8; 3]> = (0..2)
        .map(|_| rx.recv_timeout(Duration::from_secs(5)).unwrap())
        .collect();
    assert_eq!(got, vec![[0x90, 6, 127], [0xB0, 56, 64]]);

    // The app lights the GO pad: the page hears about it.
    sim.from_app(&[0x96, 6, 21]);
    let lit = next_text(&mut ws).await;
    assert_eq!(lit, r#"{"leds":{"6":[6,21]}}"#);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_that_goes_away_lets_go_of_what_it_held() {
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let sim = Sim::new(Profile::bundled().remove(0), move |m| {
        tx.lock().unwrap().send(m).unwrap();
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = router(sim);
    tokio::spawn(async move { axum::serve(listener, app).await });

    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/ws"))
        .await
        .unwrap();
    next_text(&mut ws).await;
    // Shift (122) held, GO (6) pressed and let go.
    for msg in [
        r#"{"type":"press","note":122}"#,
        r#"{"type":"press","note":6}"#,
        r#"{"type":"release","note":6}"#,
    ] {
        ws.send(Message::text(msg)).await.unwrap();
    }
    let got: Vec<[u8; 3]> = (0..3)
        .map(|_| rx.recv_timeout(Duration::from_secs(5)).unwrap())
        .collect();
    assert_eq!(got, vec![[0x90, 122, 127], [0x90, 6, 127], [0x80, 6, 0]]);

    // The page closes with Shift still down: the app hears it let go, once.
    drop(ws);
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(5)).unwrap(),
        [0x80, 122, 0]
    );
    assert!(rx.recv_timeout(Duration::from_millis(300)).is_err());
}

async fn next_text<S>(ws: &mut S) -> String
where
    S: StreamExt<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    let msg = tokio::time::timeout(Duration::from_secs(5), ws.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    msg.into_text().unwrap().to_string()
}

async fn http_get(addr: std::net::SocketAddr, path: &str) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
    s.write_all(
        format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n").as_bytes(),
    )
    .await
    .unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).await.unwrap();
    assert!(out.starts_with("HTTP/1.1 200"), "{out}");
    out
}
