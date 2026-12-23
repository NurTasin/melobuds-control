use std::sync::Arc;
use std::time::Duration;

use btleplug::api::{
    Central, Characteristic, Manager as _, Peripheral as _, ScanFilter, WriteType,
};
use btleplug::platform::{Adapter, Manager, Peripheral};
use futures::StreamExt;
use tokio::sync::{Mutex, broadcast};
use uuid::Uuid;

use crate::error::{MeloError, Result};
use crate::model::{ModelRegistry, ModelSpec};
use crate::protocol::{
    DeviceState, Frame, decode_battery, decode_firmware, encode_anc, encode_custom_eq,
    encode_eq_preset, encode_query, encode_rename, encode_toggle, parse_tlv_snapshot,
};

#[derive(Debug, Clone)]
pub struct DiscoveredDevice {
    pub id: String,
    pub address: String,
    pub name: Option<String>,
    pub rssi: Option<i16>,
    pub model_id: String,
}

#[derive(Debug, Clone)]
pub enum ClientEvent {
    StateUpdated(DeviceState),
    RawFrame(Frame),
    Disconnected,
}

struct GattChars {
    tx: Characteristic,
    rx: Characteristic,
    battery: Option<Characteristic>,
    firmware: Option<Characteristic>,
    keymap: Option<Characteristic>,
}

/// Cross-platform BLE client for QCY earbuds powered by `btleplug`.
pub struct EarbudsClient {
    model: ModelSpec,
    peripheral: Peripheral,
    chars: GattChars,
    state: Arc<Mutex<DeviceState>>,
    events: broadcast::Sender<ClientEvent>,
    notif_task: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

impl std::fmt::Debug for EarbudsClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EarbudsClient")
            .field("model_id", &self.model.id)
            .field("address", &self.peripheral.address().to_string())
            .finish()
    }
}

impl EarbudsClient {
    /// Scans for matching earbuds and returns candidates along with their matched model ID.
    pub async fn scan(registry: &ModelRegistry, timeout: Duration) -> Result<Vec<DiscoveredDevice>> {
        let adapter = get_adapter().await?;
        let mut results = Vec::new();
        let mut seen = std::collections::HashSet::new();

        // Check already-known peripherals first (often includes paired/connected earbuds on BlueZ).
        if let Ok(peripherals) = adapter.peripherals().await {
            for p in peripherals {
                if let Some(d) = match_peripheral(&p, registry).await
                    && seen.insert(d.id.clone())
                {
                    results.push(d);
                }
            }
        }

        adapter.start_scan(ScanFilter::default()).await?;
        tokio::time::sleep(timeout).await;
        let _ = adapter.stop_scan().await;

        for p in adapter.peripherals().await? {
            if let Some(d) = match_peripheral(&p, registry).await
                && seen.insert(d.id.clone())
            {
                results.push(d);
            }
        }

        Ok(results)
    }

