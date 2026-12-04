//! End-to-end native encoder/lifecycle regression using generated pixels, never the desktop.
use super::*;
struct Events {
    session: Arc<Session>,
    stop_at_segment: u32,
    snapshots: Mutex<Vec<Status>>,
}
impl StateEvents for Events {
    fn state_event(&self, status: Status) {
        if status.segment_index >= self.stop_at_segment {
            self.session.stop.store(true, Ordering::Release);
        }
        self.snapshots.lock().unwrap().push(status);
    }
}
#[test]
#[ignore = "native auto-stop lifecycle with synthetic pixels only; no screen/audio capture"]
fn automatic_duration_and_continuation_use_real_mp4_files() {
    for (action, segments) in [
        (auto_stop::Action::Stop, 1),
        (auto_stop::Action::Restart, 3),
    ] {
        let output = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("release/qa/auto-stop")
            .join(format!(
                "{}-{}",
                segments,
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        let mut settings = Settings::default();
        settings.system_audio = false;
        settings.microphone = false;
        settings.frame_rate = 20;
        settings.auto_stop = auto_stop::Options {
            mode: auto_stop::Mode::Duration,
            seconds: 1,
            action,
            ..Default::default()
        };
        let request = StartRequest {
            settings,
            target_id: "synthetic".into(),
            crop: None,
            output_device: None,
            input_device: None,
        };
        let session = Arc::new(Session {
            stop: AtomicBool::new(false),
            clock: Mutex::new(Clock::default()),
        });
        let manager = Recorder::default();
        manager.inner.lock().unwrap().session = Some(session.clone());
        let events = Events {
            session: session.clone(),
            stop_at_segment: if segments == 1 { u32::MAX } else { segments },
            snapshots: Mutex::new(Vec::new()),
        };
        let target = Target {
            id: "synthetic".into(),
            kind: "screen".into(),
            name: "Generated test pixels".into(),
            width: 320,
            height: 240,
            x: 0,
            y: 0,
        };
        run(
            &manager,
            &events,
            &session,
            request,
            &target,
            Crop {
                x: 0,
                y: 0,
                width: 320,
                height: 240,
            },
            &output,
            true,
        )
        .unwrap();
        let files = fs::read_dir(&output)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect::<Vec<_>>();
        assert_eq!(files.len(), segments as usize);
        assert!(files
            .iter()
            .all(|p| p.extension().is_some_and(|e| e == "mp4")
                && !p.to_string_lossy().contains("partial")
                && fs::metadata(p).unwrap().len() > 100));
        let statuses = events.snapshots.lock().unwrap();
        assert!(statuses.iter().any(|s| s
            .stop_reason
            .as_deref()
            .is_some_and(|r| r.contains("最长录制时长"))));
        assert_eq!(statuses.last().unwrap().segment_index, segments);
        assert!(session.clock.lock().unwrap().stopped.is_some());
        assert!(session.clock.lock().unwrap().elapsed() < Duration::from_secs(4));
        println!("AUTO_STOP_FILES {}", output.display());
    }
}
