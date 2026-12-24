# Cherry Loops (CL Studio)

A free, open-source digital audio workstation written in Rust. MIT licensed.

## 0.2.0 — Development preview

- Channel Rack with up to 32 channels and 16/32/64 steps.
- WAV sampler, drum kit, pitch and envelope controls.
- Piano Roll, polyphonic playback, pattern bank and Playlist.
- Mixer routing, EQ and native audio effects.

## Build

Install stable Rust and Cargo. On Linux install ALSA development headers and pkg-config.

```sh
cargo test --workspace
cargo run --release -p cl-studio
```

Windows executable: `target/release/CLStudio.exe`. Linux executable: `target/release/CLStudio`.

Manual Windows and Linux builds are available under [Actions](https://github.com/roxas458/CherryLoops/actions). macOS CI is temporarily suspended.

## Limitations

Hardware playback validation, project persistence, MIDI and plugin hosting remain pending. Development preview, not production-ready.

## License

MIT.
