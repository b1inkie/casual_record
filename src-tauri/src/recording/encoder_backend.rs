//! Verify the encoder actually selected by the negotiated sink-writer pipeline.
//! A hardware-enabled flag is not evidence that a hardware MFT was selected.
use crate::settings::EncoderMode;
use serde::Serialize;
use windows::{
    core::{Error, Interface, Result, GUID, HRESULT},
    Win32::{
        Graphics::Direct3D11::{ID3D11Device, ID3D11Multithread},
        Media::MediaFoundation::*,
        System::Com::{CoTaskMemFree, IPersist},
    },
};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EncoderInfo {
    pub name: String,
    pub hardware: bool,
    pub clsid: Option<String>,
    pub requested: EncoderMode,
    pub fallback_reason: Option<String>,
}

pub struct GpuContext {
    _device: ID3D11Device,
    _manager: IMFDXGIDeviceManager,
}
impl GpuContext {
    pub unsafe fn attach(attributes: &IMFAttributes) -> Result<Self> {
        let (device, _) = windows_capture::d3d11::create_d3d_device()
            .map_err(|e| failure(format!("无法初始化硬件编码所需的 D3D11 设备：{e}")))?;
        let _ = device
            .cast::<ID3D11Multithread>()?
            .SetMultithreadProtected(true);
        let mut token = 0;
        let mut manager = None;
        MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
        let manager = manager.ok_or_else(|| failure("Windows 未返回 DXGI 设备管理器"))?;
        manager.ResetDevice(&device, token)?;
        attributes.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, &manager)?;
        Ok(Self {
            _device: device,
            _manager: manager,
        })
    }
}

pub fn failure(message: impl AsRef<str>) -> Error {
    Error::new(HRESULT(0x80004005u32 as i32), message.as_ref())
}
unsafe fn text(attributes: &IMFAttributes, key: &GUID) -> Option<String> {
    let length = attributes.GetStringLength(key).ok()?;
    if length > 32_768 {
        return None;
    }
    let mut buffer = vec![0; length as usize + 1];
    attributes.GetString(key, &mut buffer, None).ok()?;
    Some(String::from_utf16_lossy(&buffer[..length as usize]))
}
struct Activations {
    items: *mut Option<IMFActivate>,
    count: u32,
}
impl Drop for Activations {
    fn drop(&mut self) {
        if !self.items.is_null() {
            unsafe {
                for index in 0..self.count as usize {
                    std::ptr::drop_in_place(self.items.add(index));
                }
                CoTaskMemFree(Some(self.items.cast()));
            }
        }
    }
}
struct Identity {
    clsid: Option<GUID>,
    name: Option<String>,
    hardware_url: Option<String>,
    hardware: bool,
    activation: IMFActivate,
}
unsafe fn catalog(subtype: GUID) -> Result<Vec<Identity>> {
    let output = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: subtype,
    };
    let mut activations = Activations {
        items: std::ptr::null_mut(),
        count: 0,
    };
    MFTEnumEx(
        MFT_CATEGORY_VIDEO_ENCODER,
        MFT_ENUM_FLAG_ALL,
        None,
        Some(&output),
        &mut activations.items,
        &mut activations.count,
    )?;
    if activations.items.is_null() {
        return Ok(Vec::new());
    }
    let mut identities = Vec::new();
    for index in 0..activations.count as usize {
        let Some(activation) = (*activations.items.add(index)).as_ref() else {
            continue;
        };
        let attributes = activation.cast::<IMFAttributes>()?;
        let url = text(&attributes, &MFT_ENUM_HARDWARE_URL_Attribute);
        identities.push(Identity {
            clsid: attributes.GetGUID(&MFT_TRANSFORM_CLSID_Attribute).ok(),
            name: text(&attributes, &MFT_FRIENDLY_NAME_Attribute),
            hardware: url.is_some(),
            hardware_url: url,
            activation: activation.clone(),
        });
    }
    Ok(identities)
}

