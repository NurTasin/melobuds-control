mod theme;
mod widgets;

use std::sync::Arc;
use std::time::Duration;

use iced::widget::{
    Space, button, column, container, pick_list, row, rule, scrollable, slider, svg, text,
    text_input, toggler,
};
use iced::{Alignment, Element, Length, Size, Subscription, Task, Theme, window};
use melobuds_core::{AncGroup, DeviceState, EarbudsClient, ModelRegistry, ModelSpec};

use theme::AppTheme;

const EARBUD_LEFT_SVG: &[u8] = include_bytes!("../assets/earbud_left.svg");
const EARBUD_RIGHT_SVG: &[u8] = include_bytes!("../assets/earbud_right.svg");
const APP_ICON_RGBA: &[u8] = include_bytes!("../assets/icon_64.rgba");

fn main() -> iced::Result {
    let icon = window::icon::from_rgba(APP_ICON_RGBA.to_vec(), 64, 64).ok();
    #[cfg(target_os = "linux")]
    let platform_specific = window::settings::PlatformSpecific {
        application_id: "melobuds-control".to_string(),
        ..Default::default()
    };
    #[cfg(not(target_os = "linux"))]
    let platform_specific = window::settings::PlatformSpecific::default();

    iced::application(App::new, App::update, App::view)
        .title("MeloBuds Control")
        .theme(App::theme)
        .subscription(App::subscription)
        .window(window::Settings {
            size: Size::new(920.0, 820.0),
            icon,
            platform_specific,
            ..Default::default()
        })
        .run()
}

#[derive(Debug, Clone)]
enum ConnStatus {
    Disconnected,
    Connecting,
    Connected,
    Reconnecting,
}

#[derive(Debug, Clone)]
enum Message {
    ToggleTheme,
    Tick,
    SelectModel(String),
    ConnectPressed,
    Connected(Result<(Arc<EarbudsClient>, DeviceState, String), String>),
    DisconnectPressed,
    Disconnected,
    RefreshPressed,
    Refreshed(Result<DeviceState, String>),
    SelectAncGroup(AncGroup),
    SetAncMode(String, Option<u8>),
    SetAncLevel(String, u8),
    ToggleFeature(String, bool),
    ToggleCompleted {
        key: String,
        enabled: bool,
        result: Result<bool, String>,
    },
    SelectEqPreset(String),
    CustomBandChanged(usize, f32),
    ResetCustomEq,
    ApplyCustomEq(bool),
    RenameInputChanged(String),
    RenameSubmitted,
    ActionDone(Result<String, String>),
    ReconnectAfterDelay,
}

struct App {
    theme: AppTheme,
    registry: ModelRegistry,
    model_ids: Vec<String>,
    selected_model_id: String,
    conn_status: ConnStatus,
    anim_phase: f32,
    conn_error: Option<String>,
    client: Option<Arc<EarbudsClient>>,
    device_address: Option<String>,
    state: DeviceState,
    selected_anc_group: AncGroup,
    custom_gains: Vec<f32>,
    rename_input: String,
    toast: Option<(String, bool)>,
    earbud_left: svg::Handle,
    earbud_right: svg::Handle,
}

impl App {
    fn connect_task(registry: ModelRegistry, selected_model_id: String) -> Task<Message> {
        let model_id = if selected_model_id.is_empty() {
            None
        } else {
            Some(selected_model_id)
        };
        Task::perform(
            async move {
                let client = EarbudsClient::scan_and_connect(
                    &registry,
                    model_id.as_deref(),
                    Duration::from_secs(10),
                )
                .await
                .map_err(|e| e.to_string())?;
                let st = client.state().await;
                let addr = client.address();
                Ok((Arc::new(client), st, addr))
            },
            Message::Connected,
        )
    }

