# 0.6.0 development notes

## 1. Workspace boundaries

The fl-rust-audio crate owns synthesis, sampling, transport, mixing, effects, decoded data and streaming. It has no egui or CPAL dependency. The Studio binary owns device selection, project and workspace formats, user commands, editing and presentation. The application version comes from the Cargo workspace.

## 2. Studio

studio.rs constructs the session. workspace.rs coordinates panels and windows. Shortcuts, menus, Browser, transport, rack, piano roll, Playlist, mixer, routing, synth and effects editors have separate modules. history.rs stores up to 256 edits. The project can be edited with no output device. Applying audio settings rebuilds the engine from that state.

## 3. Audio runtime

The device callback drains at most 64 commands per invocation. Engines, displaced samples, effects, pattern boxes, preview receivers and stream lists return to the UI through a retirement ring. When that ring fills, the callback defers commands. A failed stream update stays dirty for retry. The callback renders at most 128 stereo frames at a time and converts to the device format.

## 4. Transport and Playlist

One beat is four sequencer steps. Timeline maps step boundaries to seconds and interpolates inside a step. Playback, trimming, splitting and waveform sampling use that mapping. A source offset is in seconds. Clips remain anchored to beats. Changing tempo can truncate the source or leave silence within a clip. There is no pitch-preserving stretch. The arrangement accepts 128 pattern clips and 128 audio regions across 128 tracks, with 4,096 steps available for audio.

## 5. Media

Symphonia decodes mono or stereo packets on the import worker. Playback starts after preparation. Cancellation is checked between packets when the project changes. Each referenced path shares a source and up to 32,768 peak values. The PCM backing file uses eight bytes per stereo frame, around 22 MiB per minute at 48 kHz. A six-hour input limit applies. A file with an unsupported codec or channel count can fail even with a supported extension.

Each long source has sixteen 8,192-frame slots, about 1 MiB plus a page index and peaks. Two pages remain pinned for restarts. One background reader services all long sources. The callback requests missing pages using atomics, reads with a tag recheck and substitutes silence on a miss. Rapid seeks or many distant offsets of one source may exhaust resident pages. The settings window reports misses. Waveforms and PCM are rebuilt on reopening. Browser previews use a separate 16,384-frame FIFO and decode incrementally. Rack samples remain memory-resident.

## 6. Mixer

Every insert and the master own independent effect processors, filter memory, meters and smoothing state. The send graph rejects cycles before changing the cached order. Pre-fader taps, direct outputs, solo-safe inserts, group changes and smoothing are applied in the block path. The master processes the deterministic sum of direct outputs.

## 7. DSP execution

Single-thread rendering is the default. A device can own a persistent Rayon pool with 2, 4, 8 or 16 workers. Restoring a project transfers that pool. Each dependency layer gathers prior sends in fixed order, then independent inserts process their blocks. The AVX sum kernel has a scalar fallback and scalar remainder. Blocks below 32 frames and singleton layers execute locally. The parallel path waits for workers and has no hard real-time guarantee. Compare deadline overruns on the target device before enabling it.

## 8. Projects

The version-1 JSON schema defaults a missing audio list to empty. Audio records store paths and clip parameters. Paths under the project directory are relative. Missing media remains editable. Each write uses a temporary file in the same directory and syncs before replacement. Manual overwrites preserve a .bak copy. Autosave runs on a 120-second interval for dirty projects. A 32 MiB limit applies to project JSON. Project and rack sample I/O can still block the UI.

## 9. Verification

```sh
cargo fmt --all -- --check
cargo check --locked --workspace --all-targets
cargo test --locked --workspace
bash scripts/check-audio-formats.sh
cargo run --locked --release -p fl-rust-audio --example dsp_bench
```

The optional Bash script needs FFmpeg with MP3, FLAC, Vorbis and AAC encoders. It synthesizes one-second test signals in a temporary directory, runs the fixture tests and removes those files. The benchmark reports the median of five one-second renders after warm-up at 48 kHz, with EQ and four low-pass slots per insert. Mode 0 is the frame reference. Mode 1 is the single-thread block renderer. Modes 2 and 4 use workers. Timings depend on the machine and current load.

For device validation, open the same arrangement at 44.1 and 48 kHz, exercise stop, loop, mixed pattern and audio playback, switch devices, and compare the deadline counter with 1, 2 and 4 threads. Check missing-file recovery after moving the project directory.
