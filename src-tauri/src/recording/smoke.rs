//! Explicit opt-in hardware tests. Never run as part of ordinary cargo test.
use super::*;
use crate::settings::{AudioFormat, RateControl};

#[test]
#[ignore = "requires an interactive Windows desktop; writes only release/qa/native-recording"]
fn native_recording_smoke() {
    capture::ensure_desktop()
        .expect("Unlock the Windows desktop before native capture verification");
    let _apartment = audio::Apartment::new().unwrap();
    let directory = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("release/qa/native-recording");
    fs::create_dir_all(&directory).unwrap();
    eprintln!("STAGE fixture");
    let fixture = super::fixture::Fixture::new();
    let screen = &fixture.target;
    let crop = Crop {
        x: 0,
        y: 0,
        width: 640,
        height: 360,
    };
    let mut settings = Settings::default();
    settings.frame_rate = 30;
    settings.rate_control = RateControl::Bitrate;
    settings.bitrate = 2_000_000;
    settings.system_audio = false;
    for (name, format, audio) in [
        ("fixture-silent", AudioFormat::Aac, false),
        ("fixture-aac", AudioFormat::Aac, true),
        ("fixture-mp3", AudioFormat::Mp3, true),
        ("fixture-opus", AudioFormat::Opus, true),
    ] {
        settings.audio_format = format;
        settings.system_audio = audio;
        let path = directory.join(format!("{name}.mp4"));
        eprintln!("STAGE encoder {name}");
        let encoder = encoder::Encoder::new(&path, crop.width, crop.height, &settings);
        let mut encoder = match encoder {
            Ok(e) => e,
            Err(e) => {
                assert!(
                    !matches!(name, "fixture-silent" | "fixture-aac"),
                    "Baseline encoder failed: {e}"
                );
                println!("UNSUPPORTED {name}: {e}");
                continue;
            }
        };
        let latest = Arc::new(Mutex::new(capture::Latest {
            frame: None,
            error: None,
        }));
        let ended = Arc::new(AtomicBool::new(false));
        eprintln!("STAGE WGC start");
        let control = capture::start(
            screen,
            capture::Flags {
                latest: latest.clone(),
                ended,
                crop,
                width: crop.width,
                height: crop.height,
                interval: Duration::from_millis(25),
            },
            true,
        )
        .unwrap();
        let deadline = Instant::now();
        loop {
            let state = latest.lock().unwrap();
            if state.frame.is_some() {
                break;
            }
            if let Some(error) = &state.error {
                panic!("Capture copy failed: {error}");
            }
            drop(state);
            assert!(
                deadline.elapsed() < Duration::from_secs(8),
                "No WGC frames; thread finished={}",
                control.is_finished()
            );
            thread::sleep(Duration::from_millis(10));
        }
        eprintln!("STAGE audio start");
        let mut audio = audio::Audio::new(&settings, None, None).unwrap();
        let start = Instant::now();
        let mut last_event = 0u64;
        for index in 0..60u64 {
            while start.elapsed().as_secs_f64() < (index as f64 / 30.0) {
                audio.poll(false).unwrap();
                thread::sleep(Duration::from_millis(2));
            }
            let frame = latest.lock().unwrap().frame.clone().unwrap();
            encoder
                .video(&frame, (index * 10_000_000 / 30) as i64, 333_333)
                .unwrap();
            if audio.enabled() {
                let desired = (index + 1) * audio.rate as u64 / 30;
                while audio.frames < desired {
                    let at = audio.frames;
                    let n = (desired - at).min(1024) as usize;
                    let pcm = audio.chunk(n);
                    encoder
                        .audio(
                            &pcm,
                            (at * 10_000_000 / audio.rate as u64) as i64,
                            (n as u64 * 10_000_000 / audio.rate as u64) as i64,
                        )
                        .unwrap();
                }
            }
            last_event = index;
        }
        eprintln!("STAGE finalize");
        control.stop().unwrap();
        encoder.finish().unwrap();
        assert!(fs::metadata(&path).unwrap().len() > 1000);
        println!(
            "RECORDED {} frames={} bytes={}",
            path.display(),
            last_event + 1,
            fs::metadata(&path).unwrap().len()
        );
    }
}

