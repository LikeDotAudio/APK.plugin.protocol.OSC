# PLUGIN.OSC operator manual

← [Manual and Artifacts](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

This manual is in ASD-STE100 Simplified Technical English.

## Purpose

This plugin receives Open Sound Control (OSC) messages on UDP. It publishes each message on the bus. It sends nothing back.

## Before you start

- The broker must run on the node.
- The OSC controller must reach the node. The default is this computer only.

## Start the plugin

1. Open a terminal in the APK.audio monorepo.
2. Start the container:

```sh
COMPOSE_PROFILES=control docker compose -f 'PODS/POD.THICK/PLUGINS/PLUGIN.OSC/Docker/docker-compose.yml' up -d
```

CAUTION: `APK_OSC_PUBLISH=0.0.0.0` lets each computer on the network send messages. OSC has no password.

## Screen description

The plugin has no screen. The picture shows the rule for a socket that does not open.

![The two retry curves in the source](../%F0%9F%93%B8Shots/retry-curves.png)

## Operate

### Send a message

1. Point your OSC client at `127.0.0.1` port `9000`.
2. Send `/mixer/1/fader 0.75`.
3. Watch `APK.audio/System/Protocols/osc/Message/mixer/1/fader`.

### Allow the network

1. Set `APK_OSC_PUBLISH` to `0.0.0.0`.
2. Start the container again.

### Change the port

1. Set `APK_OSC_PORT`.
2. Start the container again.

## Troubleshooting

| Problem | Cause | Action |
|---|---|---|
| No messages from another computer | The port is published on loopback only | Set `APK_OSC_PUBLISH` |
| The log says it could not bind | Another process holds the port | Stop that process or change the port |
| The topic differs from the OSC address | The bus does not allow some characters | Read the topic in the broker |
| An old subscriber gets nothing | It reads the deprecated `Protocol/GuiOsc` tree | Subscribe to the new tree |
| The plugin is idle | `enabled = false` | Change `config.ini` |

## Limits

- The messages are not retained.
- A client that starts later gets no old values.
- The plugin flattens bundles. It does not use the time tag.

*Part of APK.audio. MIT Licence.*
