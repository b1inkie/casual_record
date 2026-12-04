//! Canonical shortcut grammar shared by settings validation and RegisterHotKey.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Binding {
    pub modifiers: u32,
    pub key: u32,
}

pub(crate) fn parse(value: &str) -> Result<Binding, String> {
    let invalid =
        || "快捷键格式无效，请使用 Ctrl / Alt / Shift 加字母、数字、功能键或导航键。".to_string();
    let parts: Vec<_> = value.split('+').collect();
    let (key, mods) = parts.split_last().ok_or_else(invalid)?;
    let mut modifiers = 0u32;
    let mut canonical = Vec::new();
    for (name, flag) in [("Ctrl", 2), ("Alt", 1), ("Shift", 4)] {
        if mods.contains(&name) {
            modifiers |= flag;
            canonical.push(name);
        }
    }
    if canonical.as_slice() != mods {
        return Err(invalid());
    }
    let vk = if key.len() == 1
        && key
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    {
        key.as_bytes()[0] as u32
    } else if let Some(number) = key.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()) {
        if !(1..=24).contains(&number) || *key != format!("F{number}") {
            return Err(invalid());
        }
        0x70 + number - 1
    } else {
        match *key {
            "Space" => 0x20,
            "Left" => 0x25,
            "Up" => 0x26,
            "Right" => 0x27,
            "Down" => 0x28,
            "Home" => 0x24,
            "End" => 0x23,
            "PageUp" => 0x21,
            "PageDown" => 0x22,
            "Insert" => 0x2d,
            "Delete" => 0x2e,
            _ => return Err(invalid()),
        }
    };
    if modifiers == 0 && !(0x70..=0x87).contains(&vk) {
        return Err("字母、数字及导航键需搭配 Ctrl、Alt 或 Shift，避免影响正常输入。".into());
    }
    if value == "F12" || value == "Alt+F4" || value == "Ctrl+Alt+Delete" {
        return Err("此快捷键由系统保留，请更换组合。".into());
    }
    Ok(Binding { modifiers, key: vk })
}

pub(crate) fn validate_pair(record: &str, pause: &str) -> Result<(), String> {
    let record = parse(record)?;
    let pause = parse(pause)?;
    if record == pause {
        return Err("录制/停止与暂停/继续不能使用相同快捷键。".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_defaults_and_custom_keys() {
        for key in [
            "F9",
            "F10",
            "Shift+F12",
            "Ctrl+Alt+R",
            "Ctrl+Shift+5",
            "Alt+Home",
            "F24",
        ] {
            assert!(parse(key).is_ok(), "{key}");
        }
        assert_eq!(
            parse("Ctrl+Alt+R").unwrap(),
            Binding {
                modifiers: 3,
                key: 82
            }
        );
    }
    #[test]
    fn rejects_unsafe_and_noncanonical_combinations() {
        for key in [
            "",
            "R",
            "Space",
            "Win+R",
            "Ctrl+Ctrl+R",
            "Shift+Ctrl+R",
            "F0",
            "F25",
            "F01",
            "Ctrl+r",
            "Ctrl+",
            "F12",
            "Alt+F4",
            "Ctrl+Alt+Delete",
        ] {
            assert!(parse(key).is_err(), "{key}");
        }
    }
    #[test]
    fn duplicate_actions_are_rejected() {
        assert!(validate_pair("F9", "F9").is_err());
        assert!(validate_pair("F9", "Shift+F12").is_ok());
        assert!(validate_pair("F9", "F10").is_ok());
    }
}
