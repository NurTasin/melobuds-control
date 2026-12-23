use std::collections::BTreeMap;

use crate::error::{MeloError, Result};
use crate::model::{EqBand, ModelSpec};

/// Raw protocol frame: `<header> <len> <cmd> <paramLen> <params...>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub cmd: u8,
    pub params: Vec<u8>,
}

impl Frame {
    pub fn new(cmd: u8, params: Vec<u8>) -> Self {
        Self { cmd, params }
    }

    pub fn encode(&self, header: u8) -> Result<Vec<u8>> {
        let param_len = self.params.len();
        let len = param_len
            .checked_add(2)
            .ok_or_else(|| MeloError::InvalidFrame("payload overflow".into()))?;
        if len > u8::MAX as usize || param_len > u8::MAX as usize {
            return Err(MeloError::InvalidFrame(format!(
                "frame too large: {param_len} param bytes"
            )));
        }
        let mut buf = Vec::with_capacity(4 + param_len);
        buf.push(header);
        buf.push(len as u8);
        buf.push(self.cmd);
        buf.push(param_len as u8);
        buf.extend_from_slice(&self.params);
        Ok(buf)
    }

    pub fn decode(bytes: &[u8], expected_header: u8) -> Result<Self> {
        if bytes.len() < 4 {
            return Err(MeloError::InvalidFrame(format!(
                "frame too short ({} bytes)",
                bytes.len()
            )));
        }
        if bytes[0] != expected_header {
            return Err(MeloError::InvalidFrame(format!(
                "unexpected header 0x{:02X} (expected 0x{:02X})",
                bytes[0], expected_header
            )));
        }
        let len = bytes[1] as usize;
        if bytes.len() < 2 + len {
            return Err(MeloError::InvalidFrame(format!(
                "truncated frame: header says {len} bytes after len, got {}",
                bytes.len() - 2
            )));
        }
        let cmd = bytes[2];
        let param_len = bytes[3] as usize;
        if param_len + 2 != len {
            return Err(MeloError::InvalidFrame(format!(
                "length mismatch: len={len} vs param_len+2={}",
                param_len + 2
            )));
        }
        Ok(Self {
            cmd,
            params: bytes[4..4 + param_len].to_vec(),
        })
    }
}

/// Parses a full TLV state snapshot returned by reading characteristic `0x1002`.
/// Format: `<header> <totalLen> (<cmd> <paramLen> <params...>)*`.
pub fn parse_tlv_snapshot(bytes: &[u8], expected_header: u8) -> Result<Vec<Frame>> {
    if bytes.len() < 2 {
        return Err(MeloError::InvalidFrame("TLV snapshot too short".into()));
    }
    if bytes[0] != expected_header {
        return Err(MeloError::InvalidFrame(format!(
            "unexpected snapshot header 0x{:02X}",
            bytes[0]
        )));
    }
    let total_len = bytes[1] as usize;
    let end = (2 + total_len).min(bytes.len());
    let mut i = 2;
    let mut frames = Vec::new();
    while i + 2 <= end {
        let cmd = bytes[i];
        let param_len = bytes[i + 1] as usize;
        let start = i + 2;
        if start + param_len > end {
            return Err(MeloError::InvalidFrame(format!(
                "truncated TLV entry for cmd 0x{cmd:02X}"
            )));
        }
        frames.push(Frame {
            cmd,
            params: bytes[start..start + param_len].to_vec(),
        });
        i = start + param_len;
    }
    Ok(frames)
}

pub fn encode_query(model: &ModelSpec, target_cmd: u8) -> Result<Vec<u8>> {
    Frame::new(model.protocol.query_cmd, vec![target_cmd]).encode(model.protocol.header)
}

pub fn encode_toggle(model: &ModelSpec, key: &str, enabled: bool) -> Result<Vec<u8>> {
    let spec = model
        .features
        .toggles
        .get(key)
        .ok_or_else(|| MeloError::UnknownToggle(key.to_string()))?;
    let val = if enabled { spec.on_value } else { spec.off_value };
    let mut params = Vec::with_capacity(1 + spec.extra_bytes.len());
    params.push(val);
    params.extend_from_slice(&spec.extra_bytes);
    Frame::new(spec.cmd, params).encode(model.protocol.header)
}

