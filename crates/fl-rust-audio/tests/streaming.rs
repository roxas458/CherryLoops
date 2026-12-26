use fl_rust_audio::{
    Engine, MixerStrip,
    audio_clip::AudioClip,
    streaming::{Source, StreamClip},
};
use std::sync::Arc;
fn source() -> Arc<Source> {
    let file = tempfile::Builder::new().suffix(".wav").tempfile().unwrap();
    let mut wav = hound::WavWriter::new(
        file.reopen().unwrap(),
        hound::WavSpec {
            channels: 1,
            sample_rate: 48000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for i in 0..192000 {
        wav.write_sample(if i < 144000 { 8192i16 } else { 16384i16 })
            .unwrap();
    }
    wav.finalize().unwrap();
    Arc::new(Source::open(file.path()).unwrap())
}
#[test]
fn prefetch_and_restart() {
    let s = source();
    assert_eq!(s.seconds(), 4.);
    assert_eq!(s.frame(0.), Some([0.25; 2]));
    s.cue(3.5);
    for _ in 0..200 {
        if s.frame(3.5).is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(s.frame(3.5), Some([0.5; 2]));
    assert_eq!(s.frame(4.), None);
    assert_eq!(s.peak(3.3, 3.8), 0.5);
    assert_eq!(s.frame(0.), Some([0.25; 2]));
}
#[test]
fn route_stream_and_stop() {
    let mut e = Engine::new(48000, 120.);
    let clip = AudioClip {
        start: 0.,
        length: 1.,
        offset: 0.,
        gain: 1.,
        pan: -1.,
        fade_in: 0.,
        fade_out: 0.,
        bus: 9,
        track: 100,
    };
    e.swap_streams(vec![StreamClip {
        clip,
        source: source(),
    }]);
    e.set_song(true);
    e.play();
    assert_eq!(e.next_frame(), [0.25, 0.]);
    e.set_mixer(
        9,
        MixerStrip {
            mute: true,
            ..Default::default()
        },
    );
    assert_eq!(e.next_frame(), [0.; 2]);
    e.stop();
    assert_eq!(e.beat(), 0.);
}
#[test]
fn invalid_file() {
    let f = tempfile::NamedTempFile::new().unwrap();
    assert!(Source::open(f.path()).is_err());
}
#[test]
#[ignore = "Set FL_AUDIO_FIXTURES to a folder containing tone.{wav,mp3,flac,ogg,m4a}"]
fn codec_fixtures() {
    let root = std::path::PathBuf::from(std::env::var_os("FL_AUDIO_FIXTURES").unwrap());
    for ext in ["wav", "mp3", "flac", "ogg", "m4a"] {
        let src = Source::open(&root.join(format!("tone.{ext}"))).unwrap();
        assert!((src.seconds() - 1.).abs() < 0.1, "{ext}");
        assert!(src.peak(0.1, 0.9) > 0.01, "{ext}");
    }
}
