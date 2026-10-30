# PLUGIN.OSC delivery

← [Publishing](INDEX.md) · [Repo README](../../README.md)

## Built

No Dockerfile here. `apk-osc` is compiled into the shared plugin image `apk-plugins:local` from the
`DISCOVERY.Engine/SRC` workspace:

```sh
docker build -f PODS/POD.THICK/DISCOVERY.Engine/Docker/Dockerfile --target plugins -t apk-plugins:local .
```

The `python` feature (`cargo check -p apkaudio-osc --features python`) is built by nothing.

## Tested

By hand: `cargo test -p apkaudio-osc` (17 tests; the supervisor's backoff runs on tokio's paused
clock). The runner answers `outgoing/selftest_run` for module `osc`.

## Shipped

`Docker/docker-compose.yml` extends `plugin-bridge` and is `include:`d into compose project
`apk-audio`; `Plugin-OSC` starts on nodes whose roles include `control`, with UDP
`${APK_OSC_PORT:-9000}` published on `${APK_OSC_PUBLISH:-127.0.0.1}`. DockTor's
`PODS/POD.manager/MANAGER.Docktor/K8/up-stack.sh` rebuilds one stack. Messages land on the broker;
no live URL of its own.

## Not automated

* No CI builds or tests it.
* A code change reaches the running container only after the plugin image is rebuilt and the stack
  brought up again.
