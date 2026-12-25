# PLUGIN.OSC contracts

← [Standards and Protocols](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

Every contract that this code keeps. Paths are under `SRC/`.

## MQTT topics

| Topic | Content | Kept by |
|---|---|---|
| `APK.audio/System/Protocols/osc/Message/{level}/...` | the argument as JSON, QoS 1, not retained | `src/lib.rs:62` `message_topic` |
| `APK.audio/Protocol/GuiOsc/...` | deprecated, nothing publishes it | `tests/bridge.rs` |

One leading slash is removed. Each level passes through `sanitize_segment`. The plugin subscribes to no message topic.

## OSC wire

| Item | Value | Kept by |
|---|---|---|
| Transport | UDP, default port 9000 | `src/bin/apk-osc.rs` `listen_address` |
| Decoding | `rosc`; bundles flattened in order | `src/lib.rs` |
| `OscEvent::address` | keeps the leading slash (pinned by a test) | `src/lib.rs` tests |

## Retry contract

`AddrInUse` and `PermissionDenied`: 2 s to 60 s. All other errors: 250 ms to 5 s (`src/lib.rs:117` `bind_axis`). A receive turn is at most 10 s (`IDLE_TURN`, `src/lib.rs:49`).

## Exported functions and types

`run_osc_bridge(host, port)`, `OscAgent` (`start`, `supervise`, `pump`), `OscEvent`, `message_topic`, `publication`, `Report`, `Axis`, `bind_axis`.

## Environment variables

| Name | Meaning |
|---|---|
| `APK_OSC_BIND` | bind address, default `127.0.0.1`; the container sets `0.0.0.0` |
| `APK_OSC_PORT` | UDP port, default `[osc] port` |
| `APK_OSC_PUBLISH` | host address of the published port, default `127.0.0.1` (compose) |

## Configuration keys (`config.ini`, `[osc]`)

`raise` = `always-on`, `enabled`, `port` = 9000.

## Shared runner contracts

The binary is built on `apk-plugin-runner` (the `APK.plugin.SDK` repository). The runner keeps these contracts for this module. File paths are those of the monorepo engine tree.

| Contract | Value | Kept by |
|---|---|---|
| Broker | `MQTT_HOST`, `MQTT_PORT`, `APK_MQTT_USERNAME`, `APK_MQTT_PASSWORD` | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:363` (usage text), `Docker/plugin-base.yml` |
| Config, retained | `APK.audio/System/Protocols/osc/config` (the compiled-in `config.ini` as JSON), `/status` = `online`, `/host` on a broker the bench owns | `DISCOVERY.Engine/SRC/RUNNER/src/wire.rs:181` |
| Last will, retained | `APK.audio/System/Protocols/osc/incoming/state` = `unavailable` | `DISCOVERY.Engine/SRC/RUNNER/src/wire.rs:36` |
| Tick | `APK.audio/System/Protocols/osc/incoming/telemetry`: `uptime_s`, `pid`, `last_tick_age_s`, `image_rev`, `counters` | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:409` |
| API description | `APK.audio/System/Protocols/osc/incoming/api` (retained); asked again on `APK.audio/System/Protocols/osc/outgoing/api_get` | `DISCOVERY.Engine/SRC/RUNNER/src/api.rs:262`, `wire.rs:152` |
| Self test | `APK.audio/System/Protocols/osc/outgoing/selftest` and `/outgoing/selftest_run`; the result comes back in the `incoming/` family | `DISCOVERY.Engine/SRC/RUNNER/src/wire.rs:159`, `wire.rs:337` |
| Override | `APK_PLUGIN_CONFIG` = a `config.ini` file that replaces the compiled-in one | `DISCOVERY.Engine/SRC/RUNNER/src/group.rs:34` |
| Watchdog | `APK_PLUGIN_STALL_SECS` (default 120), `APK_PLUGIN_DRAIN_SECS` (default 8), `APK_POD` | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:369` |
| Command line | no arguments runs; `--help`, `--version` print and exit; anything else exits 2 | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:355` |
| Disable | `enabled = false` in the module section: the process idles and reports `stub`, "disabled in config" | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:446` |
| Health check | `apk-plugin-health` reads the file the tick writes | `DISCOVERY.Engine/Docker/plugin-base.yml` |
| Loopback telemetry | `GET /status` and `GET /telemetry` on `127.0.0.1:8208`; `APK_TELEMETRY_PORT` moves it, `0` turns it off | `SRC` `agent.toml` `[telemetry]`, `DISCOVERY.Engine/SRC/RUNNER/src/loopback.rs:53` |

## Addition: agent state when the bridge cannot run

| Contract | Direction | Retained | Detail | Kept at |
|---|---|---|---|---|
| `AgentReport::unavailable` (module `osc`) | publish | no (QoS 0) | said when there is no async runtime; tried again each 30 s | `SRC/src/bin/apk-osc.rs:67-93` |

## Names in the source that are not contracts

The source holds these names. Each one is not a contract, for the reason given.

| Name | File and line | Why |
|---|---|---|
| `APK.audio/System/Protocols/osc/Message/mixer/1/fader` | `SRC/src/lib.rs:538` | test value in unit test code: instance of pattern `APK.audio/System/Protocols/osc/Message/{level}/…` |
| `APK.audio/System/Protocols/osc/Message/ch_1/_/gain_db` | `SRC/src/lib.rs:549` | test value in unit test code: instance of pattern `APK.audio/System/Protocols/osc/Message/{level}/…` |
| `APK.audio/System/Protocols/osc/Message/play` | `SRC/src/lib.rs:551` | test value in unit test code: instance of pattern `APK.audio/System/Protocols/osc/Message/{level}/…` |

## Additions from the line-by-line audit

Paths follow the convention at the top of this page.

### Payload, socket and container

| Contract | Detail | Kept at |
|---|---|---|
| Arguments | one argument gives a value, more give an array, none is dropped; blob `"[BLOB]"`; time `{seconds, fraction}`; colour `{r, g, b, a}`; MIDI `{port, status, data1, data2}`; infinity `"INFINITY"`; nil `null` | `src/lib.rs:410-444` |
| Root leaf | `Message` | `src/lib.rs:52` |
| Receive buffer | 65535 bytes | `src/lib.rs:322` |
| Compose | `${APK_OSC_PUBLISH:-127.0.0.1}:${APK_OSC_PORT:-9000}` UDP; profile `control`; `Plugin-OSC` | `Docker/docker-compose.yml:50-51` |

## Audit coverage

**Read line by line** (9 files): `.github/workflows/ci.yml`, `.gitignore`, `Docker/docker-compose.yml`, `SRC/Cargo.toml`, `SRC/agent.toml`, `SRC/config.ini`, `SRC/src/bin/apk-osc.rs`, `SRC/src/lib.rs`, `SRC/src/self_test.rs`.

Limit of that reading: blank lines, comment-only `//` lines, lines that hold only a closing bracket, and inline `#[cfg(test)]` modules were left out. A line was cut at 300 characters.

**Not read:** `SRC/tests/bridge.rs`.

*Part of APK.audio. MIT Licence.*
