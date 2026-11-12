# PLUGIN.OSC delivery

← [Publishing](INDEX.md) · [Repo README](../../README.md)

## Built

No Dockerfile here. `apk-osc` is compiled into the shared plugin image `apk-plugins:local` from the
`DISCOVERY.Engine/SRC` workspace:

```sh
docker build -f PODS/POD.THICK/DISCOVERY.Engine/Docker/Dockerfile --target plugins -t apk-plugins:local .
```


## Tested

By hand: `cargo test -p apkaudio-osc` (18 unit + 1 bridge test; the supervisor's backoff runs on tokio's paused
clock). The runner answers `outgoing/selftest_run` for module `osc`.

## Shipped

`Docker/docker-compose.yml` extends `plugin-bridge` and is `include:`d into compose project
`apk-audio`; `Plugin-OSC` starts on nodes whose roles include `control`, with UDP
`${APK_OSC_PORT:-9000}` published on `${APK_OSC_PUBLISH:-127.0.0.1}`. DockTor's
`PODS/POD.manager/MANAGER.Docktor/K8/up-stack.sh` rebuilds one stack. Messages land on the broker;
no live URL of its own.

## Not automated

* This repository's CI runs the SDK's `plugin-ci.yml@sdk-v0.9`; the monorepo CI builds nothing here.
* A code change reaches the running container only after the plugin image is rebuilt and the stack
  brought up again.

## Delivered from the 2026-10-30 audit

Part of the plugin image (`apk-plugins:local`) as `Plugin-OSC`; reaches the running container on the next `up-stack.sh` of the plugins (needs owner).

- **One receive loop** — `src/socket.rs` (pyo3 `OscServer`) and the `python` feature / `pyo3` dependency deleted; `OscAgent::pump` is the only loop. NODE.BareMetal links no plugin in-process (its Core/Cargo.toml), so nothing consumed it.
- **rumqttc behind the runner** — no direct `rumqttc` dependency: the bin drains the runner's `publisher` through `session::paced` and says `unavailable` with `unkept::report`; `publication()` in the lib is what it republishes. Standalone needs the next SDK tag (needs owner).
- **Bin-level test + deprecation note** — `SRC/tests/bridge.rs` binds the real agent, sends one OSC packet over loopback UDP and asserts the publication (`…/osc/Message/mixer/1/fader` = `0.5`, never `GuiOsc`); ARCHITECTURE.md *Deprecated topics* records the old `APK.audio/Protocol/GuiOsc/…` tree.
- **CI pinned** — `plugin-ci.yml@sdk-v0.5`.
- **Shared volumes included** — compose includes `plugin-volumes.yml`; `docker compose config` byte-identical.
- **Compose `extends` plugin-base.yml / engine `[patch]` in the image** — Kept by design (PRINCIPLES.md).

Tested: `cd PODS/POD.THICK/DISCOVERY.Engine/SRC && cargo test -p apkaudio-osc` — 18 + 1 passed, no warnings.
- **SDK tag `sdk-v0.7`** (fb0d8ca → 0f8527e) — `SRC/Cargo.toml` (runner and contracts) and `.github/workflows/ci.yml` (`plugin-ci.yml@sdk-v0.7`). v0.7 carries the runner's `session`, `unkept` and `docker/plugin-volumes.yml`, so the standalone build the items above waited on now works. Verified 2026-10-31: `git archive HEAD`, extracted alone, `cd SRC && cargo test` 18 + 1 passed.
- **SDK `sdk-v0.9`** (PLAN-3432.01) — `SRC/Cargo.toml` takes the SDK at `tag = "sdk-v0.9"`; `.github/workflows/ci.yml` calls `plugin-ci.yml@sdk-v0.9`. Verified 2026-10-31: the tree alone (`git archive`, no `.cargo` patch) against GitHub, `cargo test --workspace --locked` in `SRC` — 19 pass; one `apkaudio-contracts` in the lock.

## Delivered 2026-11-11 – 2026-11-12

From this repository's own commits (the commit message is the record):

- pin sdk-v2.4 (ROAD-3731: contracts 2.4.0 published) (`d18caae`)
- ROAD-3731: error/warn prints go through apk_plugin_runner::elog! (6 lines) so they reach System/Log/<token>/<level> (`de4462f`)

## Releases
- **Released `2.0.0`, tag `v2.0.0`** (2026-11-01, ROAD-3452, the owner's V2) — on `sdk-v2.0` (contracts 2.0.0); every manifest says 2.0.0; GitHub release `v2.0.0`.
