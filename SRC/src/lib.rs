// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! OSC over UDP: decode a packet, flatten a bundle, hand each message on as an
//! `OscEvent` whose `address` is the OSC address string exactly as it arrived.
//!
//! **That address is a wire contract, not a label.** The OSC bridge
//! (`src/bin/apk-osc.rs`, once `orchestrator/src/services/bridges.rs`) builds an MQTT topic
//! out of it, so anything this crate puts in `address` a subscriber has to
//! match on. The tests at the foot of this file pin that string.
//!
//! THE LEADING SLASH STAYS HERE AND IS TRIMMED THERE. `address` is what OSC put
//! on the wire, and a consumer that is not MQTT wants exactly that. The bridge
//! is what turns it into a topic, so the bridge is what owes MQTT its spelling:
//! it strips the one leading slash and publishes
//! `APK.audio/System/Protocols/osc/Message/mixer/1/fader`, built by
//! [`message_topic`] through `apkaudio_contracts::topics::protocols` rather than
//! typed. Until 2026-09-10 the topic carried an empty level (PLAN-232.01 found
//! it, PLAN-1119.01 fixed it); until LOOSE-osc-bin-osc it was the literal
//! `APK.audio/Protocol/GuiOsc/…` — singular `Protocol`, outside this module's
//! own `System/Protocols/osc/` tree, and sharing a branch with the old GUI
//! frame's `Host`/`Port`/`Enable`/`Log` settings, so an OSC address `/Enable`
//! landed on a setting.
//!
//! ONE RECEIVE LOOP. `OscAgent::pump` is it. The pyo3 `OscServer` (`socket.rs`,
//! feature `python`, a second UDP thread with its own decode) existed only
//! because NODE.BareMetal linked this crate in-process; the node links no
//! plugin since the 2026-10-30 audit, so it and the feature are retired.
//!
//! THE OLD TREE `APK.audio/Protocol/GuiOsc/…` IS DEPRECATED and nothing
//! publishes it: messages are `APK.audio/System/Protocols/osc/Message/…` only
//! (see ARCHITECTURE.md, "Deprecated topics").
use rosc::{OscPacket, OscType};
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use serde_json::{json, Value};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

/// The longest a receive waits before the pump takes a turn anyway (RP-09).
///
/// A UDP listener on a quiet network may hear nothing for hours, and a pump
/// parked inside `recv_from` for that long can neither `tick()` nor notice its
/// receiver is gone. Bounded at a fraction of the runner's stall window
/// (`APK_PLUGIN_STALL_SECS`, default 120 s), so a silent socket is never read
/// as a stalled agent while a wedged one still is. Not a discovery interval:
/// it is the agent's own liveness cadence, so it is not a config.ini key.
pub const IDLE_TURN: Duration = Duration::from_secs(10);

/// The leaf under `System/Protocols/osc/` that inbound messages hang from.
pub const MESSAGE_LEAF: &str = "Message";

/// The bus topic one OSC message is republished under:
/// `APK.audio/System/Protocols/osc/Message/{level}/…`.
///
/// Built by the contract (`topics::protocols`), not by `format!`. The one
/// leading slash OSC puts on the wire is stripped; every address level goes
/// through `sanitize_segment`, so a level the topic charset cannot carry (`.`,
/// a space, an empty level from `//`) is coerced rather than refused — an OSC
/// sender is not ours to reject. `Err` only if the contract itself refuses.
pub fn message_topic(address: &str) -> Result<String, apkaudio_contracts::topics::TopicError> {
    use apkaudio_contracts::topics::{protocols, sanitize_segment};
    let levels: Vec<String> = address
        .strip_prefix('/')
        .unwrap_or(address)
        .split('/')
        .map(sanitize_segment)
        .collect();
    let mut path = vec![MESSAGE_LEAF];
    path.extend(levels.iter().map(String::as_str));
    protocols("osc", &path)
}

/// A simple structure to represent our unified internal state format
#[derive(Debug, Clone)]
pub struct OscEvent {
    pub address: String,
    pub value: Value,
}

pub struct OscAgent {
    pub host: String,
    pub port: u16,
}

/// Which of `broker_backoff`'s two curves a failure belongs on.
///
/// THE TWO AXES NAME TWO DIFFERENT FACTS, and reading the second as the first
/// is what filled 366 GiB of `.rig/mosquitto.log` at 24 GB/hour on this bench.
/// The distinction is written down here rather than re-derived, because
/// `PLAN-1017.01` had to derive it for MIDI and `PLAN-836.01` for AES70 and all
/// three arrived at the same reading. PLAN-1018.01.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    /// A fault in this process's environment. It will not fix itself, so
    /// retrying it fast achieves nothing but a full disk. 2 s to 60 s, and it
    /// says so out loud once a minute.
    Configuration,
    /// Something expected to fix itself, without anybody changing a file.
    /// 250 ms to 5 s, quietly.
    Transient,
}