pub fn encode_anc(model: &ModelSpec, mode_id: &str, level: Option<u8>) -> Result<Vec<u8>> {
    let cmd = model
        .commands
        .anc
        .ok_or_else(|| MeloError::UnsupportedFeature("anc".into()))?;
    let mode = model
        .find_anc_mode(mode_id)
        .ok_or_else(|| MeloError::UnknownAncMode(mode_id.to_string()))?;
    let lvl = level.unwrap_or(mode.default_level);
    if !mode.levels.contains(&lvl) {
        return Err(MeloError::InvalidAncLevel {
            mode: mode.id.clone(),
            level: lvl,
        });
    }
    Frame::new(cmd, vec![mode.mode, mode.submode, lvl]).encode(model.protocol.header)
}

pub fn encode_rename(model: &ModelSpec, name: &str) -> Result<Vec<u8>> {
    let feat = model
        .features
        .rename
        .as_ref()
        .ok_or_else(|| MeloError::UnsupportedFeature("rename".into()))?;
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(MeloError::EmptyName);
    }
    let bytes = trimmed.as_bytes();
    if bytes.len() > feat.max_bytes {
        return Err(MeloError::NameTooLong {
            len: bytes.len(),
            max: feat.max_bytes,
        });
    }
    Frame::new(feat.cmd, bytes.to_vec()).encode(model.protocol.header)
}

fn push_eq_slot(buf: &mut Vec<u8>, band: EqBand) {
    let gain_raw = (band.gain_db * 100.0).round().clamp(i16::MIN as f32, i16::MAX as f32) as i16;
    let q_raw = (band.q * 100.0).round().clamp(0.0, u16::MAX as f32) as u16;
    buf.extend_from_slice(&band.freq.to_le_bytes());
    buf.extend_from_slice(&gain_raw.to_le_bytes());
    buf.extend_from_slice(&q_raw.to_le_bytes());
    buf.push(band.filter_type);
}

fn encode_eq_slots(model: &ModelSpec, preset_id: u8, bands: &[EqBand]) -> Result<Vec<u8>> {
    let cmd = model
        .commands
        .eq
        .ok_or_else(|| MeloError::UnsupportedFeature("eq".into()))?;
    let eq = model
        .eq
        .as_ref()
        .ok_or_else(|| MeloError::UnsupportedFeature("eq".into()))?;
    if bands.len() > eq.total_slots {
        return Err(MeloError::InvalidFrame(format!(
            "too many EQ bands: {} > {}",
            bands.len(),
            eq.total_slots
        )));
    }
    let mut params = Vec::with_capacity(3 + eq.total_slots * 7);
    params.push(preset_id);
    params.push(0x00);
    params.push(0x00);
    for band in bands {
        push_eq_slot(&mut params, *band);
    }
    for _ in bands.len()..eq.total_slots {
        push_eq_slot(
            &mut params,
            EqBand {
                freq: 0,
                gain_db: 0.0,
                q: 0.0,
                filter_type: 0xFF,
            },
        );
    }
    Frame::new(cmd, params).encode(model.protocol.header)
}

pub fn encode_eq_preset(model: &ModelSpec, key_or_name: &str) -> Result<Vec<u8>> {
    let preset = model
        .find_eq_preset_by_key(key_or_name)
        .ok_or_else(|| MeloError::UnknownEqPreset(key_or_name.to_string()))?;
    encode_eq_slots(model, preset.id, &preset.bands)
}