    fn new() -> (Self, Task<Message>) {
        let registry = ModelRegistry::load_default();
        let model_ids: Vec<String> = registry.all().map(|m| m.id.clone()).collect();
        let selected_model_id = registry
            .default_model()
            .map(|m| m.id.clone())
            .unwrap_or_default();
        let custom_gains = registry
            .get(&selected_model_id)
            .and_then(|m| m.eq.as_ref())
            .map(|eq| vec![0.0; eq.custom_frequencies.len()])
            .unwrap_or_default();

        let state = registry
            .get(&selected_model_id)
            .map(DeviceState::for_model)
            .unwrap_or_default();

        let initial_task = Self::connect_task(registry.clone(), selected_model_id.clone());

        (
            Self {
                theme: AppTheme::Dark,
                registry,
                model_ids,
                selected_model_id,
                conn_status: ConnStatus::Connecting,
                anim_phase: 0.0,
                conn_error: None,
                client: None,
                device_address: None,
                state,
                selected_anc_group: AncGroup::Anc,
                custom_gains,
                rename_input: String::new(),
                toast: None,
                earbud_left: svg::Handle::from_memory(EARBUD_LEFT_SVG),
                earbud_right: svg::Handle::from_memory(EARBUD_RIGHT_SVG),
            },
            initial_task,
        )
    }

    fn subscription(&self) -> Subscription<Message> {
        if matches!(
            self.conn_status,
            ConnStatus::Connecting | ConnStatus::Reconnecting
        ) {
            iced::time::every(Duration::from_millis(16)).map(|_| Message::Tick)
        } else {
            Subscription::none()
        }
    }

    fn theme(&self) -> Theme {
        self.theme.iced_theme()
    }

    fn active_model(&self) -> Option<&ModelSpec> {
        self.registry.get(&self.selected_model_id)
    }