#[test]
#[ignore = "requires Windows native encoders"]
fn quality_mode_smoke() {
    let _apartment = audio::Apartment::new().unwrap();
    let directory = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("release/qa/native-recording");
    fs::create_dir_all(&directory).unwrap();
    let mut settings = Settings::default();
    settings.system_audio = false;
    settings.microphone = false;
    let mut encoder =
        encoder::Encoder::new(&directory.join("quality-mode.mp4"), 320, 240, &settings)
            .expect("Native quality mode unsupported");
    let frame = vec![90; 320 * 240 * 4];
    for i in 0..30 {
        encoder.video(&frame, i * 333_333, 333_333).unwrap();
    }
    encoder.finish().unwrap();
    // Exercise the shipped delivery preset with the exact 50 FPS / 2000 kbps parameters.
    settings.frame_rate = 50;
    settings.rate_control = RateControl::Bitrate;
    settings.bitrate = 2_000_000;
    settings.system_audio = true;
    let mut delivery =
        encoder::Encoder::new(&directory.join("delivery-50fps.mp4"), 320, 240, &settings).unwrap();
    let pcm = vec![0; 882 * 4];
    for index in 0..100 {
        delivery.video(&frame, index * 200_000, 200_000).unwrap();
        delivery.audio(&pcm, index * 200_000, 200_000).unwrap();
    }
    delivery.finish().unwrap();
}

#[test]
#[ignore = "WGC initialization diagnostic on owned fixture"]
fn wgc_initialization_diagnostic() {
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
    use windows_capture::graphics_capture_api::GraphicsCaptureApi;
    eprintln!("DIAG RoInitialize");
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED).unwrap();
    }
    eprintln!("DIAG D3D");
    let (device, _) = windows_capture::d3d11::create_d3d_device().unwrap();
    eprintln!("DIAG WinRT D3D");
    let _device = windows_capture::d3d11::create_direct3d_device(&device).unwrap();
    eprintln!("DIAG fixture");
    let fixture = super::fixture::Fixture::new();
    eprintln!("DIAG support");
    assert!(GraphicsCaptureApi::is_supported().unwrap());
    eprintln!("DIAG guarded capture");
    let latest = Arc::new(Mutex::new(capture::Latest {
        frame: None,
        error: None,
    }));
    let ended = Arc::new(AtomicBool::new(false));
    let control = capture::start(
        &fixture.target,
        capture::Flags {
            latest,
            ended,
            crop: Crop {
                x: 0,
                y: 0,
                width: 640,
                height: 360,
            },
            width: 640,
            height: 360,
            interval: Duration::from_millis(30),
        },
        true,
    )
    .unwrap();
    control.stop().unwrap();
    eprintln!("DIAG finished");
}

