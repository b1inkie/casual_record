use crate::hotkey;
use std::{
    sync::{mpsc, Arc, Mutex},
    thread,
    time::Duration,
};
use tauri::{Emitter, Manager};
use windows::Win32::UI::{
    Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_NOREPEAT},
    WindowsAndMessaging::{PeekMessageW, MSG, PM_REMOVE, WM_HOTKEY},
};
type Shortcuts = [Option<String>; 2];
struct Request {
    shortcuts: Shortcuts,
    result: mpsc::SyncSender<Result<(), String>>,
}
#[derive(Default)]
pub struct Hotkeys {
    sender: Mutex<Option<mpsc::Sender<Request>>>,
}
impl Hotkeys {
    pub fn configure(&self, record: Option<String>, pause: Option<String>) -> Result<(), String> {
        for shortcut in [&record, &pause].into_iter().flatten() {
            hotkey::parse(shortcut)?;
        }
        if let (Some(a), Some(b)) = (&record, &pause) {
            hotkey::validate_pair(a, b)?;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        self.sender
            .lock()
            .unwrap()
            .as_ref()
            .ok_or("热键线程尚未就绪。")?
            .send(Request {
                shortcuts: [record, pause],
                result: tx,
            })
            .map_err(|_| "热键线程已退出。")?;
        rx.recv_timeout(Duration::from_secs(3))
            .map_err(|_| "热键设置超时。")?
    }
}
trait Registry {
    fn register(&mut self, id: usize, shortcut: &str) -> Result<(), String>;
    fn unregister(&mut self, id: usize);
}
struct Native;
impl Registry for Native {
    fn register(&mut self, id: usize, shortcut: &str) -> Result<(), String> {
        let binding = hotkey::parse(shortcut)?;
        unsafe {
            RegisterHotKey(
                None,
                id as i32 + 1,
                HOT_KEY_MODIFIERS(binding.modifiers) | MOD_NOREPEAT,
                binding.key,
            )
        }
        .map_err(|_| format!("{shortcut} 已被其他程序占用或由系统保留，请更换组合。"))
    }
    fn unregister(&mut self, id: usize) {
        unsafe {
            let _ = UnregisterHotKey(None, id as i32 + 1);
        }
    }
}
// Apply both bindings as one transaction, including swaps. A failed replacement
// restores the previously active shortcuts rather than silently disabling them.
fn reconfigure(
    registry: &mut impl Registry,
    current: &mut Shortcuts,
    next: Shortcuts,
) -> Result<(), String> {
    if *current == next {
        return Ok(());
    }
    let previous = current.clone();
    for id in 0..2 {
        if current[id].take().is_some() {
            registry.unregister(id);
        }
    }
    for id in 0..2 {
        if let Some(shortcut) = &next[id] {
            if let Err(error) = registry.register(id, shortcut) {
                for registered in 0..id {
                    if current[registered].take().is_some() {
                        registry.unregister(registered);
                    }
                }
                let mut restore_errors = Vec::new();
                for old in 0..2 {
                    if let Some(shortcut) = &previous[old] {
                        match registry.register(old, shortcut) {
                            Ok(()) => current[old] = Some(shortcut.clone()),
                            Err(e) => restore_errors.push(e),
                        }
                    }
                }
                return Err(if restore_errors.is_empty() {
                    error
                } else {
                    format!(
                        "{error} 恢复原快捷键也失败：{}，请使用界面按钮。",
                        restore_errors.join("；")
                    )
                });
            }
            current[id] = Some(shortcut.clone());
        }
    }
    Ok(())
}
pub fn install(app: tauri::AppHandle, hotkeys: Arc<Hotkeys>) {
    let (tx, rx) = mpsc::channel::<Request>();
    *hotkeys.sender.lock().unwrap() = Some(tx);
    thread::spawn(move || unsafe {
        let mut current: Shortcuts = [None, None];
        let mut registry = Native;
        loop {
            match rx.recv_timeout(Duration::from_millis(20)) {
                Ok(request) => {
                    let changed = current != request.shortcuts;
                    if changed {
                        let mut stale = MSG::default();
                        while PeekMessageW(&mut stale, None, WM_HOTKEY, WM_HOTKEY, PM_REMOVE)
                            .as_bool()
                        {}
                    }
                    let _ = request.result.send(reconfigure(
                        &mut registry,
                        &mut current,
                        request.shortcuts,
                    ));
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message != WM_HOTKEY {
                    continue;
                }
                let recorder = app.state::<super::Recorder>();
                match msg.wParam.0 {
                    1 if current[0].is_some() => {
                        if recorder.active() {
                            recorder.stop(&app);
                        } else {
                            let _ = app.emit("recorder-start-request", ());
                        }
                    }
                    2 if current[1].is_some() => {
                        let _ = recorder.pause(&app);
                    }
                    _ => {}
                }
            }
        }
        registry.unregister(0);
        registry.unregister(1);
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Fake {
        active: Shortcuts,
        blocked: Option<String>,
        calls: usize,
    }
    impl Registry for Fake {
        fn register(&mut self, id: usize, key: &str) -> Result<(), String> {
            self.calls += 1;
            if self.blocked.as_deref() == Some(key)
                || self.active.iter().flatten().any(|k| k == key)
            {
                return Err("occupied".into());
            }
            self.active[id] = Some(key.into());
            Ok(())
        }
        fn unregister(&mut self, id: usize) {
            self.active[id] = None;
        }
    }
    #[test]
    fn swaps_and_disables_shortcuts() {
        let mut fake = Fake::default();
        let mut state = [None, None];
        let keys = [Some("F9".into()), Some("F10".into())];
        reconfigure(&mut fake, &mut state, keys.clone()).unwrap();
        reconfigure(&mut fake, &mut state, [keys[1].clone(), keys[0].clone()]).unwrap();
        assert_eq!(state, fake.active);
        reconfigure(&mut fake, &mut state, [None, None]).unwrap();
        assert_eq!(fake.active, [None, None]);
    }
    #[test]
    fn failed_change_restores_both_original_bindings() {
        let mut fake = Fake::default();
        let mut state = [None, None];
        let original = [Some("F9".into()), Some("F10".into())];
        reconfigure(&mut fake, &mut state, original.clone()).unwrap();
        fake.blocked = Some("Ctrl+P".into());
        assert!(reconfigure(
            &mut fake,
            &mut state,
            [Some("Ctrl+R".into()), Some("Ctrl+P".into())]
        )
        .is_err());
        assert_eq!(state, original);
        assert_eq!(fake.active, original);
        let count = fake.calls;
        reconfigure(&mut fake, &mut state, original).unwrap();
        assert_eq!(fake.calls, count);
    }
}
