// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! The bridge end to end, minus the broker (audit 2026-10-30): bind the real
//! `OscAgent` on a loopback port, send it one OSC packet over UDP, and assert
//! the publication `apk-osc` makes of it (`apkaudio_osc::publication`, the
//! function the bin calls) — topic under `System/Protocols/osc/Message/` and the
//! JSON payload. Never the deprecated `APK.audio/Protocol/GuiOsc/…` tree.
use rosc::{OscMessage, OscPacket, OscType};
use std::time::Duration;

#[tokio::test]
async fn one_packet_in_becomes_one_publication_out() {
    // A free loopback port: bound, read, released for the agent.
    let port = std::net::UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let agent = apkaudio_osc::OscAgent::new("127.0.0.1".into(), port);
    let (tx, mut rx) = tokio::sync::mpsc::channel(8);
    let running = tokio::spawn(async move { agent.start(tx).await });

    let packet = rosc::encoder::encode(&OscPacket::Message(OscMessage {
        addr: "/mixer/1/fader".into(),
        args: vec![OscType::Float(0.5)],
    }))
    .unwrap();
    let sender = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    // The bind is the agent's own task: say it until it is heard.
    let event = loop {
        sender.send_to(&packet, ("127.0.0.1", port)).unwrap();
        if let Ok(Some(event)) = tokio::time::timeout(Duration::from_millis(200), rx.recv()).await {
            break event;
        }
        assert!(!running.is_finished(), "the agent stopped before it heard anything");
    };

    let (topic, payload) = apkaudio_osc::publication(&event).unwrap();
    assert_eq!(topic, "APK.audio/System/Protocols/osc/Message/mixer/1/fader");
    assert_eq!(payload, "0.5");
    assert!(!topic.contains("GuiOsc"));
    running.abort();
}