#[test]
#[ignore = "writes synthetic video and tone only; no desktop or microphone capture"]
fn synthetic_codec_smoke() {
    let _apartment = audio::Apartment::new().unwrap();
    let directory = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("release/qa/native-recording");
    fs::create_dir_all(&directory).unwrap();
    for (name, format) in [
        ("synthetic-aac", AudioFormat::Aac),
        ("synthetic-mp3", AudioFormat::Mp3),
        ("synthetic-opus", AudioFormat::Opus),
    ] {
        let mut settings = Settings::default();
        settings.audio_format = format;
        settings.rate_control = RateControl::Bitrate;
        settings.bitrate = 2_000_000;
        let path = directory.join(format!("{name}.mp4"));
        let mut encoder = match encoder::Encoder::new(&path, 640, 360, &settings) {
            Ok(e) => e,
            Err(e) => {
                if name == "synthetic-aac" {
                    panic!("AAC baseline failed: {e}");
                }
                println!("UNSUPPORTED {name}: {e}");
                continue;
            }
        };
        let mut frame = vec![0; 640 * 360 * 4];
        for y in 0..360 {
            for x in 0..640 {
                let i = (y * 640 + x) * 4;
                let color = match x / 160 {
                    0 => [0, 0, 255, 255],
                    1 => [0, 255, 0, 255],
                    2 => [255, 0, 0, 255],
                    _ => [255, 255, 255, 255],
                };
                frame[i..i + 4].copy_from_slice(&color);
            }
        }
        for index in 0..60u64 {
            encoder
                .video(&frame, (index * 10_000_000 / 30) as i64, 333_333)
                .unwrap();
            let first = index * 1470;
            let mut tone = Vec::with_capacity(1470 * 4);
            for n in first..first + 1470 {
                let value =
                    ((n as f64 * 440.0 * std::f64::consts::TAU / 44100.0).sin() * 6000.0) as i16;
                for _ in 0..2 {
                    tone.extend_from_slice(&value.to_le_bytes());
                }
            }
            encoder
                .audio(&tone, (first * 10_000_000 / 44100) as i64, 333_333)
                .unwrap();
        }
        encoder.finish().unwrap();
        println!(
            "ENCODED {} bytes={}",
            path.display(),
            fs::metadata(&path).unwrap().len()
        );
    }
    let devices = audio::devices().unwrap();
    println!("AUDIO endpoint count={}", devices.len());
}

#[test]
#[ignore = "native video codec probe; synthetic frames only"]
fn selectable_video_codecs_smoke() {
    let _apartment = audio::Apartment::new().unwrap();
    let directory = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("release/qa/native-recording");
    fs::create_dir_all(&directory).unwrap();
    for video_codec in [
        crate::settings::VideoCodec::H264,
        crate::settings::VideoCodec::H265,
    ] {
        for control in [RateControl::Quality, RateControl::Bitrate] {
            let mut settings = Settings::default();
            settings.video_codec = video_codec.clone();
            settings.rate_control = control.clone();
            settings.bitrate = 1_000_000;
            settings.quality_value = Some(63);
            settings.system_audio = true;
            let path = directory.join(format!(
                "selectable-{}-{control:?}.mp4",
                video_codec.label()
            ));
            match encoder::Encoder::new(&path, 640, 360, &settings) {
                Ok(mut encoder) => {
                    let mut frame = vec![0u8; 640 * 360 * 4];
                    for i in 0..60 {
                        for y in 0..360 {
                            for x in 0..640 {
                                let p = (y * 640 + x) * 4;
                                frame[p] = (x + i) as u8;
                                frame[p + 1] = y as u8;
                                frame[p + 2] = (x / 3 + y / 3) as u8;
                                frame[p + 3] = 255;
                            }
                        }
                        encoder.video(&frame, i as i64 * 333_333, 333_333).unwrap();
                        let mut tone = Vec::with_capacity(1470 * 4);
                        for n in i * 1470..(i + 1) * 1470 {
                            let sample = ((n as f64 * 440.0 * std::f64::consts::TAU / 44100.0)
                                .sin()
                                * 6000.0) as i16;
                            for _ in 0..2 {
                                tone.extend_from_slice(&sample.to_le_bytes());
                            }
                        }
                        encoder.audio(&tone, i as i64 * 333_333, 333_333).unwrap();
                    }
                    encoder.finish().unwrap();
                    println!(
                        "CODEC OK {} {:?} {} bytes={}",
                        video_codec.label(),
                        control,
                        path.display(),
                        fs::metadata(&path).unwrap().len()
                    );
                }
                Err(error) => {
                    println!(
                        "CODEC UNSUPPORTED {} {:?} {}",
                        video_codec.label(),
                        control,
                        error
                    );
                    panic!(
                        "Native codec matrix failed for {} {:?}: {error}",
                        video_codec.label(),
                        control
                    );
                }
            }
        }
    }
    let capabilities = super::codecs::capabilities().unwrap();
    assert_eq!(capabilities.len(), 2);
    for item in capabilities {
        println!(
            "CAPABILITY {} quality={} bitrate={}",
            item.codec.label(),
            item.quality.supported,
            item.bitrate.supported
        );
    }
}

