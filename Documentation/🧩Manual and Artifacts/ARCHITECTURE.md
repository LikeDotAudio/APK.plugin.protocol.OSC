# PLUGIN.OSC architecture

Crate `apkaudio-osc` (`SRC/`, a member of the `DISCOVERY.Engine/SRC` workspace): an OSC-over-UDP
receiver and the bridge binary `apk-osc` that republishes every message to the bus.

← [Manual and Artifacts](INDEX.md) · [Repo README](../../README.md)

## Use

```sh
cd PODS/POD.THICK/DISCOVERY.Engine/SRC
cargo test -p apkaudio-osc                                   # 18 unit + 1 bridge test
COMPOSE_PROFILES=control docker compose -f PODS/POD.THICK/PLUGINS/PLUGIN.OSC/Docker/docker-compose.yml up -d
mosquitto_sub -t 'APK.audio/System/Protocols/osc/Message/#' -v
# send /mixer/1/fader 0.75 to udp://127.0.0.1:9000 from any OSC client
```

## Files (`SRC/src/`)

| File | Role |
|---|---|
| `bin/apk-osc.rs` | `apk_plugin_runner::serve` (token `osc`) → `run_osc_bridge`; `listen_address`; client from the runner (`publisher`, `session::paced`, `unkept::report`) — no direct rumqttc |
| `lib.rs` | `OscAgent` (`start`, `supervise`, `pump`), packet decode and bundle flattening, `convert_osc_args`, `message_topic`, `publication`, `Report` / `say`, `bind_axis` |
| `../tests/bridge.rs` | binds the real agent on loopback, sends one packet, asserts the publication |
| `self_test.rs` | module `osc` self test |

## Flow

1. `listen_address`: `APK_OSC_BIND` (default `127.0.0.1`; the container sets `0.0.0.0`) and
   `APK_OSC_PORT` (default `[osc] port = 9000` from the compiled-in `config.ini`).
2. `OscAgent::start` → `supervise` binds the UDP socket, retrying on two curves and reporting each
   failure; `pump` decodes each datagram with `rosc`, flattens bundles in order, and sends one
   `OscEvent { address, value }` per message down a channel. Both loops call
   `apk_plugin_runner::tick()` every turn, and `pump` bounds each receive at `IDLE_TURN` (10 s), so a
   silent socket still ticks (arming the runner's stall watchdog) and a receiver gone mid-silence is
   noticed.
3. The bridge loop takes each event, builds `message_topic(address)` →
   `APK.audio/System/Protocols/osc/Message/{level}/…`, and `republish`es the JSON value (retain clear),
   logging only after a successful publish.

The runner adds `APK.audio/System/Protocols/osc/config` (retained), `incoming/state` / `telemetry` /
`api`, and the self test.

## Deprecated topics

| Tree | Status |
|---|---|
| `APK.audio/Protocol/GuiOsc/…` | **Deprecated, unpublished** since LOOSE-osc-bin-osc. It sat outside this module's `System/Protocols/osc/` tree and shared a branch with the old GUI frame's settings (`/Enable` landed on a setting). Subscribers move to `APK.audio/System/Protocols/osc/Message/…`; `tests/bridge.rs` asserts nothing goes to the old tree. |