pub fn encode_custom_eq(
    model: &ModelSpec,
    gains_db: &[f32],
    save: bool,
    base_preset_id: Option<u8>,
) -> Result<Vec<u8>> {
    let eq = model
        .eq
        .as_ref()
        .ok_or_else(|| MeloError::UnsupportedFeature("eq".into()))?;
    if gains_db.len() != eq.custom_frequencies.len() {
        return Err(MeloError::InvalidCustomBandCount {
            expected: eq.custom_frequencies.len(),
            got: gains_db.len(),
        });
    }
    let mut bands = Vec::with_capacity(eq.total_slots);
    for (&freq, &gain) in eq.custom_frequencies.iter().zip(gains_db.iter()) {
        bands.push(EqBand {
            freq,
            gain_db: gain.clamp(eq.custom_gain_min_db, eq.custom_gain_max_db),
            q: eq.custom_q,
            filter_type: eq.custom_filter_type,
        });
    }
    if let Some(base_id) = base_preset_id.or(eq.custom_base_preset_id)
        && let Some(base) = model.find_eq_preset_by_id(base_id)
    {
        // Match the official app's behavior: sort base voicing bands by frequency.
        let mut sorted = base.bands.clone();
        sorted.sort_by_key(|b| b.freq);
        for band in sorted {
            if bands.len() < eq.total_slots {
                bands.push(band);
            }
        }
    }
    let preset_id = if save {
        eq.custom_save_id
    } else {
        eq.custom_preview_id
    };
    encode_eq_slots(model, preset_id, &bands)
}

pub fn decode_name_reply(params: &[u8]) -> String {
    let end = params.iter().position(|&b| b == 0).unwrap_or(params.len());
    String::from_utf8_lossy(&params[..end]).trim().to_string()
}

pub fn decode_battery(bytes: &[u8]) -> Option<BatteryStatus> {
    if bytes.len() < 3 {
        return None;
    }
    Some(BatteryStatus {
        left: bytes[0].min(100),
        right: bytes[1].min(100),
        case: bytes[2].min(100),
    })
}