pub unsafe fn inspect(
    writer: &IMFSinkWriter,
    stream: u32,
    subtype: GUID,
    requested: EncoderMode,
) -> Result<EncoderInfo> {
    let extended = writer.cast::<IMFSinkWriterEx>()?;
    for index in 0..16 {
        let mut category = GUID::zeroed();
        let mut transform = None;
        if extended
            .GetTransformForStream(stream, index, Some(&mut category), &mut transform)
            .is_err()
        {
            break;
        }
        let Some(transform) = transform else {
            continue;
        };
        if category != MFT_CATEGORY_VIDEO_ENCODER {
            continue;
        }
        let attributes = transform.GetAttributes().ok();
        let clsid = attributes
            .as_ref()
            .and_then(|a| a.GetGUID(&MFT_TRANSFORM_CLSID_Attribute).ok())
            .or_else(|| {
                transform
                    .cast::<IPersist>()
                    .ok()
                    .and_then(|persist| persist.GetClassID().ok())
            });
        let url = attributes
            .as_ref()
            .and_then(|a| text(a, &MFT_ENUM_HARDWARE_URL_Attribute));
        let entries = catalog(subtype)?;
        let mut matching: Vec<_> = entries
            .iter()
            .filter(|entry| {
                if let Some(url) = &url {
                    entry.hardware_url.as_ref() == Some(url)
                } else {
                    clsid.is_some() && entry.clsid == clsid
                }
            })
            .collect();
        let explicit_hardware = url.is_some()
            || attributes
                .as_ref()
                .and_then(|a| a.GetUINT32(&MF_TRANSFORM_FLAGS_Attribute).ok())
                .is_some_and(|flags| flags & MFT_ENUM_FLAG_HARDWARE.0 as u32 != 0);
        // Built-in software MFTs may expose neither a CLSID nor friendly-name attrs.
        // Match their actual COM implementation against enumerated software factories,
        // rather than infer a name from the selected codec or the requested mode.
        if matching.is_empty() && !explicit_hardware {
            for entry in entries.iter().filter(|entry| !entry.hardware) {
                if let Ok(candidate) = entry.activation.ActivateObject::<IMFTransform>() {
                    let same = std::ptr::eq(candidate.vtable(), transform.vtable());
                    drop(candidate);
                    let _ = entry.activation.ShutdownObject();
                    if same {
                        matching.push(entry);
                    }
                }
            }
        }
        let hardware = if explicit_hardware {
            true
        } else if let Some(first) = matching.first().filter(|first| {
            matching
                .iter()
                .all(|entry| entry.hardware == first.hardware)
        }) {
            first.hardware
        } else {
            return Err(failure(
                "无法核实实际视频编码器是否为硬件，已停止而非假报硬件加速",
            ));
        };
        enforce(requested, hardware)?;
        let clsid = clsid.or_else(|| {
            matching
                .first()
                .filter(|first| matching.iter().all(|entry| entry.clsid == first.clsid))
                .and_then(|entry| entry.clsid)
        });
        let name = attributes
            .as_ref()
            .and_then(|a| text(a, &MFT_FRIENDLY_NAME_Attribute))
            .or_else(|| matching.iter().find_map(|entry| entry.name.clone()))
            .or_else(|| clsid.map(|id| format!("Media Foundation {id:?}")))
            .ok_or_else(|| failure("无法识别实际视频编码器"))?;
        return Ok(EncoderInfo {
            name,
            hardware,
            clsid: clsid.map(|id| format!("{id:?}")),
            requested,
            fallback_reason: None,
        });
    }
    Err(failure(
        "无法读取实际视频编码器，未将硬件开关当作硬件加速证明",
    ))
}
fn enforce(requested: EncoderMode, hardware: bool) -> Result<()> {
    match (requested, hardware) {
        (EncoderMode::Hardware, false) => Err(failure(
            "Windows 选择了软件编码器；硬件模式不允许回退，请改用自动或软件",
        )),
        (EncoderMode::Software, true) => {
            Err(failure("Windows 选择了硬件编码器，与指定的软件模式不一致"))
        }
        _ => Ok(()),
    }
}

