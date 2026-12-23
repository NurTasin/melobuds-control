use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{MeloError, Result};

const BUILTIN_HT08_YAML: &str = include_str!("../../../models/qcy-ht08.yaml");

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ModelSpec {
    pub id: String,
    pub name: String,
    pub vendor: String,
    #[serde(default)]
    pub model_code: String,
    #[serde(default)]
    pub chip_id: Option<String>,
    #[serde(rename = "match")]
    pub matcher: MatchSpec,
    pub gatt: GattSpec,
    pub protocol: ProtocolSpec,
    pub commands: CommandsSpec,
    pub features: FeaturesSpec,
    #[serde(default)]
    pub anc_modes: Vec<AncModeSpec>,
    #[serde(default)]
    pub eq: Option<EqSpec>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct MatchSpec {
    #[serde(default)]
    pub manufacturer_ids: Vec<u16>,
    #[serde(default)]
    pub name_prefixes: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct GattSpec {
    pub service: Uuid,
    pub tx: Uuid,
    pub rx: Uuid,
    #[serde(default)]
    pub battery: Option<Uuid>,
    #[serde(default)]
    pub firmware: Option<Uuid>,
    #[serde(default)]
    pub keymap: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ProtocolSpec {
    pub header: u8,
    pub query_cmd: u8,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CommandsSpec {
    #[serde(default)]
    pub anc: Option<u8>,
    #[serde(default)]
    pub eq: Option<u8>,
    #[serde(default)]
    pub rename: Option<u8>,
    #[serde(default)]
    pub chip_id: Option<u8>,
    #[serde(default)]
    pub battery_poll_cmd: Option<u8>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct FeaturesSpec {
    #[serde(default)]
    pub rename: Option<RenameFeatureSpec>,
    #[serde(default)]
    pub find_headset: Option<FindHeadsetSpec>,
    #[serde(default)]
    pub toggles: IndexMap<String, ToggleSpec>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RenameFeatureSpec {
    pub cmd: u8,
    pub max_bytes: usize,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct FindHeadsetSpec {
    pub mode: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ToggleSpec {
    pub label: String,
    #[serde(default)]
    pub description: String,
    pub cmd: u8,
    pub on_value: u8,
    pub off_value: u8,
    #[serde(default)]
    pub extra_bytes: Vec<u8>,
    #[serde(default)]
    pub reboots: bool,
    #[serde(default)]
    pub exclusive_with: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AncGroup {
    Off,
    Anc,
    Transparency,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AncModeSpec {
    pub id: String,
    pub label: String,
    pub group: AncGroup,
    pub mode: u8,
    pub submode: u8,
    pub levels: Vec<u8>,
    #[serde(default)]
    pub default_level: u8,
    #[serde(default)]
    pub level_labels: Vec<String>,
}

impl AncModeSpec {
    pub fn level_label(&self, level: u8) -> String {
        if let Some(pos) = self.levels.iter().position(|&l| l == level)
            && let Some(lbl) = self.level_labels.get(pos)
        {
            return lbl.clone();
        }
        level.to_string()
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct EqSpec {
    pub total_slots: usize,
    pub custom_preview_id: u8,
    pub custom_save_id: u8,
    pub custom_frequencies: Vec<u16>,
    pub custom_gain_min_db: f32,
    pub custom_gain_max_db: f32,
    #[serde(default = "default_custom_q")]
    pub custom_q: f32,
    #[serde(default = "default_custom_filter_type")]
    pub custom_filter_type: u8,
    #[serde(default)]
    pub custom_base_preset_id: Option<u8>,
    #[serde(default)]
    pub presets: Vec<EqPresetSpec>,
}

fn default_custom_q() -> f32 {
    1.0
}

fn default_custom_filter_type() -> u8 {
    0xFF
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct EqPresetSpec {
    pub id: u8,
    pub key: String,
    pub name: String,
    #[serde(default)]
    pub spatial: bool,
    pub bands: Vec<EqBand>,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct EqBand {
    pub freq: u16,
    pub gain_db: f32,
    pub q: f32,
    pub filter_type: u8,
}

impl ModelSpec {
    pub fn from_yaml_str(yaml: &str, source: &str) -> Result<Self> {
        serde_yaml_ng::from_str(yaml).map_err(|e| MeloError::ModelLoad {
            path: source.to_string(),
            message: e.to_string(),
        })
    }

    pub fn from_file(path: &Path) -> Result<Self> {
        let content = std::fs::read_to_string(path)?;
        Self::from_yaml_str(&content, &path.display().to_string())
    }

    pub fn matches_advertisement(
        &self,
        local_name: Option<&str>,
        manufacturer_ids: impl Iterator<Item = u16>,
        services: &[Uuid],
    ) -> bool {
        if services.contains(&self.gatt.service) {
            return true;
        }
        let mfg: Vec<u16> = manufacturer_ids.collect();
        if mfg.iter().any(|id| self.matcher.manufacturer_ids.contains(id)) {
            return true;
        }
        if let Some(name) = local_name {
            let lower = name.to_lowercase();
            if self
                .matcher
                .name_prefixes
                .iter()
                .any(|prefix| lower.starts_with(&prefix.to_lowercase()))
            {
                return true;
            }
        }
        false
    }

    pub fn find_anc_mode(&self, id: &str) -> Option<&AncModeSpec> {
        self.anc_modes.iter().find(|m| m.id.eq_ignore_ascii_case(id))
    }

    pub fn find_anc_by_bytes(&self, mode: u8, submode: u8) -> Option<&AncModeSpec> {
        self.anc_modes
            .iter()
            .find(|m| m.mode == mode && m.submode == submode)
    }

    pub fn find_eq_preset_by_key(&self, key: &str) -> Option<&EqPresetSpec> {
        self.eq
            .as_ref()?
            .presets
            .iter()
            .find(|p| p.key.eq_ignore_ascii_case(key) || p.name.eq_ignore_ascii_case(key))
    }

    pub fn find_eq_preset_by_id(&self, id: u8) -> Option<&EqPresetSpec> {
        self.eq.as_ref()?.presets.iter().find(|p| p.id == id)
    }

    pub fn find_toggle_by_cmd(&self, cmd: u8) -> Option<(&str, &ToggleSpec)> {
        self.features
            .toggles
            .iter()
            .find(|(_, spec)| spec.cmd == cmd)
            .map(|(k, v)| (k.as_str(), v))
    }
}

/// Registry of built-in and disk-loaded `<model>.yaml` definitions.
#[derive(Debug, Clone)]
pub struct ModelRegistry {
    models: BTreeMap<String, ModelSpec>,
    sources: BTreeMap<String, String>,
}

impl Default for ModelRegistry {
    fn default() -> Self {
        Self::load_default()
    }
}

impl ModelRegistry {
    pub fn empty() -> Self {
        Self {
            models: BTreeMap::new(),
            sources: BTreeMap::new(),
        }
    }

    /// Loads built-in models, then overlays `./models/*.yaml` and `<config_dir>/melobuds/models/*.yaml`.
    pub fn load_default() -> Self {
        let mut reg = Self::empty();
        if let Ok(ht08) = ModelSpec::from_yaml_str(BUILTIN_HT08_YAML, "builtin:qcy-ht08.yaml") {
            reg.insert(ht08, "built-in".to_string());
        }

        for dir in Self::search_dirs() {
            let _ = reg.load_dir(&dir);
        }
        reg
    }

    pub fn search_dirs() -> Vec<PathBuf> {
        let mut dirs_list = Vec::new();
        dirs_list.push(PathBuf::from("models"));
        if let Some(cfg) = dirs::config_dir() {
            dirs_list.push(cfg.join("melobuds").join("models"));
        }
        dirs_list
    }

    pub fn insert(&mut self, spec: ModelSpec, source: String) {
        self.sources.insert(spec.id.clone(), source);
        self.models.insert(spec.id.clone(), spec);
    }

    pub fn load_dir(&mut self, dir: &Path) -> Result<usize> {
        if !dir.is_dir() {
            return Ok(0);
        }
        let mut count = 0;
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let is_yaml = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("yaml") || e.eq_ignore_ascii_case("yml"));
            if !is_yaml {
                continue;
            }
            let spec = ModelSpec::from_file(&path)?;
            self.insert(spec, path.display().to_string());
            count += 1;
        }
        Ok(count)
    }

    pub fn get(&self, id: &str) -> Option<&ModelSpec> {
        self.models.get(id)
    }

    pub fn source(&self, id: &str) -> Option<&str> {
        self.sources.get(id).map(String::as_str)
    }

    pub fn all(&self) -> impl Iterator<Item = &ModelSpec> {
        self.models.values()
    }

    pub fn find_by_chip_id(&self, chip_id: &str) -> Option<&ModelSpec> {
        self.models
            .values()
            .find(|m| m.chip_id.as_deref().is_some_and(|c| c.eq_ignore_ascii_case(chip_id)))
    }

    pub fn default_model(&self) -> Option<&ModelSpec> {
        self.models.get("qcy-ht08").or_else(|| self.models.values().next())
    }
}
