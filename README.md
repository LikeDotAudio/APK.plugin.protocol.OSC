# APK:plugin:OSC

**Documentation:** [Manual](Documentation/%F0%9F%A7%A9Manual%20and%20Artifacts/MANUAL.md) · [Contracts](Documentation/%F0%9F%A4%9DStandards%20and%20Protocols/CONTRACTS.md) · [Character](Documentation/%F0%9F%8F%9BPhilosophy/CHARACTER.md) · [Development ideas](Documentation/%F0%9F%92%A1Notes%20and%20Ideas/DEVELOPMENT-IDEAS.md)

The OSC bridge — OSC over UDP republished to `APK.audio/System/Protocols/osc/Message/…`, one container.

**Wiki:** [Documentation/README.md](Documentation/README.md) — principles, architecture, delivery.

| | |
|---|---|
| **Recipe** | `Docker/docker-compose.yml` — no Dockerfile: it runs a binary from the shared plugin image built by `PODS/POD.THICK/DISCOVERY.Engine/Docker/Dockerfile`, extending `plugin-bridge` in `DISCOVERY.Engine/Docker/plugin-base.yml` |
| **Source** | `SRC/` (this repository — https://github.com/LikeDotAudio/APK.plugin.protocol.OSC.git) — crate `apkaudio-osc`, a member of the `DISCOVERY.Engine/SRC` workspace; bin `apk-osc` |
| **Container** | `Plugin-OSC`, command `apk-osc` |
| **Profile** | `control` |
| **Network** | the default bridge; UDP `${APK_OSC_PORT:-9000}` published on `${APK_OSC_PUBLISH:-127.0.0.1}` only |
| **Talks to** | the broker; it listens for OSC and sends nothing back |
| **Bus token** | `osc` |

## What it does

`apk-osc` (`src/bin/apk-osc.rs`) runs one agent, `run_osc_bridge`, under
`apk_plugin_runner::serve`. It binds a UDP socket, decodes every OSC packet
with `rosc`, flattens bundles, and republishes each message:

```
OSC  /mixer/1/fader 0.75   →   MQTT  APK.audio/System/Protocols/osc/Message/mixer/1/fader = 0.75
```

QoS 1, **retain clear** (`apk_plugin_runner::republish::republish`). The OSC
address keeps its leading slash in `OscEvent::address` (`src/lib.rs`, the wire
contract a test pins); `message_topic` strips exactly one slash, passes each
level through `sanitize_segment`, and builds the topic with
`apkaudio_contracts::topics::protocols`. (Until LOOSE-osc-bin-osc it was the
literal `APK.audio/Protocol/GuiOsc/…` — that tree is **deprecated**, nothing
publishes it; see ARCHITECTURE.md, *Deprecated topics*.)
The value is the argument as JSON. It subscribes to nothing.

A bind that fails is **reported and retried**, never swallowed
(`OscAgent::supervise`, PLAN-1018.01): `AddrInUse` and `PermissionDenied` are
configuration faults on the slow curve (2 s → 60 s, said once a minute); every
other error is transient on the fast curve (250 ms → 5 s). Failed publishes are
tallied and reported in batches, not per message (`PublishTally`).

The runner adds the retained config at `APK.audio/System/Protocols/osc/config`,
`incoming/state` / `telemetry` / `api`, and the self test (`src/self_test.rs`).

## Configuration

| What | Where |
|---|---|
| Port | `APK_OSC_PORT`, else `[osc] port` in `SRC/config.ini` (9000 — off 8000, which is the web portal's) |
| Bind address | `APK_OSC_BIND`, else `127.0.0.1`. The container sets `0.0.0.0` inside its bridge network; the exposure is the `ports:` line |
| LAN exposure | `APK_OSC_PUBLISH=0.0.0.0` on compose, deliberately |
| Broker | `MQTT_HOST` / `MQTT_PORT` from the runner |

There is one receive loop, `OscAgent::pump`. The pyo3 `OscServer`
(`src/socket.rs`, feature `python`) is retired (audit 2026-10-30): the node
links no plugin in-process any more.

## Build, run, test

```sh
# from PODS/POD.THICK/DISCOVERY.Engine/SRC
cargo test -p apkaudio-osc                     # 18 + 1 tests (2026-10-30; tests/bridge.rs binds and receives one packet)

COMPOSE_PROFILES=control docker compose -f PODS/POD.THICK/PLUGINS/PLUGIN.OSC/Docker/docker-compose.yml up -d --build
```

`apk-osc` takes no arguments — `--help` starts the bridge against the broker.
The supervisor tests run on tokio's paused clock, so proving a 60 s backoff
does not take 60 s.

## Philosophy

- **The address is a wire contract.** What OSC put on the wire stays in
  `address`; only the MQTT edge changes its spelling, by exactly one slash
  (`src/lib.rs` header and tests; `src/bin/apk-osc.rs`).
- **A failure is a value, said out loud.** Bind failures come back as a
  `Report` a test can read, because the old caller's `let _ =` hid a bind that
  never happened (`src/lib.rs`, `Report`, `say`).
- **Two axes of failure, two curves.** A configuration fault does not fix
  itself and is retried slowly; a transient one quickly — the reading that
  ended a 366 GiB broker log (`Axis`, `bind_axis` in `src/lib.rs`).
- **The log line follows the publish**, not the intent (`src/bin/apk-osc.rs`,
  PLAN-1120.01).
- **Least exposure by default.** Loopback bind and loopback publish; the LAN is
  an explicit choice (`Docker/docker-compose.yml`, `listen_address`).
- **Config declares only what is read** — no topic_listen/publish/ignore keys,
  and `[osc]` holds only the keys that code reads (`SRC/config.ini`, `SRC/agent.toml` `reads`).

- **Topics are built, not typed.** Inbound messages land in the module's own
  `System/Protocols/osc/Message/` tree through the contract (`message_topic`).

---

*© 2026 — Written & Maintained by Anthony P. Kuzub. MIT Licence.*

<!-- wiki:smoke -->
**Smoke test** — ✅ PASS 2/2 since 2026-10-30 14:35 EDT — [results](Documentation/%F0%9F%A7%A9Manual%20and%20Artifacts/SMOKE.md)
<!-- /wiki:smoke -->