/// Which curve a BIND failure belongs on.
///
/// `AddrInUse` is the case this plan was carved for: port 8000 held by a second
/// orchestrator. That is a configuration fault — two processes were told to own
/// one port — and it does not resolve by asking again quickly. It is retried on
/// the slow curve rather than refused outright, because the *other* way to hold
/// a port is to be shutting down, and that does free up.
///
/// `PermissionDenied` is the same kind of fact from the other direction: a port
/// this process may not have. `AddrNotAvailable` is NOT — an address that is
/// not on this host YET is an interface still coming up, and that is seconds
/// away, so it takes the fast curve with everything else.
pub fn bind_axis(kind: std::io::ErrorKind) -> Axis {
    match kind {
        std::io::ErrorKind::AddrInUse | std::io::ErrorKind::PermissionDenied => Axis::Configuration,
        _ => Axis::Transient,
    }
}

/// Something the agent needs said out loud — AS A VALUE, not as a `println!`.
///
/// IT IS A VALUE SO THAT A TEST CAN READ IT. The defect this type exists to
/// close is that `bridges.rs` wrote `let _ = osc_agent.start(osc_tx).await;`,
/// so a UDP bind that never happened produced no line anywhere while the
/// `Launching Native OSC Agent` println above had already claimed success.
/// Nothing could have caught that, because there was nothing to catch: the only
/// report the agent could make was an `io::Error` the caller discarded.
/// PLAN-1018.01.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Report {
    /// The socket is open and the pump is running.
    Bound { address: String, after_failures: u64 },
    /// The bind failed. `axis` is which curve the wait came off.
    BindFailed { address: String, axis: Axis, reason: String, wait: Duration },
    /// `recv_from` failed. `suppressed` is how many IDENTICAL failures went
    /// unreported since the last time this spoke, so a quiet log still carries
    /// the true count.
    ReceiveFailed { reason: String, suppressed: u64, wait: Duration },
    /// A datagram arrived after a run of failures.
    ReceiveRecovered { after_failures: u64 },
    /// Nobody is left to publish for. The one ending that stops the agent.
    ReceiverGone,
}

/// The default reporter: a `Report` in this crate's own voice.
pub fn say(report: Report) {
    match report {
        Report::Bound { address, after_failures: 0 } => {
            println!("📡 [OSC AGENT] Listening on {address}");
        }
        Report::Bound { address, after_failures } => {
            println!("📡✅ [OSC AGENT] Listening on {address} — bound after {after_failures} failed attempt(s)");
        }
        Report::BindFailed { address, axis: Axis::Configuration, reason, wait } => {
            apk_plugin_runner::elog!(
                error,
                "📡❌ [OSC AGENT] NOT LISTENING — could not bind {address}: {reason}. \
                 Something else on this host holds that port; retrying in {wait:?}"
            );
        }
        Report::BindFailed { address, axis: Axis::Transient, reason, wait } => {
            apk_plugin_runner::elog!(warn, "📡⚙️ [OSC AGENT] could not bind {address}: {reason} — retrying in {wait:?}");
        }
        Report::ReceiveFailed { reason, suppressed: 0, wait } => {
            apk_plugin_runner::elog!(error, "📡⚙️❌ [OSC AGENT] Socket receive error: {reason} — next attempt in {wait:?}");
        }
        Report::ReceiveFailed { reason, suppressed, wait } => {
            apk_plugin_runner::elog!(
                error,
                "📡⚙️❌ [OSC AGENT] Socket receive error: {reason} — next attempt in {wait:?} \
                 ({suppressed} identical failure(s) since the last line)"
            );
        }
        Report::ReceiveRecovered { after_failures } => {
            println!("📡✅ [OSC AGENT] receiving again, after {after_failures} failure(s)");
        }
        Report::ReceiverGone => {
            println!(
                "📡 [OSC AGENT] the event channel has no receiver left — stopping \
                 rather than listening for nobody"
            );
        }
    }
}

impl OscAgent {
    pub fn new(host: String, port: u16) -> Self {
        Self { host, port }
    }

    /// Listen for OSC over UDP, for as long as anybody is listening to US.
    ///
    /// IT DOES NOT RETURN WHILE `tx` HAS A RECEIVER, and it no longer returns a
    /// `Result` — because its one caller discarded it. `bridges.rs` wrote
    /// `let _ = osc_agent.start(osc_tx).await;`, and `UdpSocket::bind(&addr)?`
    /// was the ONLY failure this function could report, so port 8000 already
    /// taken produced silence three lines under a println claiming the agent
    /// had launched. There is nothing to discard now: a bind that fails is
    /// reported and retried on the curve its `ErrorKind` earns.
    pub async fn start(&self, tx: mpsc::Sender<OscEvent>) {
        self.supervise(tx, say).await;
        // `supervise` returns for one reason only — nobody is left to publish
        // for — and this agent cannot serve past that (ROAD-3478).
        apk_plugin_runner::loopback::fatal("the event channel has no receiver left");
    }

