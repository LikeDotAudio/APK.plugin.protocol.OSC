# 🔍 Architecture audit — PLUGIN.OSC (2026-10-30)

Audited against the APK.audio multi-repo architecture standard: coupling, boundaries, duplication, contracts.
← [Audits](INDEX.md) · Improvements: [🛣Roadmap/IMPROVEMENTS.md](../%F0%9F%9B%A3Roadmap/IMPROVEMENTS.md)

## Bounded context
The OSC bridge: OSC over UDP (default 9000, loopback-published) republished to `APK.audio/System/Protocols/osc/Message/…`, one container (`Plugin-OSC`, bin `apk-osc`). Rust crate `apkaudio-osc` (~1.4k lines). Whole repo read.

## Context map
| Talks to | How (topic / endpoint / file / import) | Relationship |
|---|---|---|
| APK.plugin.SDK | git deps `tag = "sdk-v0.5"` (`SRC/Cargo.toml:8,10`); `topics::protocols`, `sanitize_segment`, `broker_backoff`, `self_test`, `ini_to_json` | Conformist to a versioned SDK |
| DISCOVERY.Engine | compose `extends: ../../../DISCOVERY.Engine/Docker/plugin-base.yml` (`Docker/docker-compose.yml:18-19`); workspace member; `[patch]` overrides the SDK tag | Customer–Supplier (by relative path) |
| NODE.BareMetal Core | path-depends on this crate with `features = ["python"]` (pulls in `src/socket.rs`) | Supplier (by source) |
| OSC controllers | `udp://127.0.0.1:9000` (`APK_OSC_PUBLISH`, `APK_OSC_PORT`) | Anti-Corruption Layer (OSC → bus) |
| Bus | publishes `APK.audio/System/Protocols/osc/Message/{address…}` (`SRC/src/lib.rs:49-60`), unavailable notices (`bin/apk-osc.rs:66-72`) | Published Language |

## Scorecard
| Category | Score (0–3) | Finding |
|---|---|---|
| Coupling & Cohesion | 3 | Versioned SDK deps; compose `extends` and the engine `[patch]` are the documented house pattern; no in-process consumer. |
| Boundary Integrity | 3 | Topics only through the contract (`message_topic`/`publication`); rosc decode in `lib.rs`; the broker client is the runner's — no direct rumqttc. |
| Duplication Control | 3 | One receive loop; volumes included, not copied. |
| Testing & Contracts | 3 | 18 unit tests incl. topic shapes; `tests/bridge.rs` binds, receives and asserts the publication; SDK CI pinned. |
| Change management | 3 | SDK and CI pinned to `sdk-v0.5`; the old `GuiOsc` tree recorded as deprecated in ARCHITECTURE.md. |
Score key: 3 meets the standard · 2 minor gaps · 1 significant gaps · 0 absent / violated.

## Findings
1. **GOOD: every topic goes through the contract.** `SRC/src/lib.rs` builds `…/osc/Message/…` with `apkaudio_contracts::topics::protocols("osc", …)` and `sanitize_segment`; tests pin the shape.
2. **GOOD: configuration is single-sourced.** The port comes from `SRC/config.ini` (`port = 9000`, published retained by the runner) with `APK_OSC_PORT` / `APK_OSC_BIND` as overrides.
3. **GOOD: endpoint declared by the container** (`audio.apk.endpoint.1` label) and published to loopback by default — the port is an explicit, documented exception to the gateway model.

Delivered items are recorded in [🌍Publishing/DELIVERY.md](../%F0%9F%8C%8DPublishing/DELIVERY.md).