    fn sync_from_state(&mut self, st: DeviceState) {
        if let Some(name) = &st.device_name {
            self.rename_input = name.clone();
        }
        if let Some(anc) = &st.anc
            && let Some(id) = &anc.mode_id
            && let Some(mode) = self.active_model().and_then(|m| m.find_anc_mode(id))
        {
            self.selected_anc_group = mode.group;
        }
        if let Some(eq) = &st.eq
            && let Some(gains) = &eq.custom_gains_db
            && gains.len() == self.custom_gains.len()
        {
            self.custom_gains = gains.clone();
        }
        self.state = st;
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::ToggleTheme => {
                self.theme = self.theme.toggle();
                Task::none()
            }
            Message::Tick => {
                self.anim_phase += 0.016;
                Task::none()
            }
            Message::SelectModel(id) => {
                self.selected_model_id = id;
                if let Some(m) = self.registry.get(&self.selected_model_id).cloned() {
                    let len = m
                        .eq
                        .as_ref()
                        .map(|e| e.custom_frequencies.len())
                        .unwrap_or(0);
                    self.custom_gains = vec![0.0; len];
                    if matches!(self.conn_status, ConnStatus::Disconnected) {
                        self.state = DeviceState::for_model(&m);
                    }
                }
                Task::none()
            }
            Message::ConnectPressed => {
                self.conn_status = ConnStatus::Connecting;
                self.conn_error = None;
                self.anim_phase = 0.0;
                self.toast = None;
                Self::connect_task(self.registry.clone(), self.selected_model_id.clone())
            }
            Message::Connected(Ok((client, st, addr))) => {
                self.selected_model_id = client.model().id.clone();
                self.conn_status = ConnStatus::Connected;
                self.conn_error = None;
                self.device_address = Some(addr);
                self.client = Some(client);
                self.sync_from_state(st);
                self.toast = None;
                Task::none()
            }
            Message::Connected(Err(err)) => {
                self.conn_status = ConnStatus::Disconnected;
                self.conn_error = Some(err);
                self.client = None;
                self.device_address = None;
                Task::none()
            }
            Message::DisconnectPressed => {
                if let Some(client) = self.client.take() {
                    self.conn_status = ConnStatus::Disconnected;
                    self.conn_error = None;
                    self.device_address = None;
                    return Task::perform(
                        async move {
                            let _ = client.disconnect().await;
                        },
                        |_| Message::Disconnected,
                    );
                }
                Task::none()
            }
            Message::Disconnected => {
                self.conn_status = ConnStatus::Disconnected;
                self.conn_error = None;
                Task::none()
            }
            Message::RefreshPressed => {
                let Some(client) = self.client.clone() else {
                    return Task::none();
                };
                self.toast = Some(("Refreshing state...".into(), false));
                Task::perform(
                    async move { client.refresh_state().await.map_err(|e| e.to_string()) },
                    Message::Refreshed,
                )
            }
            Message::Refreshed(Ok(st)) => {
                self.sync_from_state(st);
                self.toast = Some(("State updated".into(), false));
                Task::none()
            }
            Message::Refreshed(Err(err)) => {
                self.toast = Some((err, true));
                Task::none()
            }
            Message::SelectAncGroup(group) => {
                self.selected_anc_group = group;
                if let Some(model) = self.active_model()
                    && let Some(first) = model.anc_modes.iter().find(|m| m.group == group)
                {
                    let id = first.id.clone();
                    let lvl = first.default_level;
                    return self.update(Message::SetAncMode(id, Some(lvl)));
                }
                Task::none()
            }
            Message::SetAncMode(mode_id, level) => {
                let Some(client) = self.client.clone() else {
                    self.toast = Some(("Connect earbuds first".into(), true));
                    return Task::none();
                };
                if let Some((group, id, mode_b, submode_b, default_lvl)) = self
                    .registry
                    .get(&self.selected_model_id)
                    .and_then(|m| m.find_anc_mode(&mode_id))
                    .map(|mode| {
                        (
                            mode.group,
                            mode.id.clone(),
                            mode.mode,
                            mode.submode,
                            mode.default_level,
                        )
                    })
                {
                    self.selected_anc_group = group;
                    self.state.anc = Some(melobuds_core::AncState {
                        mode_id: Some(id),
                        mode: mode_b,
                        submode: submode_b,
                        level: level.unwrap_or(default_lvl),
                    });
                }
                Task::perform(
                    async move {
                        client
                            .set_anc(&mode_id, level)
                            .await
                            .map(|_| format!("ANC set to {mode_id}"))
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionDone,
                )
            }
            Message::SetAncLevel(mode_id, level) => {
                self.update(Message::SetAncMode(mode_id, Some(level)))
            }
            Message::ToggleFeature(key, enabled) => {
                let Some(client) = self.client.clone() else {
                    self.toast = Some(("Connect earbuds first".into(), true));
                    return Task::none();
                };
                self.state.toggles.insert(key.clone(), enabled);
                if enabled
                    && let Some(exclusives) = self
                        .registry
                        .get(&self.selected_model_id)
                        .and_then(|m| m.features.toggles.get(&key))
                        .map(|s| s.exclusive_with.clone())
                {
                    for other in exclusives {
                        self.state.toggles.insert(other, false);
                    }
                }
                Task::perform(
                    async move {
                        let result = client
                            .set_toggle(&key, enabled)
                            .await
                            .map_err(|e| e.to_string());
                        (key, enabled, result)
                    },
                    |(key, enabled, result)| Message::ToggleCompleted {
                        key,
                        enabled,
                        result,
                    },
                )
            }
            Message::ToggleCompleted {
                key,
                enabled,
                result,
            } => match result {
                Ok(reboots) if reboots => {
                    self.conn_status = ConnStatus::Reconnecting;
                    self.client = None;
                    self.toast = Some((
                        format!(
                            "{key} {} — earbuds rebooting, reconnecting...",
                            if enabled { "enabled" } else { "disabled" }
                        ),
                        false,
                    ));
                    Task::perform(
                        async {
                            tokio::time::sleep(Duration::from_secs(4)).await;
                        },
                        |_| Message::ReconnectAfterDelay,
                    )
                }
                Ok(_) => {
                    self.toast = Some((
                        format!("{key} {}", if enabled { "enabled" } else { "disabled" }),
                        false,
                    ));
                    Task::none()
                }
                Err(err) => {
                    self.toast = Some((err, true));
                    Task::none()
                }
            },
            Message::ReconnectAfterDelay => self.update(Message::ConnectPressed),
            Message::SelectEqPreset(key) => {
                let Some(client) = self.client.clone() else {
                    self.toast = Some(("Connect earbuds first".into(), true));
                    return Task::none();
                };
                if let Some(preset) = self
                    .active_model()
                    .and_then(|m| m.find_eq_preset_by_key(&key))
                {
                    self.state.eq = Some(melobuds_core::EqState {
                        preset_id: preset.id,
                        preset_key: Some(preset.key.clone()),
                        custom_gains_db: None,
                        bands: preset.bands.clone(),
                    });
                }
                Task::perform(
                    async move {
                        client
                            .set_eq_preset(&key)
                            .await
                            .map(|_| format!("EQ set to {key}"))
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionDone,
                )
            }
            Message::CustomBandChanged(idx, value) => {
                if let Some(slot) = self.custom_gains.get_mut(idx) {
                    *slot = (value * 2.0).round() / 2.0;
                }
                Task::none()
            }
            Message::ResetCustomEq => {
                for g in &mut self.custom_gains {
                    *g = 0.0;
                }
                Task::none()
            }
            Message::ApplyCustomEq(save) => {
                let Some(client) = self.client.clone() else {
                    self.toast = Some(("Connect earbuds first".into(), true));
                    return Task::none();
                };
                let gains = self.custom_gains.clone();
                Task::perform(
                    async move {
                        client
                            .set_custom_eq(&gains, save)
                            .await
                            .map(|_| {
                                if save {
                                    "Saved custom EQ".into()
                                } else {
                                    "Previewing custom EQ".into()
                                }
                            })
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionDone,
                )
            }
            Message::RenameInputChanged(val) => {
                self.rename_input = val;
                Task::none()
            }
            Message::RenameSubmitted => {
                let Some(client) = self.client.clone() else {
                    self.toast = Some(("Connect earbuds first".into(), true));
                    return Task::none();
                };
                let name = self.rename_input.clone();
                Task::perform(
                    async move {
                        client
                            .rename(&name)
                            .await
                            .map(|_| format!("Renamed to \"{name}\""))
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionDone,
                )
            }
            Message::ActionDone(Ok(msg)) => {
                self.toast = Some((msg, false));
                Task::none()
            }
            Message::ActionDone(Err(err)) => {
                self.toast = Some((err, true));
                Task::none()
            }
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let p = self.theme.palette();
        if !matches!(self.conn_status, ConnStatus::Connected) {
            return self.view_connecting_screen(p);
        }

        let hero = self.view_hero_card(p, true);
        let anc = self.view_anc_card(p);
        let eq = self.view_eq_card(p);
        let toggles = self.view_toggles_card(p);
        let identity = self.view_identity_card(p);

        let body_grid = row![
            column![anc, eq].spacing(18).width(Length::FillPortion(11)),
            column![toggles, identity]
                .spacing(18)
                .width(Length::FillPortion(9)),
        ]
        .spacing(18)
        .align_y(Alignment::Start);

        let mut content = column![hero, body_grid]
            .spacing(18)
            .padding(24)
            .max_width(1020)
            .width(Length::Fill);

        if let Some((msg, is_err)) = &self.toast {
            let color = if *is_err { p.danger } else { p.accent };
            content = content.push(
                container(text(msg).size(12).color(color))
                    .padding([8, 14])
                    .style(move |_| theme::status_pill_style(color)),
            );
        }

        container(scrollable(
            container(content)
                .width(Length::Fill)
                .center_x(Length::Fill),
        ))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| theme::page_bg(p))
        .into()
    }

    /// Minimal full-screen connecting / retry view with jumping circle animation.
    fn view_connecting_screen(&self, p: theme::Palette) -> Element<'_, Message> {
        let is_connecting = matches!(
            self.conn_status,
            ConnStatus::Connecting | ConnStatus::Reconnecting
        );

        let top_bar = row![
            Space::new().width(Length::Fill),
            button(text(self.theme.label()).size(12))
                .padding([6, 13])
                .style(move |_, s| theme::ghost_button(p, s))
                .on_press(Message::ToggleTheme),
        ]
        .padding(20)
        .width(Length::Fill);

        let mut center_col = column![widgets::jumping_circle(self.anim_phase, is_connecting, p)]
            .spacing(18)
            .align_x(Alignment::Center);

        if is_connecting {
            center_col = center_col.push(text("Connecting...").size(20).color(p.text));
        } else {
            center_col = center_col.push(
                button(text("Try again").size(14))
                    .padding([10, 26])
                    .style(move |_, s| theme::primary_button(p, s))
                    .on_press(Message::ConnectPressed),
            );
            if let Some(err) = &self.conn_error {
                center_col = center_col.push(text(err).size(12).color(p.text_muted));
            }
        }

        let center_area = container(center_col)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill);

        container(column![top_bar, center_area].width(Length::Fill).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| theme::page_bg(p))
            .into()
    }

    /// Unified modern hero card: device details + actions + Left/Right earbuds inside
    /// green-to-red circular battery rings + charging case battery pill.
    fn view_hero_card(&self, p: theme::Palette, connected: bool) -> Element<'_, Message> {
        let (status_label, status_color) = match self.conn_status {
            ConnStatus::Disconnected => ("Disconnected", p.text_muted),
            ConnStatus::Connecting => ("Connecting...", p.warning),
            ConnStatus::Reconnecting => ("Reconnecting...", p.warning),
            ConnStatus::Connected => ("Connected", p.success),
        };

        let model_name = self
            .active_model()
            .map(|m| m.name.clone())
            .unwrap_or_else(|| "QCY Earbuds".into());
        let model_meta = self
            .active_model()
            .map(|m| format!("{} · {}", m.vendor, m.model_code))
            .unwrap_or_default();

        let title = self
            .state
            .device_name
            .clone()
            .unwrap_or_else(|| model_name.clone());

        // Top toolbar inside hero card
        let model_picker = pick_list(
            self.model_ids.clone(),
            Some(self.selected_model_id.clone()),
            Message::SelectModel,
        )
        .text_size(12)
        .padding([6, 10])
        .style(move |_, s| theme::pick_list_style(p, s));

        let theme_btn = button(text(self.theme.label()).size(12))
            .padding([6, 13])
            .style(move |_, s| theme::ghost_button(p, s))
            .on_press(Message::ToggleTheme);

        let connect_btn = if connected {
            button(text("Disconnect").size(12))
                .padding([6, 14])
                .style(move |_, s| theme::ghost_button(p, s))
                .on_press(Message::DisconnectPressed)
        } else {
            let label = match self.conn_status {
                ConnStatus::Connecting | ConnStatus::Reconnecting => "Scanning...",
                _ => "Connect",
            };
            button(text(label).size(12))
                .padding([6, 16])
                .style(move |_, s| theme::primary_button(p, s))
                .on_press(Message::ConnectPressed)
        };

        let mut actions = row![model_picker, theme_btn]
            .spacing(8)
            .align_y(Alignment::Center);
        if connected {
            actions = actions.push(
                button(text("Refresh").size(12))
                    .padding([6, 12])
                    .style(move |_, s| theme::ghost_button(p, s))
                    .on_press(Message::RefreshPressed),
            );
        }
        actions = actions.push(connect_btn);

        let top_bar = row![
            row![
                text("MELOBUDS CONTROL").size(11).color(p.accent),
                container(text(status_label).size(11).color(status_color))
                    .padding([3, 10])
                    .style(move |_| theme::status_pill_style(status_color)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            Space::new().width(Length::Fill),
            actions,
        ]
        .align_y(Alignment::Center);

        // Device details column (left side of hero card)
        let meta_chip = |label: &'static str, value: String| {
            container(
                row![
                    text(label).size(11).color(p.text_muted),
                    text(value).size(11).color(p.text),
                ]
                .spacing(6),
            )
            .padding([5, 10])
            .style(move |_| theme::meta_chip_style(p))
        };

        let active_anc_label = self
            .state
            .anc
            .as_ref()
            .and_then(|a| {
                a.mode_id
                    .as_deref()
                    .and_then(|id| self.active_model().and_then(|m| m.find_anc_mode(id)))
                    .map(|m| {
                        if m.levels.len() > 1 {
                            format!("{} · {}", m.label, m.level_label(a.level))
                        } else {
                            m.label.clone()
                        }
                    })
            })
            .unwrap_or_else(|| "—".into());

        let active_eq_label = self
            .state
            .eq
            .as_ref()
            .map(|e| {
                e.preset_key
                    .as_deref()
                    .and_then(|k| self.active_model().and_then(|m| m.find_eq_preset_by_key(k)))
                    .map(|pr| pr.name.clone())
                    .unwrap_or_else(|| {
                        if e.custom_gains_db.is_some() {
                            "Custom".into()
                        } else {
                            format!("Preset 0x{:02X}", e.preset_id)
                        }
                    })
            })
            .unwrap_or_else(|| "—".into());

        let details_col = column![
            text(title).size(26).color(p.text),
            text(model_meta).size(13).color(p.text_muted),
            Space::new().height(4),
            row![
                meta_chip("ANC", active_anc_label),
                meta_chip("EQ", active_eq_label),
            ]
            .spacing(8),
            row![
                meta_chip(
                    "Chip",
                    self.state.chip_id.clone().unwrap_or_else(|| "—".into())
                ),
                meta_chip(
                    "FW",
                    self.state.firmware.clone().unwrap_or_else(|| "—".into())
                ),
            ]
            .spacing(8),
            meta_chip(
                "BLE",
                self.device_address
                    .clone()
                    .unwrap_or_else(|| "Not connected".into())
            ),
            Space::new().height(6),
            widgets::case_battery_pill(
                self.state.battery.map(|b| b.case),
                matches!(self.theme, AppTheme::Dark),
                p,
            ),
        ]
        .spacing(8)
        .width(Length::FillPortion(5));

        // Left & Right earbuds with circular green->red battery rings (right side of hero card)
        let bat = self.state.battery;
        let is_dark = matches!(self.theme, AppTheme::Dark);
        let buds_row = row![
            widgets::earbud_ring(
                "L",
                "Left Earbud",
                bat.map(|b| b.left),
                self.earbud_left.clone(),
                false,
                is_dark,
                p,
            ),
            widgets::earbud_ring(
                "R",
                "Right Earbud",
                bat.map(|b| b.right),
                self.earbud_right.clone(),
                true,
                is_dark,
                p,
            ),
        ]
        .spacing(28)
        .align_y(Alignment::Center);

        let buds_section = container(buds_row)
            .width(Length::FillPortion(5))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center);

        let main_row = row![details_col, buds_section]
            .spacing(24)
            .align_y(Alignment::Center);

        container(
            column![top_bar, rule::horizontal(1), main_row]
                .spacing(18)
                .width(Length::Fill),
        )
        .padding([20, 24])
        .width(Length::Fill)
        .style(move |_| theme::hero_card_style(p))
        .into()
    }

