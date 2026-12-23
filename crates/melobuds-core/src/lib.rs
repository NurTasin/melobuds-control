pub mod ble;
pub mod error;
pub mod model;
pub mod protocol;

pub use ble::{ClientEvent, DiscoveredDevice, EarbudsClient};
pub use error::{MeloError, Result};
pub use model::{
    AncGroup, AncModeSpec, EqBand, EqPresetSpec, EqSpec, ModelRegistry, ModelSpec, ToggleSpec,
};
pub use protocol::{AncState, BatteryStatus, DeviceState, EqState, Frame};
