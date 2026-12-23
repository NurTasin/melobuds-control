use thiserror::Error;

#[derive(Debug, Error)]
pub enum MeloError {
    #[error("failed to load model YAML '{path}': {message}")]
    ModelLoad { path: String, message: String },

    #[error("unknown model '{0}'")]
    UnknownModel(String),

    #[error("unknown ANC mode '{0}'")]
    UnknownAncMode(String),

    #[error("invalid level {level} for ANC mode '{mode}'")]
    InvalidAncLevel { mode: String, level: u8 },

    #[error("unknown toggle feature '{0}'")]
    UnknownToggle(String),

    #[error("unknown EQ preset '{0}'")]
    UnknownEqPreset(String),

    #[error("feature '{0}' is not supported by this model")]
    UnsupportedFeature(String),

    #[error("device name is {len} UTF-8 bytes, max allowed is {max}")]
    NameTooLong { len: usize, max: usize },

    #[error("device name cannot be empty")]
    EmptyName,

    #[error("expected {expected} custom EQ bands, got {got}")]
    InvalidCustomBandCount { expected: usize, got: usize },

    #[error("invalid protocol frame: {0}")]
    InvalidFrame(String),

    #[error("no matching earbuds found during BLE scan")]
    DeviceNotFound,

    #[error("required GATT service {0} not found on device")]
    ServiceNotFound(String),

    #[error("required GATT characteristic {0} not found in service {1}")]
    CharacteristicNotFound(String, String),

    #[error("client is not connected")]
    NotConnected,

    #[error("Bluetooth error: {0}")]
    Ble(#[from] btleplug::Error),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, MeloError>;
