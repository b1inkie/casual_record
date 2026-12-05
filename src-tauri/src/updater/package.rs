//! Read only the release EXE from a bounded, signed portable ZIP. Never extract arbitrary paths.
use super::manifest::MAX_ARTIFACT;
use std::io::{Cursor, Read};

pub fn executable(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut zip =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("便携 ZIP 无效：{e}"))?;
    if !(2..=3).contains(&zip.len()) {
        return Err("便携 ZIP 内容不符合要求。".into());
    }
    let (mut exe, mut readme, mut root) = (None, false, false);
    let mut total = 0u64;
    for index in 0..zip.len() {
        let mut entry = zip
            .by_index(index)
            .map_err(|e| format!("无法读取便携 ZIP：{e}"))?;
        // Compress-Archive emits backslashes on Windows. Normalize only separators;
        // the complete allowlist below rejects traversal, absolute paths and extra files.
        let name = entry.name().replace('\\', "/");
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            return Err("便携 ZIP 不允许符号链接。".into());
        }
        total = total
            .checked_add(entry.size())
            .ok_or("便携 ZIP 解压大小溢出。")?;
        if total > MAX_ARTIFACT + 64 * 1024 {
            return Err("便携 ZIP 解压内容过大。".into());
        }
        match name.as_str() {
            "CasualRecord-portable-x64/" if !root && entry.size() == 0 => {
                root = true;
            }
            "CasualRecord-portable-x64/README.txt" if !readme && entry.size() <= 64 * 1024 => {
                readme = true;
                // Reading to EOF also checks the ZIP CRC, including the README.
                let mut text = Vec::new();
                entry
                    .take(64 * 1024 + 1)
                    .read_to_end(&mut text)
                    .map_err(|e| format!("便携包说明损坏：{e}"))?;
                if text.len() > 64 * 1024 {
                    return Err("便携包说明过大。".into());
                }
            }
            "CasualRecord-portable-x64/CasualRecord.exe"
                if exe.is_none() && (1024..=MAX_ARTIFACT).contains(&entry.size()) =>
            {
                let expected = entry.size();
                let mut output = Vec::new();
                (&mut entry)
                    .take(MAX_ARTIFACT + 1)
                    .read_to_end(&mut output)
                    .map_err(|e| format!("便携包程序损坏：{e}"))?;
                if output.len() as u64 != expected {
                    return Err("便携包程序长度不符。".into());
                }
                exe = Some(output);
            }
            _ => return Err("便携 ZIP 含重复、越界或非发布文件，已拒绝安装。".into()),
        }
    }
    if !readme {
        return Err("便携 ZIP 缺少说明文件。".into());
    }
    exe.ok_or_else(|| "便携 ZIP 缺少主程序。".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in entries {
            writer
                .start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }
    pub(super) fn good_zip() -> Vec<u8> {
        archive(&[
            ("CasualRecord-portable-x64/CasualRecord.exe", &[42; 2048]),
            ("CasualRecord-portable-x64/README.txt", b"readme"),
        ])
    }
    #[test]
    fn accepts_windows_and_standard_separators() {
        assert_eq!(executable(&good_zip()).unwrap(), vec![42; 2048]);
        let bytes = archive(&[
            (r"CasualRecord-portable-x64\CasualRecord.exe", &[42; 2048]),
            (r"CasualRecord-portable-x64\README.txt", b"readme"),
        ]);
        assert_eq!(executable(&bytes).unwrap(), vec![42; 2048]);
    }
    #[test]
    fn rejects_extra_files_paths_missing_program_and_oversized_metadata() {
        for name in [
            "../CasualRecord.exe",
            "/CasualRecord.exe",
            r"C:\CasualRecord.exe",
            "CasualRecord-portable-x64/../evil.exe",
            "CasualRecord-portable-x64/data/config.json",
            "CasualRecord-portable-x64/Recordings/video.mp4",
        ] {
            let bytes = archive(&[
                (name, &[42; 2048]),
                ("CasualRecord-portable-x64/README.txt", b"readme"),
            ]);
            assert!(executable(&bytes).is_err(), "{name}");
        }
        assert!(executable(&archive(&[(
            "CasualRecord-portable-x64/CasualRecord.exe",
            &[42; 2048]
        )]))
        .is_err());
        assert!(executable(&archive(&[
            ("CasualRecord-portable-x64/CasualRecord.exe", &[42; 2048]),
            ("CasualRecord-portable-x64/README.txt", &[0; 65537])
        ]))
        .is_err());
        assert!(executable(b"not a ZIP").is_err());
    }
}