    /// `start`, with the reporting at arm's length so a test can read it.
    ///
    /// THE BIND RETRIES RATHER THAN REFUSING, which is a different answer from
    /// the one `PLAN-836.01` gave AES70's `from_config()`. That one returns and
    /// stays returned, correctly: a config file that does not parse will not
    /// parse on the second read. A held port is not that — the process holding
    /// it may be shutting down — so this supervises, and `bind_axis` decides
    /// how hard it leans on the door.
    pub async fn supervise<R>(&self, tx: mpsc::Sender<OscEvent>, mut report: R)
    where
        R: FnMut(Report),
    {
        let address = format!("{}:{}", self.host, self.port);
        let mut backoff = apkaudio_contracts::broker_backoff::Backoff::new();
        let mut failures = 0u64;
        let mut last_reason: Option<String> = None;

        loop {
            // RP-09: one tick per supervise turn; the longest wait below is the
            // backoff's 60 s ceiling, inside the runner's stall window.
            apk_plugin_runner::tick();
            if tx.is_closed() {
                report(Report::ReceiverGone);
                return;
            }

            match UdpSocket::bind(&address).await {
                Ok(socket) => {
                    report(Report::Bound { address: address.clone(), after_failures: failures });
                    // No `on_success` and no counter reset: `pump` below exits
                    // for exactly one reason -- nobody left to publish for --
                    // so this loop never turns again and there is nothing for a
                    // reset to be read by. `failures` has already been reported.
                    let socket = Arc::new(socket);
                    // One 64 KiB buffer for the life of the socket: `pump` owns
                    // it and lends it to this closure per datagram, which is why
                    // the closure takes `&mut [u8]` and returns a BORROWED
                    // future. The `Box::pin` is one allocation per datagram —
                    // the same one `handle_packet` below has always made.
                    self.pump(
                        &tx,
                        move |buffer| {
                            let socket = socket.clone();
                            Box::pin(async move {
                                socket.recv_from(buffer).await.map(|(size, _peer)| size)
                            })
                        },
                        &mut report,
                    )
                    .await;
                    // `pump` returns for one reason only, and it has reported it.
                    return;
                }
                Err(error) => {
                    failures += 1;
                    let axis = bind_axis(error.kind());
                    let retry = backoff.on_failure(axis == Axis::Configuration);
                    let reason = error.to_string();
                    // Speak on the backoff's own throttle, and always on the
                    // first occurrence of a NEW reason: a condition that has
                    // just changed is news even in the curve's quiet stretch.
                    // That rule is `Retry::is_news`, which also advances the
                    // latch, so this loop cannot report a change and then
                    // forget to record it. It was written out here -- reading
                    // the `Retry::message` field for a schedule, i.e. reading a
                    // sentence about `.rig/broker.env` to learn when a UDP bind
                    // may complain. PLAN-3303.01.
                    if retry.is_news(&reason, &mut last_reason) {
                        report(Report::BindFailed {
                            address: address.clone(),
                            axis,
                            reason,
                            wait: retry.wait,
                        });
                    }
                    apkaudio_contracts::broker_backoff::wait_out(&retry, tokio::time::sleep).await;
                }
            }
        }
    }

    /// Read datagrams until there is nobody left to publish for.
    ///
    /// `receive` IS A PARAMETER BECAUSE A `recv_from` ERROR CANNOT BE PROVOKED
    /// ON DEMAND from a bound UDP socket, and what this function does when one
    /// arrives repeatedly is the whole subject. `supervise` supplies the real
    /// socket; `mod tests` supplies a scripted failure.
    ///
    /// EVERY RECEIVE ERROR IS TRANSIENT HERE, and that is a decision rather than
    /// an omission. The socket is already bound — whatever `bind_axis` had to
    /// say has been said — so there is no configuration reading left for a
    /// failure on a socket that exists. It gets the fast curve, 250 ms to 5 s.
    ///
    /// IT DOES NOT `break`, and that was already right: a UDP listener has no
    /// peer to lose and must not stop because one read failed. What was missing
    /// was the pace and the throttle. The old arm was a bare `eprintln!` with
    /// neither, so a persistent error printed one line per turn at whatever
    /// rate the kernel returned it.
    ///
    /// EVERY TURN TICKS (RP-09), and a turn comes at least every [`IDLE_TURN`]:
    /// a receive that has heard nothing by then is dropped (`recv_from` is
    /// cancel-safe) and the loop goes round, so a silent socket still says it is
    /// alive and a receiver that went away while nothing was arriving is noticed
    /// within one `IDLE_TURN` rather than at the next datagram.
    pub async fn pump<F, R>(&self, tx: &mpsc::Sender<OscEvent>, mut receive: F, report: &mut R)
    where
        F: for<'b> FnMut(
            &'b mut [u8],
        ) -> Pin<Box<dyn Future<Output = std::io::Result<usize>> + Send + 'b>>,
        R: FnMut(Report),
    {
        let mut buffer = vec![0u8; 65535];
        let mut backoff = apkaudio_contracts::broker_backoff::Backoff::new();
        let mut failures = 0u64;
        let mut suppressed = 0u64;
        let mut last_reason: Option<String> = None;

        loop {
            apk_plugin_runner::tick();
            if tx.is_closed() {
                report(Report::ReceiverGone);
                return;
            }

            let Ok(received) = tokio::time::timeout(IDLE_TURN, receive(&mut buffer)).await else {
                // Nothing arrived this turn: not a failure, just a quiet network.
                continue;
            };
            match received {
                Ok(size) => {
                    // TRAFFIC, counted for the loopback telemetry (ROAD-3478):
                    // every datagram on the OSC port is one packet, decodable
                    // or not — the fact that moves `running` to `serving`.
                    apk_plugin_runner::loopback::packet_received();
                    if failures > 0 {
                        report(Report::ReceiveRecovered { after_failures: failures });
                        failures = 0;
                        suppressed = 0;
                        last_reason = None;
                    }
                    backoff.on_success();
                    if let Ok((_, packet)) = rosc::decoder::decode_udp(&buffer[..size]) {
                        handle_packet(packet, tx).await;
                    }
                }
                Err(error) => {
                    failures += 1;
                    // `{:?}` because that is the spelling the old arm used and
                    // it is what anyone grepping a bench log will have.
                    let reason = format!("{error:?}");
                    let retry = backoff.on_failure(false);
                    // Same rule as the bind loop above, and the same function.
                    // `should_speak` is false for every failure on the
                    // transient curve, which is the only curve reached here, so
                    // this reduces to "has the reason changed" exactly as the
                    // hand-rolled comparison did -- and the `else` still counts
                    // what was not said. PLAN-3303.01.
                    if retry.is_news(&reason, &mut last_reason) {
                        report(Report::ReceiveFailed {
                            reason,
                            suppressed: std::mem::take(&mut suppressed),
                            wait: retry.wait,
                        });
                    } else {
                        suppressed = suppressed.saturating_add(1);
                    }
                    apkaudio_contracts::broker_backoff::wait_out(&retry, tokio::time::sleep).await;
                }
            }
        }
    }
}

