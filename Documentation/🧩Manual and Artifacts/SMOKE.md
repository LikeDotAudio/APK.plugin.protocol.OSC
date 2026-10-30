# Smoke test — PLUGIN.OSC

Is `PLUGIN.OSC` deployed? Written by `.apk.scripts/smoke.py` from the module's own shape; what each check means is in that script's header.

← [Wiki home](../README.md)

**❌ FAIL** — 1/2 checks, since 2026-10-30 12:51 EDT

| Check | Target | Result | Detail |
|---|---|---|---|
| pushed | [APK.plugin.protocol.OSC](https://github.com/LikeDotAudio/APK.plugin.protocol.OSC.git) | ✅ | HEAD is on origin |
| container | `Plugin-OSC` | ❌ | exited, unhealthy |

Re-run: `python3 .apk.scripts/smoke.py PODS/POD.THICK/PLUGINS/PLUGIN.OSC`

<!-- smoke:sig f91d234cfe79 since 2026-10-30 12:51 EDT -->