    fn view_anc_card(&self, p: theme::Palette) -> Element<'_, Message> {
        let Some(model) = self.active_model() else {
            return container(text("No model loaded")).into();
        };

        let active_anc_id = self.state.anc.as_ref().and_then(|a| a.mode_id.as_deref());

        let seg_btn = |label: &'static str, group: AncGroup| {
            let active = self.selected_anc_group == group;
            button(text(label).size(12).center())
                .width(Length::Fill)
                .padding([8, 8])
                .style(move |_, s| theme::segment_button(p, active, s))
                .on_press(Message::SelectAncGroup(group))
        };

        let segmented = container(
            row![
                seg_btn("Noise Canceling", AncGroup::Anc),
                seg_btn("Transparency", AncGroup::Transparency),
                seg_btn("Normal", AncGroup::Off),
            ]
            .spacing(4),
        )
        .padding(4)
        .width(Length::Fill)
        .style(move |_| theme::segmented_bar_style(p));

        let mut body = column![text("Noise Control").size(16), segmented].spacing(14);

        let group_modes: Vec<_> = model
            .anc_modes
            .iter()
            .filter(|m| m.group == self.selected_anc_group)
            .collect();

        if group_modes.len() > 1 {
            let mut mode_row = row![].spacing(8);
            for mode in &group_modes {
                let is_active = active_anc_id == Some(mode.id.as_str());
                let id = mode.id.clone();
                let def = mode.default_level;
                mode_row = mode_row.push(
                    button(text(&mode.label).size(12))
                        .padding([7, 13])
                        .style(move |_, s| theme::chip_button(p, is_active, s))
                        .on_press(Message::SetAncMode(id, Some(def))),
                );
            }
            body = body.push(mode_row);
        }

        let active_mode = active_anc_id
            .and_then(|id| group_modes.iter().copied().find(|m| m.id == id))
            .or_else(|| group_modes.iter().copied().find(|m| m.levels.len() > 1));

        if let Some(mode) = active_mode
            && mode.levels.len() > 1
        {
            let current_level = self
                .state
                .anc
                .as_ref()
                .filter(|a| a.mode_id.as_deref() == Some(mode.id.as_str()))
                .map(|a| a.level)
                .unwrap_or(mode.default_level);

            let mut lvl_row = row![text("Intensity").size(12).color(p.text_muted)]
                .spacing(8)
                .align_y(Alignment::Center);
            for &lvl in &mode.levels {
                let active = current_level == lvl;
                let id = mode.id.clone();
                let label = mode.level_label(lvl);
                lvl_row = lvl_row.push(
                    button(text(label).size(12))
                        .padding([5, 12])
                        .style(move |_, s| theme::chip_button(p, active, s))
                        .on_press(Message::SetAncLevel(id, lvl)),
                );
            }
            body = body.push(
                container(lvl_row)
                    .padding([10, 14])
                    .width(Length::Fill)
                    .style(move |_| theme::subcard_style(p)),
            );
        }

        container(body)
            .padding(22)
            .width(Length::Fill)
            .style(move |_| theme::card_style(p))
            .into()
    }

    fn view_eq_card(&self, p: theme::Palette) -> Element<'_, Message> {
        let Some(model) = self.active_model() else {
            return container(Space::new()).into();
        };
        let Some(eq) = &model.eq else {
            return container(Space::new()).into();
        };

        let active_preset_key = self
            .state
            .eq
            .as_ref()
            .and_then(|e| e.preset_key.as_deref());

        let mut row1 = row![].spacing(8);
        let mut row2 = row![].spacing(8);
        for (i, preset) in eq.presets.iter().enumerate() {
            let active = active_preset_key == Some(preset.key.as_str());
            let key = preset.key.clone();
            let btn = button(text(&preset.name).size(12))
                .padding([7, 13])
                .style(move |_, s| theme::chip_button(p, active, s))
                .on_press(Message::SelectEqPreset(key));
            if i < 4 {
                row1 = row1.push(btn);
            } else {
                row2 = row2.push(btn);
            }
        }

        let mut sliders_col = column![].spacing(9);
        for (idx, &freq) in eq.custom_frequencies.iter().enumerate() {
            let gain = self.custom_gains.get(idx).copied().unwrap_or(0.0);
            let freq_lbl = if freq >= 1000 {
                format!("{} kHz", freq / 1000)
            } else {
                format!("{freq} Hz")
            };
            let s = slider(
                eq.custom_gain_min_db..=eq.custom_gain_max_db,
                gain,
                move |v| Message::CustomBandChanged(idx, v),
            )
            .step(0.5_f32)
            .style(move |_, st| theme::slider_style(p, st));
            sliders_col = sliders_col.push(
                row![
                    text(freq_lbl)
                        .size(12)
                        .color(p.text_muted)
                        .width(Length::Fixed(58.0)),
                    s,
                    text(format!("{gain:+.1} dB"))
                        .size(12)
                        .color(if gain.abs() > 0.01 {
                            p.accent
                        } else {
                            p.text_muted
                        })
                        .width(Length::Fixed(60.0)),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            );
        }

        let custom_actions = row![
            button(text("Reset").size(12))
                .padding([6, 12])
                .style(move |_, s| theme::ghost_button(p, s))
                .on_press(Message::ResetCustomEq),
            button(text("Preview").size(12))
                .padding([6, 12])
                .style(move |_, s| theme::ghost_button(p, s))
                .on_press(Message::ApplyCustomEq(false)),
            Space::new().width(Length::Fill),
            button(text("Save Custom EQ").size(12))
                .padding([6, 16])
                .style(move |_, s| theme::primary_button(p, s))
                .on_press(Message::ApplyCustomEq(true)),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let body = column![
            text("Equalizer & Spatial Sound").size(16),
            row1,
            row2,
            container(
                column![
                    text("Custom 7-Band EQ").size(13).color(p.text_muted),
                    sliders_col,
                    custom_actions,
                ]
                .spacing(11),
            )
            .padding(16)
            .width(Length::Fill)
            .style(move |_| theme::subcard_style(p)),
        ]
        .spacing(13);

        container(body)
            .padding(22)
            .width(Length::Fill)
            .style(move |_| theme::card_style(p))
            .into()
    }

    fn view_toggles_card(&self, p: theme::Palette) -> Element<'_, Message> {
        let Some(model) = self.active_model() else {
            return container(Space::new()).into();
        };

        let mut col = column![text("Features").size(16)].spacing(10);
        for (key, spec) in &model.features.toggles {
            let is_on = self.state.toggles.get(key).copied().unwrap_or(false);
            let k = key.clone();

            let mut label_col = column![text(&spec.label).size(14)].spacing(2);
            if !spec.description.is_empty() {
                label_col = label_col.push(text(&spec.description).size(11).color(p.text_muted));
            }

            let row_item = row![
                label_col.width(Length::Fill),
                toggler(is_on)
                    .size(20)
                    .style(move |_, s| theme::toggler_style(p, s))
                    .on_toggle(move |val| Message::ToggleFeature(k.clone(), val)),
            ]
            .spacing(12)
            .align_y(Alignment::Center);

            col = col.push(
                container(row_item)
                    .padding([12, 14])
                    .width(Length::Fill)
                    .style(move |_| theme::subcard_style(p)),
            );
        }

        container(col)
            .padding(22)
            .width(Length::Fill)
            .style(move |_| theme::card_style(p))
            .into()
    }

    fn view_identity_card(&self, p: theme::Palette) -> Element<'_, Message> {
        let max_bytes = self
            .active_model()
            .and_then(|m| m.features.rename.as_ref())
            .map(|r| r.max_bytes)
            .unwrap_or(32);
        let cur_bytes = self.rename_input.trim().len();
        let over_limit = cur_bytes > max_bytes;
        let counter_color = if over_limit { p.danger } else { p.text_muted };

        let body = column![
            text("Bluetooth Device Name").size(16),
            text_input("Enter new earbuds name...", &self.rename_input)
                .on_input(Message::RenameInputChanged)
                .on_submit(Message::RenameSubmitted)
                .padding([10, 12])
                .size(13)
                .style(move |_, s| theme::input_style(p, s)),
            row![
                text(format!("{cur_bytes} / {max_bytes} bytes"))
                    .size(12)
                    .color(counter_color),
                Space::new().width(Length::Fill),
                button(text("Save Name").size(12))
                    .padding([7, 16])
                    .style(move |_, s| theme::primary_button(p, s))
                    .on_press_maybe(
                        (!over_limit && !self.rename_input.trim().is_empty())
                            .then_some(Message::RenameSubmitted),
                    ),
            ]
            .align_y(Alignment::Center),
            text("Reconnect Bluetooth after renaming if Linux still shows the cached name.")
                .size(11)
                .color(p.text_muted),
        ]
        .spacing(10);

        container(body)
            .padding(22)
            .width(Length::Fill)
            .style(move |_| theme::card_style(p))
            .into()
    }
}