// Inline comment: Logic for handle_packet
fn handle_packet<'a>(
    packet: OscPacket,
    tx: &'a mpsc::Sender<OscEvent>,
) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
    Box::pin(async move {
        match packet {
            OscPacket::Message(message) => {
                if let Some(json_val) = convert_osc_args(message.args) {
                    let event = OscEvent {
                        address: message.addr,
                        value: json_val,
                    };
                    let _ = tx.send(event).await;
                }
            }
            OscPacket::Bundle(bundle) => {
                for sub_packet in bundle.content {
                    handle_packet(sub_packet, tx).await;
                }
            }
        }
    })
}

// Inline comment: Logic for convert_osc_args
fn convert_osc_args(args: Vec<OscType>) -> Option<Value> {
    if args.is_empty() {
        return None;
    }
    
    // If it's a single value, unwrap it from the array
    if args.len() == 1 {
        return Some(osc_type_to_json(&args[0]));
    }

    // Otherwise return a JSON array
    let json_array: Vec<Value> = args.iter().map(osc_type_to_json).collect();
    Some(json!(json_array))
}

// Inline comment: Logic for osc_type_to_json
fn osc_type_to_json(arg: &OscType) -> Value {
    match arg {
        OscType::Int(i) => json!(i),
        OscType::Float(f) => json!(f),
        OscType::String(s) => json!(s),
        OscType::Blob(_) => json!("[BLOB]"),
        OscType::Time(t) => json!({ "seconds": t.seconds, "fraction": t.fractional }),
        OscType::Long(l) => json!(l),
        OscType::Double(d) => json!(d),
        OscType::Char(c) => json!(c.to_string()),
        OscType::Color(c) => json!({ "r": c.red, "g": c.green, "b": c.blue, "a": c.alpha }),
        OscType::Midi(m) => json!({ "port": m.port, "status": m.status, "data1": m.data1, "data2": m.data2 }),
        OscType::Bool(b) => json!(b),
        OscType::Array(arr) => {
            let json_arr: Vec<Value> = arr.content.iter().map(osc_type_to_json).collect();
            json!(json_arr)
        }
        OscType::Nil => Value::Null,
        OscType::Inf => json!("INFINITY"),
    }
}

/// The one publication an event becomes on the bus: its topic
/// ([`message_topic`]) and its value as JSON text. What `apk-osc` republishes,
/// unretained — tested end to end in `tests/bridge.rs`.
pub fn publication(event: &OscEvent) -> Result<(String, String), apkaudio_contracts::topics::TopicError> {
    Ok((message_topic(&event.address)?, event.value.to_string()))
}

#[cfg(test)]
mod tests {
    //! The first tests this crate has ever had. They PIN what the pump does
    //! rather than certify that it is right, and three of them pin a defect:
    //! a bare OSC message reaches the bus as nothing, a blob reaches it as the
    //! word `[BLOB]`, and the address is concatenated into a topic that
    //! therefore carries an empty level. Each is named so that fixing it
    //! arrives here as a red test instead of as silence.

    use super::*;
    use rosc::{OscArray, OscBundle, OscColor, OscMessage, OscMidiMessage, OscTime};