#[test]
#[ignore = "audio bitrate diagnosis using actual recording dimensions; synthetic content only"]
fn actual_hevc_audio_bitrate_matrix() {
    let _apartment = audio::Apartment::new().unwrap();
    let directory = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("release/qa/native-recording");
    fs::create_dir_all(&directory).unwrap();
    let config = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("data/config.json");
    let original: Settings = serde_json::from_slice(&fs::read(config).unwrap()).unwrap();
    println!(
        "AUDIO ENUM {}",
        serde_json::to_string(&super::audio_formats::capabilities().unwrap()).unwrap()
    );
    for bitrate in [64, 96, 128, 160, 192, 256, 320] {
        let mut settings = original.clone();
        settings.video_codec = crate::settings::VideoCodec::H265;
        settings.audio_format = AudioFormat::Aac;
        settings.system_audio = true;
        settings.audio_bitrate = bitrate;
        settings.frame_rate = 40;
        settings.bitrate = 1_200_000;
        let path = directory.join(format!("actual-hevc-aac-{bitrate}.mp4"));
        let validation = super::audio_formats::validate(&settings);
        assert_eq!(
            validation.is_ok(),
            [96, 128, 160, 192].contains(&bitrate),
            "Audio preflight differs from encoder output: {validation:?}"
        );
        match encoder::Encoder::new(&path, 1342, 786, &settings) {
            Ok(mut encoder) => {
                let frame = vec![90; 1342 * 786 * 4];
                let pcm = vec![0; 4410 * 4];
                for i in 0..4 {
                    encoder.video(&frame, i * 250_000, 250_000).unwrap();
                }
                encoder.audio(&pcm, 0, 1_000_000).unwrap();
                encoder.finish().unwrap();
                println!("ACTUAL AAC {bitrate} OK");
            }
            Err(error) => println!("ACTUAL AAC {bitrate} UNSUPPORTED {error}"),
        }
    }
}

#[test]
#[ignore = "synthetic MP4 file-size progress check; no desktop capture"]
fn recording_file_size_smoke() {
    let _apartment = audio::Apartment::new().unwrap();
    let directory = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("release/qa/native-recording");
    fs::create_dir_all(&directory).unwrap();
    let partial = directory.join("size-progress.partial.mp4");
    let final_path = directory.join("size-progress.mp4");
    let mut settings = Settings::default();
    settings.system_audio = false;
    settings.rate_control = RateControl::Bitrate;
    settings.bitrate = 2_000_000;
    let mut encoder = encoder::Encoder::new(&partial, 640, 360, &settings).unwrap();
    let mut frame = vec![0; 640 * 360 * 4];
    let mut last = 0;
    for i in 0..90 {
        for (index, pixel) in frame.chunks_exact_mut(4).enumerate() {
            pixel.copy_from_slice(&[
                (index + i * 3) as u8,
                (index / 640 + i) as u8,
                ((index * 13 + i * 29) % 256) as u8,
                255,
            ]);
        }
        encoder.video(&frame, i as i64 * 333_333, 333_333).unwrap();
        if i % 15 == 0 {
            let size = recording_file_size(&partial).expect("open MP4 metadata should be readable");
            assert!(size >= last);
            last = size;
            println!("LIVE SIZE frame={i} bytes={size}");
        }
    }
    encoder.finish().unwrap();
    assert!(recording_file_size(&partial).unwrap() >= last);
    if final_path.exists() {
        fs::remove_file(&final_path).unwrap();
    }
    fs::rename(&partial, &final_path).unwrap();
    let final_size = recording_file_size(&final_path).unwrap();
    assert!(final_size > 1000);
    println!(
        "FINAL SIZE bytes={final_size} path={}",
        final_path.display()
    );
}