    /// Scans for and connects to the first matching device (optionally restricted to `model_id`).
    pub async fn scan_and_connect(
        registry: &ModelRegistry,
        model_id: Option<&str>,
        timeout: Duration,
    ) -> Result<Self> {
        let adapter = get_adapter().await?;

        // First try already-known peripherals to make reconnects near-instant.
        if let Some(client) = try_connect_from_list(&adapter, registry, model_id).await? {
            return Ok(client);
        }

        adapter.start_scan(ScanFilter::default()).await?;
        let deadline = tokio::time::Instant::now() + timeout;
        let result = loop {
            if let Some(client) = try_connect_from_list(&adapter, registry, model_id).await? {
                break Ok(client);
            }
            if tokio::time::Instant::now() >= deadline {
                break Err(MeloError::DeviceNotFound);
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        };
        let _ = adapter.stop_scan().await;
        result
    }

    /// Connects directly to a peripheral by its `btleplug` ID or Bluetooth address.
    pub async fn connect_peripheral(peripheral: Peripheral, model: ModelSpec) -> Result<Self> {
        if !peripheral.is_connected().await? {
            peripheral.connect().await?;
        }
        peripheral.discover_services().await?;

        let chars = resolve_gatt_chars(&peripheral, &model)?;
        peripheral.subscribe(&chars.rx).await?;
        if let Some(ref bat) = chars.battery {
            let _ = peripheral.subscribe(bat).await;
        }

        let (events, _) = broadcast::channel(64);
        let state = Arc::new(Mutex::new(DeviceState::for_model(&model)));

        let client = Self {
            model,
            peripheral,
            chars,
            state,
            events,
            notif_task: Mutex::new(None),
        };
        client.spawn_notification_listener().await?;
        client.refresh_state().await?;
        Ok(client)
    }

    pub fn model(&self) -> &ModelSpec {
        &self.model
    }

    pub fn subscribe(&self) -> broadcast::Receiver<ClientEvent> {
        self.events.subscribe()
    }

    pub async fn state(&self) -> DeviceState {
        self.state.lock().await.clone()
    }

    pub fn address(&self) -> String {
        self.peripheral.address().to_string()
    }

    async fn spawn_notification_listener(&self) -> Result<()> {
        let mut stream = self.peripheral.notifications().await?;
        let rx_uuid = self.chars.rx.uuid;
        let bat_uuid = self.chars.battery.as_ref().map(|c| c.uuid);
        let model = self.model.clone();
        let state = Arc::clone(&self.state);
        let events = self.events.clone();

        let handle = tokio::spawn(async move {
            while let Some(notif) = stream.next().await {
                if notif.uuid == rx_uuid {
                    if let Ok(frame) = Frame::decode(&notif.value, model.protocol.header) {
                        let _ = events.send(ClientEvent::RawFrame(frame.clone()));
                        let snapshot = {
                            let mut st = state.lock().await;
                            st.apply_frame(&model, &frame);
                            st.clone()
                        };
                        let _ = events.send(ClientEvent::StateUpdated(snapshot));
                    }
                } else if Some(notif.uuid) == bat_uuid
                    && let Some(bat) = decode_battery(&notif.value)
                {
                    let snapshot = {
                        let mut st = state.lock().await;
                        st.battery = Some(bat);
                        st.clone()
                    };
                    let _ = events.send(ClientEvent::StateUpdated(snapshot));
                }
            }
            let _ = events.send(ClientEvent::Disconnected);
        });

        *self.notif_task.lock().await = Some(handle);
        Ok(())
    }

    /// Reads initial characteristics and queries all known state commands.
    pub async fn refresh_state(&self) -> Result<DeviceState> {
        // 1. Live battery characteristic
        if let Some(ref bat_char) = self.chars.battery
            && let Ok(bytes) = self.peripheral.read(bat_char).await
            && let Some(bat) = decode_battery(&bytes)
        {
            self.state.lock().await.battery = Some(bat);
        }

        // 2. Firmware version
        if let Some(ref fw_char) = self.chars.firmware
            && let Ok(bytes) = self.peripheral.read(fw_char).await
            && let Some(fw) = decode_firmware(&bytes)
        {
            self.state.lock().await.firmware = Some(fw);
        }

        // 3. Keymap
        if let Some(ref km_char) = self.chars.keymap
            && let Ok(bytes) = self.peripheral.read(km_char).await
        {
            self.state.lock().await.keymap = Some(bytes);
        }

        // 4. Full TLV state snapshot from 0x1002
        if let Ok(bytes) = self.peripheral.read(&self.chars.rx).await
            && let Ok(frames) = parse_tlv_snapshot(&bytes, self.model.protocol.header)
        {
            let mut st = self.state.lock().await;
            for f in &frames {
                st.apply_frame(&self.model, f);
            }
        }

        // 5. Query individual commands that aren't always in snapshot (name, eq, chip_id)
        let mut queries = Vec::new();
        if let Some(c) = self.model.commands.rename {
            queries.push(c);
        }
        if let Some(c) = self.model.commands.eq {
            queries.push(c);
        }
        if let Some(c) = self.model.commands.anc {
            queries.push(c);
        }
        if let Some(c) = self.model.commands.chip_id {
            queries.push(c);
        }
        for spec in self.model.features.toggles.values() {
            if !queries.contains(&spec.cmd) {
                queries.push(spec.cmd);
            }
        }

        for cmd in queries {
            let pkt = encode_query(&self.model, cmd)?;
            self.write_raw(&pkt).await?;
            tokio::time::sleep(Duration::from_millis(35)).await;
        }

        // Give the earbuds a brief window to reply with notifications.
        tokio::time::sleep(Duration::from_millis(350)).await;

        let snapshot = self.state.lock().await.clone();
        let _ = self.events.send(ClientEvent::StateUpdated(snapshot.clone()));
        Ok(snapshot)
    }

    pub async fn write_raw(&self, data: &[u8]) -> Result<()> {
        self.peripheral
            .write(&self.chars.tx, data, WriteType::WithoutResponse)
            .await?;
        Ok(())
    }

    pub async fn query_name(&self) -> Result<Option<String>> {
        let cmd = self
            .model
            .commands
            .rename
            .ok_or_else(|| MeloError::UnsupportedFeature("rename".into()))?;
        self.write_raw(&encode_query(&self.model, cmd)?).await?;
        tokio::time::sleep(Duration::from_millis(250)).await;
        Ok(self.state.lock().await.device_name.clone())
    }

    pub async fn set_anc(&self, mode_id: &str, level: Option<u8>) -> Result<()> {
        let pkt = encode_anc(&self.model, mode_id, level)?;
        self.write_raw(&pkt).await?;
        // Optimistically update local state; earbuds also echo back via Notify.
        if let Some(mode) = self.model.find_anc_mode(mode_id) {
            let lvl = level.unwrap_or(mode.default_level);
            let mut st = self.state.lock().await;
            st.anc = Some(crate::protocol::AncState {
                mode_id: Some(mode.id.clone()),
                mode: mode.mode,
                submode: mode.submode,
                level: lvl,
            });
            let _ = self.events.send(ClientEvent::StateUpdated(st.clone()));
        }
        Ok(())
    }

    /// Sets a toggle feature; returns `true` if this feature causes the earbuds to reboot.
    pub async fn set_toggle(&self, key: &str, enabled: bool) -> Result<bool> {
        let spec = self
            .model
            .features
            .toggles
            .get(key)
            .ok_or_else(|| MeloError::UnknownToggle(key.to_string()))?
            .clone();
        let pkt = encode_toggle(&self.model, key, enabled)?;
        self.write_raw(&pkt).await?;

        let mut st = self.state.lock().await;
        st.toggles.insert(key.to_string(), enabled);
        if enabled {
            for other in &spec.exclusive_with {
                st.toggles.insert(other.clone(), false);
            }
        }
        let _ = self.events.send(ClientEvent::StateUpdated(st.clone()));
        Ok(spec.reboots)
    }

    pub async fn set_eq_preset(&self, key_or_name: &str) -> Result<()> {
        let pkt = encode_eq_preset(&self.model, key_or_name)?;
        self.write_raw(&pkt).await?;
        if let Some(preset) = self.model.find_eq_preset_by_key(key_or_name) {
            let mut st = self.state.lock().await;
            st.eq = Some(crate::protocol::EqState {
                preset_id: preset.id,
                preset_key: Some(preset.key.clone()),
                custom_gains_db: None,
                bands: preset.bands.clone(),
            });
            let _ = self.events.send(ClientEvent::StateUpdated(st.clone()));
        }
        Ok(())
    }

    pub async fn set_custom_eq(&self, gains_db: &[f32], save: bool) -> Result<()> {
        let pkt = encode_custom_eq(&self.model, gains_db, save, None)?;
        self.write_raw(&pkt).await?;
        if let Some(eq) = &self.model.eq {
            let mut st = self.state.lock().await;
            st.eq = Some(crate::protocol::EqState {
                preset_id: if save {
                    eq.custom_save_id
                } else {
                    eq.custom_preview_id
                },
                preset_key: None,
                custom_gains_db: Some(gains_db.to_vec()),
                bands: Vec::new(),
            });
            let _ = self.events.send(ClientEvent::StateUpdated(st.clone()));
        }
        Ok(())
    }

    pub async fn rename(&self, new_name: &str) -> Result<()> {
        let pkt = encode_rename(&self.model, new_name)?;
        self.write_raw(&pkt).await?;
        let mut st = self.state.lock().await;
        st.device_name = Some(new_name.trim().to_string());
        let _ = self.events.send(ClientEvent::StateUpdated(st.clone()));
        Ok(())
    }

    pub async fn disconnect(&self) -> Result<()> {
        if let Some(handle) = self.notif_task.lock().await.take() {
            handle.abort();
        }
        let _ = self.peripheral.disconnect().await;
        Ok(())
    }
}

async fn get_adapter() -> Result<Adapter> {
    let manager = Manager::new().await?;
    let adapters = manager.adapters().await?;
    adapters
        .into_iter()
        .next()
        .ok_or(MeloError::DeviceNotFound)
}

async fn match_peripheral(p: &Peripheral, registry: &ModelRegistry) -> Option<DiscoveredDevice> {
    let props = p.properties().await.ok().flatten()?;
    let services: Vec<Uuid> = props.services.clone();
    for model in registry.all() {
        if model.matches_advertisement(
            props.local_name.as_deref(),
            props.manufacturer_data.keys().copied(),
            &services,
        ) {
            return Some(DiscoveredDevice {
                id: p.id().to_string(),
                address: props.address.to_string(),
                name: props.local_name,
                rssi: props.rssi,
                model_id: model.id.clone(),
            });
        }
    }
    None
}

async fn try_connect_from_list(
    adapter: &Adapter,
    registry: &ModelRegistry,
    model_id: Option<&str>,
) -> Result<Option<EarbudsClient>> {
    let peripherals = adapter.peripherals().await?;
    for p in peripherals {
        let Some(props) = p.properties().await.ok().flatten() else {
            continue;
        };
        let services: Vec<Uuid> = props.services.clone();
        let matched = if let Some(id) = model_id {
            registry.get(id).filter(|m| {
                m.matches_advertisement(
                    props.local_name.as_deref(),
                    props.manufacturer_data.keys().copied(),
                    &services,
                )
            })
        } else {
            registry.all().find(|m| {
                m.matches_advertisement(
                    props.local_name.as_deref(),
                    props.manufacturer_data.keys().copied(),
                    &services,
                )
            })
        };

        if let Some(model) = matched {
            // Confirm service actually exists when connecting (guards against unrelated QCY devices).
            match EarbudsClient::connect_peripheral(p, model.clone()).await {
                Ok(client) => return Ok(Some(client)),
                Err(MeloError::ServiceNotFound(_)) => continue,
                Err(e) => return Err(e),
            }
        }
    }
    Ok(None)
}

/// Strictly scopes characteristic lookups to `model.gatt.service` (`0xA001`) so we never
/// accidentally grab `0x1001`/`0x1002` from secondary service `0x7033`.
fn resolve_gatt_chars(peripheral: &Peripheral, model: &ModelSpec) -> Result<GattChars> {
    let service = peripheral
        .services()
        .into_iter()
        .find(|s| s.uuid == model.gatt.service)
        .ok_or_else(|| MeloError::ServiceNotFound(model.gatt.service.to_string()))?;

    let find = |uuid: Uuid| service.characteristics.iter().find(|c| c.uuid == uuid).cloned();

    let tx = find(model.gatt.tx).ok_or_else(|| {
        MeloError::CharacteristicNotFound(model.gatt.tx.to_string(), model.gatt.service.to_string())
    })?;
    let rx = find(model.gatt.rx).ok_or_else(|| {
        MeloError::CharacteristicNotFound(model.gatt.rx.to_string(), model.gatt.service.to_string())
    })?;

    Ok(GattChars {
        tx,
        rx,
        battery: model.gatt.battery.and_then(find),
        firmware: model.gatt.firmware.and_then(find),
        keymap: model.gatt.keymap.and_then(find),
    })
}
