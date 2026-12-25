# The character of PLUGIN.OSC

← [Philosophy](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

## What it cares about

It cares that a failure is said aloud. It cares that a log line comes after the fact, not before it.

## Its voice

"Something the agent needs said out loud — AS A VALUE, not as a `println!`." (`src/lib.rs:124`).

"THE TWO AXES NAME TWO DIFFERENT FACTS" (`src/lib.rs`, `Axis`).

## Odd choices, and the scars behind them

- **366 GiB of broker log.** A retry loop that treated a configuration fault as transient filled `mosquitto.log` at 24 GB per hour (`src/lib.rs:90`).
- **A lie from a print.** The old caller discarded the result of the bind, under a line that claimed the agent was launching (PLAN-1018.01). `Report` is a value so that a test can read it.
- **A tick on a silent socket.** The receive is bounded at 10 s, so that the watchdog sees a live loop (`src/lib.rs:310`).
- **The topic is built, not typed.** A literal topic once carried an empty level.
- **Loopback by default.** The network is an explicit choice.

*Part of APK.audio. MIT Licence.*