/// Only Auto may attempt a second backend. A failed strict request is returned as-is.
pub fn select<T>(
    mode: EncoderMode,
    mut create: impl FnMut(EncoderMode) -> Result<T>,
) -> Result<(T, Option<String>)> {
    if mode != EncoderMode::Auto {
        return create(mode).map(|value| (value, None));
    }
    match create(EncoderMode::Hardware) {
        Ok(value) => Ok((value, None)),
        Err(hardware) => create(EncoderMode::Software)
            .map(|value| (value, Some(hardware.to_string())))
            .map_err(|software| {
                Error::new(
                    software.code(),
                    format!("自动编码失败；硬件：{hardware}；软件：{software}"),
                )
            }),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_modes_never_mislabel_or_silently_fallback() {
        assert!(enforce(EncoderMode::Hardware, true).is_ok());
        assert!(enforce(EncoderMode::Hardware, false).is_err());
        assert!(enforce(EncoderMode::Software, false).is_ok());
        assert!(enforce(EncoderMode::Software, true).is_err());
        assert!(enforce(EncoderMode::Auto, true).is_ok());
        assert!(enforce(EncoderMode::Auto, false).is_ok());
    }
    #[test]
    fn automatic_fallback_is_explicit_and_strict_modes_never_retry() {
        for mode in [
            EncoderMode::Auto,
            EncoderMode::Hardware,
            EncoderMode::Software,
        ] {
            let mut calls = Vec::new();
            let result = select(mode, |backend| {
                calls.push(backend);
                if backend == EncoderMode::Hardware {
                    Err(failure("Hardware unavailable"))
                } else {
                    Ok(backend)
                }
            });
            match mode {
                EncoderMode::Auto => {
                    let (backend, reason) = result.unwrap();
                    assert_eq!(backend, EncoderMode::Software);
                    assert!(reason.unwrap().contains("Hardware unavailable"));
                    assert_eq!(calls, vec![EncoderMode::Hardware, EncoderMode::Software]);
                }
                EncoderMode::Hardware => {
                    assert!(result.is_err());
                    assert_eq!(calls, vec![EncoderMode::Hardware]);
                }
                EncoderMode::Software => {
                    assert_eq!(result.unwrap(), (EncoderMode::Software, None));
                    assert_eq!(calls, vec![EncoderMode::Software]);
                }
            }
        }
        let mut calls = Vec::new();
        let (backend, reason) = select(EncoderMode::Auto, |mode| {
            calls.push(mode);
            Ok(mode)
        })
        .unwrap();
        assert_eq!((backend, reason), (EncoderMode::Hardware, None));
        assert_eq!(calls, vec![EncoderMode::Hardware]);
    }
    #[test]
    #[ignore = "synthetic encoder-mode matrix; no screen or microphone capture"]
    fn actual_encoder_backend_matrix() {
        use super::super::{audio, encoder::Encoder};
        use crate::settings::{RateControl, Settings, VideoCodec};
        let _apartment = audio::Apartment::new().unwrap();
        let output = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("release/qa/encoder-modes");
        std::fs::create_dir_all(&output).unwrap();
        let mut report = Vec::new();
        for codec in [VideoCodec::H264, VideoCodec::H265] {
            for mode in [
                EncoderMode::Auto,
                EncoderMode::Hardware,
                EncoderMode::Software,
            ] {
                for strategy in [RateControl::Quality, RateControl::Bitrate] {
                    let mut settings = Settings::default();
                    settings.video_codec = codec.clone();
                    settings.encoder_mode = mode;
                    settings.rate_control = strategy.clone();
                    settings.bitrate = 1_500_000;
                    settings.frame_rate = 40;
                    let name = format!("{codec:?}-{mode:?}-{strategy:?}");
                    let file = output.join(format!("{name}.mp4"));
                    let result = (|| -> Result<EncoderInfo> {
                        let mut encoder = Encoder::new(&file, 1342, 786, &settings)?;
                        let info = encoder.info();
                        enforce(mode, info.hardware)?;
                        let frame = vec![90; 1342 * 786 * 4];
                        for index in 0..40i64 {
                            encoder.video(&frame, index * 250_000, 250_000)?;
                            let first = index * 44100 / 40;
                            let end = (index + 1) * 44100 / 40;
                            let pcm = vec![0; (end - first) as usize * 4];
                            encoder.audio(
                                &pcm,
                                first * 10_000_000 / 44100,
                                (end - first) * 10_000_000 / 44100,
                            )?;
                        }
                        encoder.finish()?;
                        Ok(info)
                    })();
                    match result {
                        Ok(info) => {
                            println!("ENCODER {name}: {} hardware={}", info.name, info.hardware);
                            report.push(serde_json::json!({"case":name,"encoder":info,"path":file,"passed":true}));
                        }
                        Err(error) => {
                            println!("UNSUPPORTED {name}: {error}");
                            report.push(serde_json::json!({"case":name,"error":error.to_string(),"passed":false}));
                            assert!(!(codec == VideoCodec::H264 && mode != EncoderMode::Hardware), "H.264 automatic/software baseline unexpectedly failed: {name}: {error}");
                        }
                    }
                }
            }
        }
        std::fs::write(
            output.join("result.json"),
            serde_json::to_string_pretty(&report).unwrap(),
        )
        .unwrap();
    }
}
