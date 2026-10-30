// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! `apk-osc` — the OSC bridge as its own container: UDP in, MQTT out.
//!
//! THE PUMP THAT WAS `orchestrator/src/services/bridges.rs`, moved into the
//! crate that speaks the protocol by PLAN-3316.01 (audit §10.2, step 6.4). The
//! event loop is the one that ran there, line for line in what it publishes; the
//! runner (`apk-plugin-runner`) adds what the orchestrator did for it — config,
//! last will, self test — and exits the process if this pump ever returns.
//!
//! OFF PORT 8000. The orchestrator listened on 8000 because it was written
//! before the web portal took that port, and the two could not run on one host
//! network namespace together. The default is 9000 now, in `config.ini` (so the
//! retained config says the port the socket is really on) and `APK_OSC_PORT`
//! overrides it.
//!
//! BIND: `APK_OSC_BIND`, loopback when unset — the `--osc-bind` default this
//! replaces, for the same reason. The container sets 0.0.0.0 INSIDE its bridge
//! network and publishes the port on the host's loopback only, which is the same
//! exposure by a different route; see APK:plugin:OSC/Docker/docker-compose.yml.

use std::net::IpAddr;

use apk_plugin_runner::republish::{publisher, republish, PublishTally};

const CONFIG_INI: &str = include_str!("../../config.ini");

fn main() {
    // This crate's own name and version into `incoming/api` (PLAN-3407.01).
    apk_plugin_runner::stamp!();
    apk_plugin_runner::serve(
        apk_plugin_runner::Plugin {
            token: "osc",
            config_ini: CONFIG_INI,
            self_test: apkaudio_osc::self_test::self_test_json,
        },
        vec![("run_osc_bridge", Box::new(|host: String, port: u16| run_osc_bridge(&host, port)))],
    )
}

/// Where to listen: `APK_OSC_BIND` / `APK_OSC_PORT`, else loopback and the
/// `[osc] port` of this crate's own `config.ini`.
fn listen_address() -> (IpAddr, u16) {
    let bind = std::env::var("APK_OSC_BIND")
        .ok()
        .and_then(|b| b.trim().parse::<IpAddr>().ok())
        .unwrap_or(IpAddr::from([127, 0, 0, 1]));
    let configured = apk_plugin_runner::ini_to_json(CONFIG_INI)["osc"]["port"]
        .as_str()
        .and_then(|p| p.parse::<u16>().ok())
        .unwrap_or(9000);
    let port = std::env::var("APK_OSC_PORT")
        .ok()
        .and_then(|p| p.trim().parse::<u16>().ok())
        .unwrap_or(configured);
    (bind, port)
}

/// How long a bridge that cannot start waits before trying again, and so how
/// long its unkept `unavailable` statement is good for.
const RETRY: std::time::Duration = std::time::Duration::from_secs(30);

/// Say the bridge cannot run, in the shared `agent_state` vocabulary. Its
/// retain flag is not honoured: the statement is unkept and lives one RETRY at
/// a time, so it leaves the bus once the bridge starts.
fn say_unavailable(client: &rumqttc::Client, reason: &str) {
    match apkaudio_contracts::agent_state::AgentReport::unavailable("osc", reason)
        .and_then(|a| a.publications())
    {
        Ok(entries) => {
            for (topic, payload, _retain) in entries {
                let _ = client.publish(topic, rumqttc::QoS::AtMostOnce, false, payload);
            }
        }
        // `osc` is a literal this file owns — a failure is a bug here.
        Err(e) => eprintln!("⚠️  [OSC] agent state not published: {e}"),
    }
}

fn run_osc_bridge(mqtt_host: &str, mqtt_port: u16) {
    let (osc_mqtt, mut osc_conn) = publisher("apkaudio-osc-publisher", mqtt_host, mqtt_port);
    std::thread::spawn(move || {
        apkaudio_contracts::broker_backoff::drain(
            "osc-publisher",
            osc_conn.iter(),
            |e| matches!(e, rumqttc::ConnectionError::ConnectionRefused(_)),
            |_| {},
        );
    });

    // No runtime is a standing condition, not a crash: returning hands the
    // runner a finished pump, which it exits 70 on, and Docker restarts the
    // container into the same refusal forever. So the bridge stays up, SAYS it
    // is unavailable (unkept, restated each retry) and tries again — the same
    // shape as AVB-Milan's capture loop and NMOS's mDNS daemon loop.
    let runtime = loop {
        match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
            Ok(runtime) => break runtime,
            Err(why) => {
                let reason = format!("no tokio runtime: {why}");
                eprintln!("🛑 [OSC] {reason} — saying so, retrying in {}s", RETRY.as_secs());
                say_unavailable(&osc_mqtt, &reason);
                std::thread::sleep(RETRY);
            }
        }
    };
    let (bind, port) = listen_address();
    println!("🚀 [AGENT] Launching Native OSC Agent on {bind}:{port}...");

    runtime.block_on(async move {
        let osc_agent = apkaudio_osc::OscAgent::new(bind.to_string(), port);
        let (osc_tx, mut osc_rx) = tokio::sync::mpsc::channel(100);
        // `start` SUPERVISES (a held port is reported and retried, PLAN-1018.01)
        // and runs its receive pump inline, so it gets a task of its own while
        // the republication loop below runs on this one.
        tokio::spawn(async move {
            osc_agent.start(osc_tx).await;
        });

        let mut osc_failures = PublishTally::new("OSC");
        while let Some(osc_event) = osc_rx.recv().await {
            // THE BRIDGE TRIMS, NOT THE CRATE'S AGENT: `OscEvent::address` is the
            // wire contract and keeps OSC's leading slash; `message_topic` turns
            // it into `System/Protocols/osc/Message/…` through the contract, so
            // MQTT gets its spelling from one place. PLAN-1119.01,
            // LOOSE-osc-bin-osc — see the crate's lib.rs.
            let topic = match apkaudio_osc::message_topic(&osc_event.address) {
                Ok(topic) => topic,
                Err(why) => {
                    eprintln!("   ⚠️  [OSC] {} has no topic: {why}", osc_event.address);
                    continue;
                }
            };
            let payload = osc_event.value.to_string();
            // THE LINE FOLLOWS THE PUBLISH. PLAN-1120.01.
            if republish(&osc_mqtt, &mut osc_failures, &topic, &payload) {
                println!("   📡 [OSC MQTT] ⮜ {} = {}", topic, payload);
            }
        }
    });
}
