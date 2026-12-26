# FL Rust Studio 0.6.0

A Rust digital audio workstation in development. The workspace contains the native Studio application and a separate audio engine. MIT licensed.

## Make an arrangement

1. Drag a WAV, MP3, FLAC, OGG Vorbis or M4A file from the operating system or Browser onto a Playlist track. **+ Audio** opens a multi-file picker. Files are linked to the project.
2. Wait for the waveform. Use **SONG** to hear audio clips and pattern clips together. **PAT** plays the selected pattern.
3. Drag the middle of a clip to move it. Drag either edge to trim. Click inside the clip to set a snapped edit point, then choose **Split**. **Copy** places another instance directly after the original.
4. Adjust **Gain**, **Pan**, **In** and **Out** on the selected clip. Fade lengths are beats. **Insert** selects a mixer input from 1 to 32. Right-click removes the clip. Ctrl+Z and Ctrl+Y undo and redo edits.
5. Save a .flrust project. Keep the referenced files with the project when moving it. Use **Relink** on an unavailable region to replace the source for every instance of that path.

The Channel Rack, sampler, piano roll, synth, MIDI, mixer sends, EQ and effects remain available. Audio settings offer a single-thread default and optional worker counts for parallel insert processing. Apply the settings to reopen the device.

## Local development

Install stable Rust with Cargo. Linux builds require ALSA development files and pkg-config.

```sh
cargo test --locked --workspace
cargo run --locked --release -p fl-rust-studio
```

See [Engine architecture and verification](docs/engine-0.6.md) for codec checks, benchmarks and operational limits.

## License and disclaimer

MIT. FL-Rust is an independent open-source DAW inspired by FL Studio. It is not affiliated with, endorsed by, or sponsored by Image-Line. It is not a port of Image-Line's proprietary source code.
