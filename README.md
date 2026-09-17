# APK:plugin:OSC

The OSC bridge — OSC over UDP republished to `APK.audio/Protocol/GuiOsc/…`, one container.

| | |
|---|---|
| **Recipe** | `Docker/docker-compose.yml` — no Dockerfile: it runs a binary from the shared plugin image built by `APK:plugins:Build` |
| **Source** | `SRC/` (this repository — https://github.com/LikeDotAudio/APK.plugin.protocol.OSC.git) — bin `apk-osc`; oaRustCore and the plugin image build it |
| **Profile** | `control` |
| **Talks to** | the broker; UDP `127.0.0.1:9000` on the host (`APK_OSC_PUBLISH`, `APK_OSC_PORT`) |

Was a pump in `orchestrator/src/services/bridges.rs` on UDP 8000, the web portal's port. Bridge networking with the port published on loopback, the `--osc-bind` default it replaces. Moved into its own container by PLAN-3316.01 (step 6.4).

---

*© 2026 — Written & Maintained by Anthony P. Kuzub. MIT Licence.*