    /// The manifest the binary compiles in parses, declares the loopback port
    /// and lists the keys of config.ini's [osc] it reads (ROAD-3478).
    /// None is unread: `enabled` is read by apk-plugin-runner (module_enabled).
    #[test]
    fn the_compiled_in_manifest_parses_and_reads_every_config_key() {
        let manifest = apkaudio_contracts::embedded_manifest!().expect("agent.toml parses");
        assert_eq!(manifest.name, "osc");
        assert_eq!(manifest.telemetry_port, 8208);
        let config = apk_plugin_runner::ini_to_json(include_str!("../config.ini"));
        let keys: Vec<&str> = config["osc"].as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(manifest.unread_config_keys(keys), Some(0), "every [osc] key is read — `enabled` by the runner (module_enabled)");
    }

    fn message(addr: &str, args: Vec<OscType>) -> OscPacket {
        OscPacket::Message(OscMessage { addr: addr.to_string(), args })
    }

    fn bundle(content: Vec<OscPacket>) -> OscPacket {
        OscPacket::Bundle(OscBundle {
            timetag: OscTime { seconds: 0, fractional: 1 },
            content,
        })
    }

    /// Drain everything the pump produced for one packet.
    async fn events_for(packet: OscPacket) -> Vec<OscEvent> {
        let (tx, mut rx) = mpsc::channel(16);
        handle_packet(packet, &tx).await;
        drop(tx);
        let mut out = Vec::new();
        while let Some(event) = rx.recv().await {
            out.push(event);
        }
        out
    }

    #[test]
    fn one_argument_is_unwrapped_and_several_are_handed_on_together() {
        assert_eq!(convert_osc_args(vec![OscType::Int(7)]), Some(json!(7)));
        assert_eq!(
            convert_osc_args(vec![OscType::Int(1), OscType::String("on".into())]),
            Some(json!([1, "on"]))
        );
    }

    #[tokio::test]
    async fn a_message_with_no_arguments_reaches_the_bus_as_nothing() {
        // `/play` with no argument is an ordinary OSC bang and every console
        // sends them. `convert_osc_args` returns None for an empty argument
        // list and the pump then sends no event at all, so the press is not
        // published late -- it is not published.
        assert_eq!(convert_osc_args(vec![]), None);
        assert!(events_for(message("/play", vec![])).await.is_empty());
    }

    #[tokio::test]
    async fn the_address_is_passed_through_verbatim_and_the_bridge_trims_it_into_a_topic() {
        let events = events_for(message("/mixer/1/fader", vec![OscType::Float(0.5)])).await;
        assert_eq!(events.len(), 1);
        // The address keeps its leading slash, which is what OSC puts on the wire.
        assert_eq!(events[0].address, "/mixer/1/fader");

        // And this is what the OSC bridge builds out of it, in
        // `src/bin/apk-osc.rs` (once the orchestrator's `bridges.rs`). THIS ASSERTION USED TO
        // READ `GuiOsc//mixer/1/fader` -- the doubled slash is an empty MQTT
        // topic level, and it was pinned deliberately by PLAN-232.01 so that a
        // fix would arrive RED rather than silently. PLAN-1119.01 is that fix:
        // the bridge strips the one leading slash, and this is now the topic
        // every OSC message on the bench is published under.
        // LOOSE-osc-bin-osc: built by the contract, under this module's tree.
        let topic = message_topic(&events[0].address).unwrap();
        assert_eq!(topic, "APK.audio/System/Protocols/osc/Message/mixer/1/fader");
        assert!(matches!(
            apkaudio_contracts::topics::parse(&topic),
            apkaudio_contracts::topics::ParsedTopic::Protocols { .. }
        ));
    }

    #[test]
    fn an_address_level_the_topic_charset_cannot_carry_is_coerced_not_refused() {
        assert_eq!(
            message_topic("/ch.1//gain db").unwrap(),
            "APK.audio/System/Protocols/osc/Message/ch_1/_/gain_db"
        );
        assert_eq!(message_topic("play").unwrap(), "APK.audio/System/Protocols/osc/Message/play");
    }

    #[tokio::test]
    async fn a_bundle_is_flattened_in_order_and_so_is_a_bundle_inside_it() {
        let packet = bundle(vec![
            message("/a", vec![OscType::Int(1)]),
            bundle(vec![
                message("/b", vec![OscType::Int(2)]),
                message("/c", vec![OscType::Int(3)]),
            ]),
            message("/d", vec![OscType::Int(4)]),
        ]);

        let events = events_for(packet).await;
        let seen: Vec<(&str, &Value)> =
            events.iter().map(|e| (e.address.as_str(), &e.value)).collect();
        assert_eq!(
            seen,
            vec![("/a", &json!(1)), ("/b", &json!(2)), ("/c", &json!(3)), ("/d", &json!(4))]
        );
    }

    #[tokio::test]
    async fn a_blob_reaches_the_bus_as_a_placeholder_and_its_bytes_do_not() {
        let events = events_for(message("/sysex", vec![OscType::Blob(vec![0xF0, 0x7E, 0xF7])])).await;
        assert_eq!(events[0].value, json!("[BLOB]"));
    }

