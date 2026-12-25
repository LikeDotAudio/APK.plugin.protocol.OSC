# Principles PLUGIN.OSC keeps

Each rule is pointed at the code that keeps it; where the code bends one, it says so. Ecosystem
rules live in the root: [Doctrine](../../../../../../Documentation/%F0%9F%8F%9BPhilosophy/Doctrine/readme.Doctrine.md),
[Dockers](../../../../../../Documentation/%F0%9F%8F%9BPhilosophy/Dockers/readme.Dockers.md).

← [Philosophy](INDEX.md) · [Repo README](../../README.md)

| Principle | Kept by |
|---|---|
| **The address is a wire contract.** `OscEvent::address` is exactly what OSC put on the wire, leading slash included; only the MQTT edge changes its spelling. | [`lib.rs`](../../SRC/src/lib.rs) header; test `the_address_is_passed_through_verbatim_and_the_bridge_trims_it_into_a_topic`. |
| **Topics are built, not typed.** Inbound messages go to `System/Protocols/osc/Message/{level}/…` through `apkaudio_contracts::topics::protocols`; each level is sanitised, never refused. | `message_topic`, [`lib.rs:49`](../../SRC/src/lib.rs); [`bin/apk-osc.rs`](../../SRC/src/bin/apk-osc.rs). |
| **A failure is a value, said out loud.** Bind failures come back as a `Report`, because the old caller's `let _ =` hid a bind that never happened. | `say`, `lib.rs:137`; `OscAgent::supervise`, `lib.rs:201`. |
| **Two axes of failure, two curves.** `AddrInUse` / `PermissionDenied` are configuration faults, retried slowly (2 s → 60 s, said once a minute); anything else is transient (250 ms → 5 s). | `bind_axis`, `lib.rs:104`. |
| **The log line follows the publish**, not the intent; failed publishes are tallied, not printed per message. | `republish` / `PublishTally` in [`bin/apk-osc.rs`](../../SRC/src/bin/apk-osc.rs) (PLAN-1120.01). |
| **Unkept.** Every message is published with the retain flag clear: a fader value is an event, not state. | `apk_plugin_runner::republish::republish`. |
| **Least exposure by default.** Loopback bind outside a container, loopback publish of the container's port; the LAN is an explicit `APK_OSC_PUBLISH=0.0.0.0`. | `listen_address` in `bin/apk-osc.rs`; `ports:` in [`Docker/docker-compose.yml`](../../Docker/docker-compose.yml). |
| **Config declares only what is read.** No `topic_listen`/`topic_publish`/`topic_ignore`; `[osc]` holds only `raise`, `enabled` and `port`, and `agent.toml` lists them as `reads`. | [`SRC/config.ini`](../../SRC/config.ini). |

## Where the code bends a rule

* None measured. (A tokio runtime that cannot be built is now restated as `Agent/state = unavailable`
  every 30 s and retried by `run_osc_bridge`, not returned into a runner exit 70 and a Docker restart loop.)

## Kept by design (audit 2026-10-30)

* **Compose `extends` DISCOVERY.Engine's `plugin-base.yml`; the image builds the engine `[patch]`,
  not the `sdk-v0.7` tag.** One plugin image and one base service per node; the tag governs this
  repository's own build (`.apk.scripts/plugin_standalone.py` docstring). The house pattern.
* **One receive loop.** The pyo3 door is retired rather than kept beside the agent: a second loop
  with its own decode is a second definition of what an OSC packet becomes.
