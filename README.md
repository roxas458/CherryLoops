# RustTone Studio

An independent, MIT-licensed digital audio workstation written in Rust, inspired by FL Studio.

## 0.1.0 — Native Audio Engine & Sequencer Foundation

Early development preview, not production-ready.

- Native egui/eframe Channel Rack with four channels and 16 steps.
- CPAL audio output, 20–300 BPM, play, stop and loop.
- Mono/stereo WAV loading, linear resampling, gain and pan.
- Stereo peak meters and playback step highlighting.
- Bounded SPSC audio command queue.

## Build

Install stable Rust and Cargo. On Linux install ALSA development headers and pkg-config.

```sh
cargo test --workspace
cargo run --release -p rusttone-studio
```

Windows, Linux and macOS CI builds are available under [Actions](https://github.com/roxas458/RustTone-Studio/actions).

## Usage

Click a channel name to load a WAV file. Toggle steps, adjust gain, pan and tempo, and press Play. Unloaded channels use simple sine tones.

## Runtime validation

Before release, launch the executable, load mono and stereo WAV files into all four channels, verify playback, pan, gain, loop and stop, and listen for glitches during repeated sample changes. CI success does not establish hardware audio compatibility.

Project saving, MIDI, plugins, piano roll and arrangement are not yet implemented.

## License

MIT.