    // ── The bind report and the paced receive loop ──────────────────────
    //
    // PLAN-1018.01. Two defects, one call site apart, and neither was visible
    // while the bench behaved: the bind error was discarded by `let _ =` at the
    // call site, and the `recv_from` error arm was a bare `eprintln!` with no
    // pace and no throttle. Both are now readable as VALUES, which is what
    // makes them testable at all.

    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    /// Everything the agent said, and the receiver it is saying it for.
    ///
    /// Dropping the receiver is the agent's own documented way to stop, so
    /// every test here ends through that path rather than aborting the future
    /// from outside.
    struct Listener {
        seen: Rc<RefCell<Vec<Report>>>,
        receiver: Rc<RefCell<Option<mpsc::Receiver<OscEvent>>>>,
    }

    impl Listener {
        fn new() -> (Self, mpsc::Sender<OscEvent>) {
            let (sender, receiver) = mpsc::channel(16);
            (
                Self {
                    seen: Rc::new(RefCell::new(Vec::new())),
                    receiver: Rc::new(RefCell::new(Some(receiver))),
                },
                sender,
            )
        }

        /// A reporter that records, and hangs up once `stop` says it has seen
        /// enough.
        fn reporter(&self, stop: usize) -> impl FnMut(Report) + use<> {
            let seen = self.seen.clone();
            let receiver = self.receiver.clone();
            move |report| {
                seen.borrow_mut().push(report);
                if seen.borrow().len() >= stop {
                    receiver.borrow_mut().take();
                }
            }
        }

        fn reports(&self) -> Vec<Report> {
            self.seen.borrow().clone()
        }
    }

    /// `AddrInUse` is a configuration fault and everything ordinary is not.
    #[test]
    fn a_held_port_is_a_configuration_fault_and_a_missing_interface_is_not() {
        use std::io::ErrorKind;
        assert_eq!(bind_axis(ErrorKind::AddrInUse), Axis::Configuration);
        assert_eq!(bind_axis(ErrorKind::PermissionDenied), Axis::Configuration);
        // An address not on this host YET is an interface coming up: seconds.
        assert_eq!(bind_axis(ErrorKind::AddrNotAvailable), Axis::Transient);
        assert_eq!(bind_axis(ErrorKind::Other), Axis::Transient);
    }

    /// THE PLAN'S FIRST CLOSE CONDITION. A port somebody else holds is
    /// REPORTED, not returned quietly into a `let _ =`.
    #[tokio::test(start_paused = true)]
    async fn a_port_already_held_is_reported_as_a_bind_failure_rather_than_swallowed() {
        // A real socket on a real port, so the agent meets a real AddrInUse.
        let holder = UdpSocket::bind("127.0.0.1:0")
            .await
            .expect("the test could not bind a port of its own to hold");
        let held = holder.local_addr().expect("the held socket has no address").port();

        let agent = OscAgent::new("127.0.0.1".to_string(), held);
        let (listener, sender) = Listener::new();
        agent.supervise(sender, listener.reporter(1)).await;

        let reports = listener.reports();
        assert!(
            !reports.iter().any(|r| matches!(r, Report::Bound { .. })),
            "the agent claimed to be listening on a port another socket holds: {reports:?}"
        );
        match reports.first() {
            Some(Report::BindFailed { address, axis, wait, .. }) => {
                assert_eq!(address, &format!("127.0.0.1:{held}"));
                assert_eq!(*axis, Axis::Configuration, "a held port is a configuration fault");
                assert_eq!(*wait, apkaudio_contracts::broker_backoff::REFUSAL_FIRST);
            }
            other => panic!("a bind that could not happen was not reported: {other:?}"),
        }
        assert_eq!(reports.last(), Some(&Report::ReceiverGone));
        drop(holder);
    }

    /// And a port nobody holds says so, on the same channel.
    #[tokio::test(start_paused = true)]
    async fn a_free_port_reports_that_it_bound_on_the_first_attempt() {
        let agent = OscAgent::new("127.0.0.1".to_string(), 0);
        let (listener, sender) = Listener::new();
        agent.supervise(sender, listener.reporter(1)).await;

        match listener.reports().first() {
            Some(Report::Bound { address, after_failures }) => {
                assert!(address.starts_with("127.0.0.1:"), "{address}");
                assert_eq!(*after_failures, 0);
            }
            other => panic!("binding a free port was not reported: {other:?}"),
        }
    }

    /// RP-09: a socket that never hears anything still takes turns, so the
    /// pump ticks and notices a receiver that went away during the silence.
    #[tokio::test(start_paused = true)]
    async fn a_silent_socket_still_turns_and_notices_the_receiver_is_gone() {
        let agent = OscAgent::new("127.0.0.1".to_string(), 0);
        let (listener, sender) = Listener::new();
        let mut reporter = listener.reporter(usize::MAX);
        let receiver = listener.receiver.clone();
        let started = tokio::time::Instant::now();
        tokio::task::LocalSet::new()
            .run_until(async {
                tokio::task::spawn_local(async move {
                    tokio::time::sleep(IDLE_TURN * 3).await;
                    receiver.borrow_mut().take();
                });
                agent
                    .pump(
                        &sender,
                        |buffer| {
                            Box::pin(async move {
                                let _ = &*buffer;
                                std::future::pending::<std::io::Result<usize>>().await
                            })
                        },
                        &mut reporter,
                    )
                    .await;
            })
            .await;
        assert_eq!(listener.reports(), vec![Report::ReceiverGone]);
        assert!(started.elapsed() <= IDLE_TURN * 4, "the pump waited past one idle turn: {:?}", started.elapsed());
    }