pub fn decode_firmware(bytes: &[u8]) -> Option<String> {
    if bytes.len() >= 6 {
        Some(format!(
            "{}.{}.{} / {}.{}.{}",
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5]
        ))
    } else if bytes.len() >= 3 {
        Some(format!("{}.{}.{}", bytes[0], bytes[1], bytes[2]))
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BatteryStatus {
    pub left: u8,
    pub right: u8,
    pub case: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AncState {
    pub mode_id: Option<String>,
    pub mode: u8,
    pub submode: u8,
    pub level: u8,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct EqState {
    pub preset_id: u8,
    pub preset_key: Option<String>,
    pub custom_gains_db: Option<Vec<f32>>,
    pub bands: Vec<EqBand>,
}

/// Live decoded state of connected earbuds.
#[derive(Debug, Clone, Default)]
pub struct DeviceState {
    pub model_id: String,
    pub device_name: Option<String>,
    pub chip_id: Option<String>,
    pub firmware: Option<String>,
    pub battery: Option<BatteryStatus>,
    pub anc: Option<AncState>,
    pub eq: Option<EqState>,
    pub toggles: BTreeMap<String, bool>,
    pub keymap: Option<Vec<u8>>,
    pub unknown_tlvs: BTreeMap<u8, Vec<u8>>,
}

impl DeviceState {
    pub fn for_model(model: &ModelSpec) -> Self {
        Self {
            model_id: model.id.clone(),
            ..Default::default()
        }
    }

    pub fn apply_frame(&mut self, model: &ModelSpec, frame: &Frame) {
        if Some(frame.cmd) == model.commands.anc && frame.params.len() >= 3 {
            let mode = frame.params[0];
            let submode = frame.params[1];
            let level = frame.params[2];
            let mode_id = model
                .find_anc_by_bytes(mode, submode)
                .map(|m| m.id.clone());
            self.anc = Some(AncState {
                mode_id,
                mode,
                submode,
                level,
            });
            return;
        }

        if Some(frame.cmd) == model.commands.rename {
            let name = decode_name_reply(&frame.params);
            if !name.is_empty() {
                self.device_name = Some(name);
            }
            return;
        }

        if Some(frame.cmd) == model.commands.chip_id {
            self.chip_id = Some(String::from_utf8_lossy(&frame.params).trim().to_string());
            return;
        }

        if Some(frame.cmd) == model.commands.eq && frame.params.len() >= 3 {
            let preset_id = frame.params[0];
            let mut bands = Vec::new();
            let mut pos = 3;
            while pos + 7 <= frame.params.len() {
                let freq = u16::from_le_bytes([frame.params[pos], frame.params[pos + 1]]);
                let gain_raw = i16::from_le_bytes([frame.params[pos + 2], frame.params[pos + 3]]);
                let q_raw = u16::from_le_bytes([frame.params[pos + 4], frame.params[pos + 5]]);
                let filter_type = frame.params[pos + 6];
                if freq != 0 {
                    bands.push(EqBand {
                        freq,
                        gain_db: gain_raw as f32 / 100.0,
                        q: q_raw as f32 / 100.0,
                        filter_type,
                    });
                }
                pos += 7;
            }
            let preset_key = model.find_eq_preset_by_id(preset_id).map(|p| p.key.clone());
            let custom_gains_db = model.eq.as_ref().and_then(|eq| {
                if preset_id == eq.custom_save_id || preset_id == eq.custom_preview_id {
                    let gains: Vec<f32> = eq
                        .custom_frequencies
                        .iter()
                        .map(|&f| {
                            bands
                                .iter()
                                .find(|b| b.freq == f && b.filter_type == eq.custom_filter_type)
                                .map(|b| b.gain_db)
                                .unwrap_or(0.0)
                        })
                        .collect();
                    Some(gains)
                } else {
                    None
                }
            });
            self.eq = Some(EqState {
                preset_id,
                preset_key,
                custom_gains_db,
                bands,
            });
            return;
        }

        if frame.cmd == 0x08 && frame.params.len() >= 3 {
            // Snapshot TLV 0x08 contains cached battery when live char hasn't reported yet
            if self.battery.is_none() {
                self.battery = decode_battery(&frame.params);
            }
            return;
        }

        if let Some((key, spec)) = model.find_toggle_by_cmd(frame.cmd)
            && let Some(&val) = frame.params.first()
        {
            let enabled = val == spec.on_value;
            self.toggles.insert(key.to_string(), enabled);
            return;
        }

        self.unknown_tlvs.insert(frame.cmd, frame.params.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ModelRegistry;

    fn ht08() -> ModelSpec {
        ModelRegistry::load_default()
            .get("qcy-ht08")
            .expect("built-in qcy-ht08 model")
            .clone()
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02X}")).collect()
    }

    #[test]
    fn encodes_session1_commands_exactly() {
        let m = ht08();
        assert_eq!(hex(&encode_toggle(&m, "wear_detection", false).unwrap()), "FF052C03000101");
        assert_eq!(hex(&encode_toggle(&m, "wear_detection", true).unwrap()), "FF052C03010101");
        assert_eq!(hex(&encode_toggle(&m, "game_mode", true).unwrap()), "FF03090101");
        assert_eq!(hex(&encode_toggle(&m, "game_mode", false).unwrap()), "FF03090102");
        assert_eq!(hex(&encode_toggle(&m, "sleep_mode", true).unwrap()), "FF03100101");
        assert_eq!(hex(&encode_toggle(&m, "sleep_mode", false).unwrap()), "FF03100102");
        assert_eq!(hex(&encode_toggle(&m, "ldac", true).unwrap()), "FF03230101");
        assert_eq!(hex(&encode_toggle(&m, "ldac", false).unwrap()), "FF03230102");
        assert_eq!(hex(&encode_toggle(&m, "dual_device", true).unwrap()), "FF03240101");
        assert_eq!(hex(&encode_toggle(&m, "dual_device", false).unwrap()), "FF03240102");
        assert_eq!(hex(&encode_rename(&m, "QCY-TEST-1").unwrap()), "FF0C180A5143592D544553542D31");
        assert_eq!(hex(&encode_query(&m, 0x18).unwrap()), "FF03FE0118");
    }

    #[test]
    fn encodes_session2_anc_commands_exactly() {
        let m = ht08();
        assert_eq!(hex(&encode_anc(&m, "normal", None).unwrap()), "FF051703020000");
        assert_eq!(hex(&encode_anc(&m, "adaptive", None).unwrap()), "FF051703010500");
        assert_eq!(hex(&encode_anc(&m, "indoor", Some(0)).unwrap()), "FF051703010100");
        assert_eq!(hex(&encode_anc(&m, "indoor", Some(2)).unwrap()), "FF051703010102");
        assert_eq!(hex(&encode_anc(&m, "commuting", Some(1)).unwrap()), "FF051703010201");
        assert_eq!(hex(&encode_anc(&m, "noisy", Some(2)).unwrap()), "FF051703010302");
        assert_eq!(hex(&encode_anc(&m, "anti_wind", None).unwrap()), "FF051703010400");
        assert_eq!(hex(&encode_anc(&m, "transparency", Some(2)).unwrap()), "FF051703030102");
        assert_eq!(hex(&encode_anc(&m, "transparency", Some(5)).unwrap()), "FF051703030105");
    }

    #[test]
    fn encodes_eq_presets_byte_for_byte() {
        let m = ht08();
        let captured = [
            ("normal", "FF91228F0100001E000000460004DC00E0FC640000840338FF960000F00A9001640000E02E2C01500000B414D4FEC80000000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF"),
            ("pop", "FF91228F0200001E000000280004DC00E0FC640000F00A5E01640000E02E2C01500000B414D4FEC800003C00D4FE320000000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF"),
            ("heavy_bass", "FF91228F0300001E000000460004DC00E0FC640000F00A6400640000E02E2003500000B4140CFEC800003C00F4013C0000000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF"),
            ("rock", "FF91228F0400001E000000460004DC0018FC640000F00AC800640000E02E2C01500000B4149CFFC800003C002C013C0000000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF"),
            ("soft", "FF91228F0500001E000000280004DC00E0FC640000F00A6400640000E02E6400500000B414D4FEC800003C0038FF320000000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF"),
            ("classic", "FF91228F0600001E000000460004DC000CFE640000F00A6400640000E02E6400500000B4140CFEC800003C00C8003C0000000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF"),
            ("spatial", "FF91228F0A00001E000000460004DC00E0FC640000840338FF960000F00A9001640000E02E2C01500000B414D4FEC80000000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF"),
        ];
        for (key, expected) in captured {
            let encoded = encode_eq_preset(&m, key).unwrap();
            assert_eq!(hex(&encoded), expected, "preset {key} mismatch");
        }
    }

    #[test]
    fn encodes_custom_eq_captured_frame() {
        let m = ht08();
        let encoded = encode_custom_eq(
            &m,
            &[3.0, -3.0, 2.0, 7.0, -3.0, 5.0, -2.0],
            true,
            Some(0x06),
        )
        .unwrap();
        let expected = "FF91228F810000FA002C016400FFF401D4FE6400FFE803C8006400FFD007BC026400FFA00FD4FE6400FF401FF4016400FF803E38FF6400FF1E0000004600043C00C8003C0000DC000CFE640000F00A6400640000B4140CFEC80000E02E6400500000000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF";
        assert_eq!(hex(&encoded), expected);
    }

    #[test]
    fn decodes_tlv_snapshot() {
        let m = ht08();
        let raw = "FF302C040101010108034C4C0F09010217030105001001001601320401022301002401001F0205001D02080F190457513030";
        let bytes: Vec<u8> = (0..raw.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&raw[i..i + 2], 16).unwrap())
            .collect();
        let frames = parse_tlv_snapshot(&bytes, m.protocol.header).unwrap();
        let mut st = DeviceState::for_model(&m);
        for f in &frames {
            st.apply_frame(&m, f);
        }
        assert_eq!(st.chip_id.as_deref(), Some("WQ00"));
        assert_eq!(st.toggles.get("wear_detection"), Some(&true));
        assert_eq!(st.toggles.get("game_mode"), Some(&false));
        assert_eq!(st.toggles.get("ldac"), Some(&false));
        assert_eq!(st.toggles.get("dual_device"), Some(&false));
        let anc = st.anc.unwrap();
        assert_eq!(anc.mode_id.as_deref(), Some("adaptive"));
        assert_eq!(anc.level, 0);
        assert_eq!(
            st.battery,
            Some(BatteryStatus {
                left: 76,
                right: 76,
                case: 15
            })
        );
    }

    #[test]
    fn decodes_name_reply() {
        let mut p = b"Tasin's Melobuds Pro".to_vec();
        p.resize(32, 0);
        assert_eq!(decode_name_reply(&p), "Tasin's Melobuds Pro");
    }
}
