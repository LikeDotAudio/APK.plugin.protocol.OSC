# Development ideas in PLUGIN.OSC

← [Notes and Ideas](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

These are directions that the code and its history show. This page holds no to-do list. Roadmap items live only in the monorepo `roadmap.htm`.

## One vocabulary for each protocol

The MIDI, AES70 and OSC agents reached the same reading of the two retry curves (`Axis`, PLAN-1017.01, PLAN-836.01, PLAN-1018.01).

## Into the contract tree

The bridge moved from a literal topic to the contract builder. The old tree is deprecated.

## Time can be tested

The supervisor tests run on the paused clock of tokio, so a 60 s backoff takes no real time.

*Part of APK.audio. MIT Licence.*