    /// Always fail, with the same error, `turns` times; hang up on the last.
    fn always_failing(
        turns: Rc<Cell<usize>>,
        stop_at: usize,
        receiver: Rc<RefCell<Option<mpsc::Receiver<OscEvent>>>>,
        kind: std::io::ErrorKind,
    ) -> impl for<'b> FnMut(&'b mut [u8]) -> Pin<Box<dyn Future<Output = std::io::Result<usize>> + Send + 'b>>
    {
        move |buffer| {
            turns.set(turns.get() + 1);
            if turns.get() >= stop_at {
                receiver.borrow_mut().take();
            }
            Box::pin(async move {
                // Moving the buffer in is what ties this future to the lifetime
                // the pump lends it; nothing is read from it on a failure.
                let _ = &*buffer;
                Err(std::io::Error::new(kind, "the socket said no"))
            })
        }
    }

    /// Fail `change_after` times with one error, then with a different one.
    fn changing_failure(
        turns: Rc<Cell<usize>>,
        stop_at: usize,
        receiver: Rc<RefCell<Option<mpsc::Receiver<OscEvent>>>>,
    ) -> impl for<'b> FnMut(&'b mut [u8]) -> Pin<Box<dyn Future<Output = std::io::Result<usize>> + Send + 'b>>
    {
        move |buffer| {
            let turn = turns.get() + 1;
            turns.set(turn);
            if turn >= stop_at {
                receiver.borrow_mut().take();
            }
            let kind = if turn <= 5 {
                std::io::ErrorKind::ConnectionReset
            } else {
                std::io::ErrorKind::WouldBlock
            };
            Box::pin(async move {
                let _ = &*buffer;
                Err(std::io::Error::new(kind, "the socket said no"))
            })
        }
    }

    /// Fail `fail_for` times, then hand over a real datagram every turn.
    fn failing_then_delivering(
        turns: Rc<Cell<usize>>,
        packet: Vec<u8>,
        fail_for: usize,
        stop_at: usize,
        receiver: Rc<RefCell<Option<mpsc::Receiver<OscEvent>>>>,
    ) -> impl for<'b> FnMut(&'b mut [u8]) -> Pin<Box<dyn Future<Output = std::io::Result<usize>> + Send + 'b>>
    {
        move |buffer| {
            let turn = turns.get() + 1;
            turns.set(turn);
            if turn >= stop_at {
                receiver.borrow_mut().take();
            }
            let packet = packet.clone();
            Box::pin(async move {
                if turn <= fail_for {
                    let _ = &*buffer;
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::ConnectionReset,
                        "the socket said no",
                    ));
                }
                buffer[..packet.len()].copy_from_slice(&packet);
                Ok(packet.len())
            })
        }
    }

    /// Twenty consecutive receive failures must not be twenty turns in no time
    /// and twenty lines in the log — and must not be ONE line either.
    ///
    /// This asserted exactly one line until PLAN-1118.01, which is the defect
    /// that plan is about: a `recv_from` that keeps failing printed once and
    /// then nothing, for ever, while `suppressed` counted up and was never
    /// emitted because the only thing that flushed it was a CHANGE of reason
    /// that never came. `broker_backoff` now speaks on the transient curve on a
    /// schedule as well, so the count gets out — nothing in this file changed.
    #[tokio::test(start_paused = true)]
    async fn a_repeated_receive_error_is_paced_and_says_what_the_quiet_stretch_hid() {
        let agent = OscAgent::new("127.0.0.1".to_string(), 0);
        let (listener, sender) = Listener::new();
        let turns = Rc::new(Cell::new(0usize));
        let mut report = listener.reporter(usize::MAX);
        let began = tokio::time::Instant::now();

        agent
            .pump(
                &sender,
                always_failing(
                    turns.clone(),
                    20,
                    listener.receiver.clone(),
                    std::io::ErrorKind::ConnectionReset,
                ),
                &mut report,
            )
            .await;

        assert_eq!(turns.get(), 20, "the pump stopped reading early");

        // 250ms, 500, 1000, 2000, 4000, then the 5s ceiling fifteen times.
        let elapsed = began.elapsed();
        assert!(
            elapsed >= Duration::from_secs(60),
            "twenty failures took {elapsed:?} -- the loop is spinning, not pacing"
        );

        let spoken: Vec<(String, u64)> = listener
            .reports()
            .into_iter()
            .filter_map(|r| match r {
                Report::ReceiveFailed { reason, suppressed, .. } => Some((reason, suppressed)),
                _ => None,
            })
            .collect();

        // The first failure, then one more when a minute of paced waiting has
        // gone by: 500ms + 1s + 2s + 4s then the 5s ceiling eleven times is
        // 62.5s, so the sixteenth call is the one that speaks and it stands for
        // the fourteen between. The last four are swallowed and the loop ends
        // before another minute is up.
        assert_eq!(
            spoken.len(), 2,
            "twenty identical failures produced {} lines; one is silence, twenty is a flood",
            spoken.len()
        );
        assert_eq!(spoken[0].1, 0, "the first failure suppressed nothing");
        assert_eq!(spoken[1].1, 14, "the second line does not say what it stands for");
    }

    /// A failure that CHANGES is news, and it carries what the quiet stretch hid.
    #[tokio::test(start_paused = true)]
    async fn a_failure_that_changes_speaks_again_and_reports_what_it_suppressed() {
        let agent = OscAgent::new("127.0.0.1".to_string(), 0);
        let (listener, sender) = Listener::new();
        let turns = Rc::new(Cell::new(0usize));
        let receiver = listener.receiver.clone();
        let mut report = listener.reporter(usize::MAX);

        agent
            .pump(&sender, changing_failure(turns.clone(), 8, receiver), &mut report)
            .await;

        let spoken: Vec<(String, u64)> = listener
            .reports()
            .into_iter()
            .filter_map(|r| match r {
                Report::ReceiveFailed { reason, suppressed, .. } => Some((reason, suppressed)),
                _ => None,
            })
            .collect();
        assert_eq!(spoken.len(), 2, "a changed error is news and was not reported: {spoken:?}");
        assert_eq!(spoken[0].1, 0, "the first failure suppressed nothing");
        assert_eq!(
            spoken[1].1, 4,
            "the four identical failures between the two lines were not counted: {spoken:?}"
        );
    }

    /// A datagram after a run of failures resets the curve and says so.
    #[tokio::test(start_paused = true)]
    async fn a_datagram_after_a_run_of_failures_is_reported_as_a_recovery() {
        let agent = OscAgent::new("127.0.0.1".to_string(), 0);
        let (listener, sender) = Listener::new();
        let turns = Rc::new(Cell::new(0usize));
        let receiver = listener.receiver.clone();
        let mut report = listener.reporter(usize::MAX);

        let packet = rosc::encoder::encode(&message("/fader", vec![OscType::Float(0.5)]))
            .expect("the test could not encode an OSC message");

        agent
            .pump(
                &sender,
                failing_then_delivering(turns.clone(), packet, 3, 5, receiver),
                &mut report,
            )
            .await;

        assert!(
            listener
                .reports()
                .iter()
                .any(|r| matches!(r, Report::ReceiveRecovered { after_failures: 3 })),
            "three failures then a datagram was not reported as a recovery: {:?}",
            listener.reports()
        );
    }

    #[test]
    fn every_osc_type_this_crate_knows_has_a_json_shape() {
        // rosc's `OscType` has fifteen variants and `osc_type_to_json` matches
        // all fifteen exhaustively; this is the list, so a rosc upgrade that
        // adds one -- or renames a field inside one -- fails here rather than
        // changing a payload that is already on the bus.
        let cases: Vec<(OscType, Value)> = vec![
            (OscType::Int(-3), json!(-3)),
            (OscType::Float(1.5), json!(1.5)),
            (OscType::String("hi".into()), json!("hi")),
            (OscType::Blob(vec![1, 2]), json!("[BLOB]")),
            (
                OscType::Time(OscTime { seconds: 9, fractional: 4 }),
                json!({ "seconds": 9, "fraction": 4 }),
            ),
            (OscType::Long(-9_000_000_000), json!(-9_000_000_000i64)),
            (OscType::Double(0.25), json!(0.25)),
            (OscType::Char('x'), json!("x")),
            (
                OscType::Color(OscColor { red: 1, green: 2, blue: 3, alpha: 4 }),
                json!({ "r": 1, "g": 2, "b": 3, "a": 4 }),
            ),
            (
                OscType::Midi(OscMidiMessage { port: 1, status: 144, data1: 60, data2: 100 }),
                json!({ "port": 1, "status": 144, "data1": 60, "data2": 100 }),
            ),
            (OscType::Bool(true), json!(true)),
            (
                OscType::Array(OscArray { content: vec![OscType::Int(1), OscType::Bool(false)] }),
                json!([1, false]),
            ),
            (OscType::Nil, Value::Null),
            (OscType::Inf, json!("INFINITY")),
        ];

        for (arg, want) in &cases {
            assert_eq!(&osc_type_to_json(arg), want, "{arg:?} lost its shape");
        }
        // Fourteen listed; `Bool` covers both of its states and there is no
        // fifteenth that carries a shape of its own.
        assert_eq!(cases.len(), 14);
    }
}

/// This crate's own self test — what it can prove about itself with nothing
/// plugged in. Reached from the bus through `outgoing/selftest_run`; see
/// `apkaudio_contracts::self_test` for the two inputs and the withdrawal the
/// first of them performs. PLAN-459.01.
pub mod self_test;
