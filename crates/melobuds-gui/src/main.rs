mod theme;

use std::sync::Arc;
use std::time::Duration;

use iced::widget::{
    Space, button, column, container, pick_list, progress_bar, row, scrollable, slider, text,
    text_input, toggler,
};
use iced::{Alignment, Element, Length, Task, Theme};
use melobuds_core::{
    AncGroup, DeviceState, EarbudsClient, ModelRegistry, ModelSpec,
};

use theme::AppTheme;

fn main() -> iced::Result {
    iced::application(App::new, App::update, App::view)
        .title("MeloBuds Control")
        .theme(App::theme)
        .window_size((860.0, 780.0))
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
    SelectModel(String),
    ConnectPressed,
    Connected(Result<(Arc<EarbudsClient>, DeviceState), String>),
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
    client: Option<Arc<EarbudsClient>>,
    state: DeviceState,
    selected_anc_group: AncGroup,
    custom_gains: Vec<f32>,
    rename_input: String,
    toast: Option<(String, bool)>, // (message, is_error)
}

impl App {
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

        (
            Self {
                theme: AppTheme::Dark,
                registry,
                model_ids,
                selected_model_id,
                conn_status: ConnStatus::Disconnected,
                client: None,
                state,
                selected_anc_group: AncGroup::Anc,
                custom_gains,
                rename_input: String::new(),
                toast: None,
            },
            Task::none(),
        )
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
                self.toast = Some(("Scanning for earbuds...".into(), false));
                let registry = self.registry.clone();
                let model_id = if self.selected_model_id.is_empty() {
                    None
                } else {
                    Some(self.selected_model_id.clone())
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
                        Ok((Arc::new(client), st))
                    },
                    Message::Connected,
                )
            }
            Message::Connected(Ok((client, st))) => {
                self.selected_model_id = client.model().id.clone();
                self.conn_status = ConnStatus::Connected;
                self.client = Some(client);
                self.sync_from_state(st);
                self.toast = Some(("Connected".into(), false));
                Task::none()
            }
            Message::Connected(Err(err)) => {
                self.conn_status = ConnStatus::Disconnected;
                self.client = None;
                self.toast = Some((err, true));
                Task::none()
            }
            Message::DisconnectPressed => {
                if let Some(client) = self.client.take() {
                    self.conn_status = ConnStatus::Disconnected;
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
                self.toast = Some(("Disconnected".into(), false));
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
                    .map(|mode| (mode.group, mode.id.clone(), mode.mode, mode.submode, mode.default_level))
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
            Message::SetAncLevel(mode_id, level) => self.update(Message::SetAncMode(mode_id, Some(level))),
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
                        let result = client.set_toggle(&key, enabled).await.map_err(|e| e.to_string());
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
                        format!(
                            "{key} {}",
                            if enabled { "enabled" } else { "disabled" }
                        ),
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
                if let Some(preset) = self.active_model().and_then(|m| m.find_eq_preset_by_key(&key)) {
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
                    *slot = (value * 2.0).round() / 2.0; // 0.5 dB steps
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
        let connected = matches!(self.conn_status, ConnStatus::Connected);

        let header = self.view_header(p, connected);
        let battery = self.view_battery_row(p);
        let anc = self.view_anc_card(p);
        let eq = self.view_eq_card(p);
        let toggles = self.view_toggles_card(p);
        let identity = self.view_identity_card(p);

        let body_grid = row![
            column![anc, eq].spacing(16).width(Length::FillPortion(11)),
            column![toggles, identity].spacing(16).width(Length::FillPortion(9)),
        ]
        .spacing(16)
        .align_y(Alignment::Start);

        let mut content = column![header, battery, body_grid]
            .spacing(16)
            .padding(24)
            .width(Length::Fill);

        if let Some((msg, is_err)) = &self.toast {
            let color = if *is_err { p.danger } else { p.accent };
            content = content.push(
                container(text(msg).size(13).color(color))
                    .padding([8, 14])
                    .style(move |_| theme::status_pill_style(color)),
            );
        }

        container(scrollable(content))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| theme::page_bg(p))
            .into()
    }

    fn view_header(&self, p: theme::Palette, connected: bool) -> Element<'_, Message> {
        let (status_label, status_color) = match self.conn_status {
            ConnStatus::Disconnected => ("Disconnected", p.text_muted),
            ConnStatus::Connecting => ("Connecting...", p.warning),
            ConnStatus::Reconnecting => ("Reconnecting...", p.warning),
            ConnStatus::Connected => ("Connected", p.success),
        };

        let title = self
            .state
            .device_name
            .clone()
            .or_else(|| self.active_model().map(|m| m.name.clone()))
            .unwrap_or_else(|| "MeloBuds Control".into());

        let subtitle = match (&self.state.chip_id, &self.state.firmware) {
            (Some(chip), Some(fw)) => format!("Chip {chip}  ·  FW {fw}"),
            (Some(chip), None) => format!("Chip {chip}"),
            _ => self
                .active_model()
                .map(|m| format!("{} · {}", m.vendor, m.model_code))
                .unwrap_or_default(),
        };

        let model_picker = pick_list(
            self.model_ids.clone(),
            Some(self.selected_model_id.clone()),
            Message::SelectModel,
        )
        .text_size(13)
        .padding([6, 10]);

        let theme_btn = button(text(self.theme.label()).size(13))
            .padding([7, 14])
            .style(move |_, s| theme::ghost_button(p, s))
            .on_press(Message::ToggleTheme);

        let connect_btn = if connected {
            button(text("Disconnect").size(13))
                .padding([7, 14])
                .style(move |_, s| theme::ghost_button(p, s))
                .on_press(Message::DisconnectPressed)
        } else {
            let label = match self.conn_status {
                ConnStatus::Connecting | ConnStatus::Reconnecting => "Scanning...",
                _ => "Connect",
            };
            button(text(label).size(13))
                .padding([7, 16])
                .style(move |_, s| theme::primary_button(p, s))
                .on_press(Message::ConnectPressed)
        };

        let mut actions = row![model_picker, theme_btn].spacing(8).align_y(Alignment::Center);
        if connected {
            actions = actions.push(
                button(text("Refresh").size(13))
                    .padding([7, 12])
                    .style(move |_, s| theme::ghost_button(p, s))
                    .on_press(Message::RefreshPressed),
            );
        }
        actions = actions.push(connect_btn);

        let header_row = row![
            column![
                row![
                    text(title).size(24),
                    container(text(status_label).size(11).color(status_color))
                        .padding([3, 10])
                        .style(move |_| theme::status_pill_style(status_color)),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
                text(subtitle).size(13).color(p.text_muted),
            ]
            .spacing(4),
            Space::new().width(Length::Fill),
            actions,
        ]
        .align_y(Alignment::Center);

        container(header_row)
            .padding([16, 20])
            .width(Length::Fill)
            .style(move |_| theme::card_style(p))
            .into()
    }

    fn view_battery_row(&self, p: theme::Palette) -> Element<'_, Message> {
        let bat = self.state.battery;
        let card = |label: &'static str, pct: Option<u8>| {
            let val_text = pct.map(|v| format!("{v}%")).unwrap_or_else(|| "—".into());
            let fill = pct.unwrap_or(0) as f32;
            container(
                column![
                    row![
                        text(label).size(13).color(p.text_muted),
                        Space::new().width(Length::Fill),
                        text(val_text).size(18),
                    ]
                    .align_y(Alignment::Center),
                    progress_bar(0.0..=100.0, fill).girth(6.0),
                ]
                .spacing(8),
            )
            .padding([14, 18])
            .width(Length::Fill)
            .style(move |_| theme::card_style(p))
        };

        row![
            card("Left Earbud", bat.map(|b| b.left)),
            card("Right Earbud", bat.map(|b| b.right)),
            card("Charging Case", bat.map(|b| b.case)),
        ]
        .spacing(14)
        .into()
    }

    fn view_anc_card(&self, p: theme::Palette) -> Element<'_, Message> {
        let Some(model) = self.active_model() else {
            return container(text("No model loaded")).into();
        };

        let active_anc_id = self
            .state
            .anc
            .as_ref()
            .and_then(|a| a.mode_id.as_deref());

        let group_btn = |label: &'static str, group: AncGroup| {
            let active = self.selected_anc_group == group;
            button(text(label).size(13).center())
                .width(Length::Fill)
                .padding([9, 8])
                .style(move |_, s| theme::chip_button(p, active, s))
                .on_press(Message::SelectAncGroup(group))
        };

        let groups = row![
            group_btn("Noise Canceling", AncGroup::Anc),
            group_btn("Transparency", AncGroup::Transparency),
            group_btn("Normal", AncGroup::Off),
        ]
        .spacing(8);

        let mut body = column![text("Noise Control").size(16), groups].spacing(12);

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
                        .padding([7, 12])
                        .style(move |_, s| theme::chip_button(p, is_active, s))
                        .on_press(Message::SetAncMode(id, Some(def))),
                );
            }
            body = body.push(mode_row);
        }

        // Level selector for whichever mode in the current group is active (or first with >1 levels)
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

            let mut lvl_row = row![text("Level").size(12).color(p.text_muted)]
                .spacing(8)
                .align_y(Alignment::Center);
            for &lvl in &mode.levels {
                let active = current_level == lvl;
                let id = mode.id.clone();
                let label = mode.level_label(lvl);
                lvl_row = lvl_row.push(
                    button(text(label).size(12))
                        .padding([5, 11])
                        .style(move |_, s| theme::chip_button(p, active, s))
                        .on_press(Message::SetAncLevel(id, lvl)),
                );
            }
            body = body.push(container(lvl_row).padding([10, 12]).width(Length::Fill).style(move |_| theme::subcard_style(p)));
        }

        container(body)
            .padding(20)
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
                .padding([7, 12])
                .style(move |_, s| theme::chip_button(p, active, s))
                .on_press(Message::SelectEqPreset(key));
            if i < 4 {
                row1 = row1.push(btn);
            } else {
                row2 = row2.push(btn);
            }
        }

        let mut sliders_col = column![].spacing(8);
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
            .step(0.5_f32);
            sliders_col = sliders_col.push(
                row![
                    text(freq_lbl).size(12).color(p.text_muted).width(Length::Fixed(58.0)),
                    s,
                    text(format!("{gain:+.1} dB")).size(12).width(Length::Fixed(58.0)),
                ]
                .spacing(10)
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
            button(text("Save Custom EQ").size(12))
                .padding([6, 14])
                .style(move |_, s| theme::primary_button(p, s))
                .on_press(Message::ApplyCustomEq(true)),
        ]
        .spacing(8);

        let body = column![
            text("Equalizer & Spatial Sound").size(16),
            row1,
            row2,
            container(
                column![
                    text("Custom EQ").size(13).color(p.text_muted),
                    sliders_col,
                    custom_actions,
                ]
                .spacing(10),
            )
            .padding(14)
            .width(Length::Fill)
            .style(move |_| theme::subcard_style(p)),
        ]
        .spacing(12);

        container(body)
            .padding(20)
            .width(Length::Fill)
            .style(move |_| theme::card_style(p))
            .into()
    }

    fn view_toggles_card(&self, p: theme::Palette) -> Element<'_, Message> {
        let Some(model) = self.active_model() else {
            return container(Space::new()).into();
        };

        let mut col = column![text("Features").size(16)].spacing(12);
        for (key, spec) in &model.features.toggles {
            let is_on = self.state.toggles.get(key).copied().unwrap_or(false);
            let k = key.clone();
            let desc = if spec.description.is_empty() {
                None
            } else {
                Some(spec.description.as_str())
            };

            let mut label_col = column![text(&spec.label).size(14)].spacing(2);
            if let Some(d) = desc {
                label_col = label_col.push(text(d).size(11).color(p.text_muted));
            }

            let row_item = row![
                label_col.width(Length::Fill),
                toggler(is_on).on_toggle(move |val| Message::ToggleFeature(k.clone(), val)),
            ]
            .spacing(12)
            .align_y(Alignment::Center);

            col = col.push(
                container(row_item)
                    .padding([10, 14])
                    .width(Length::Fill)
                    .style(move |_| theme::subcard_style(p)),
            );
        }

        container(col)
            .padding(20)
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
                .padding([9, 12])
                .size(13),
            row![
                text(format!("{cur_bytes} / {max_bytes} bytes"))
                    .size(12)
                    .color(counter_color),
                Space::new().width(Length::Fill),
                button(text("Save Name").size(13))
                    .padding([7, 16])
                    .style(move |_, s| theme::primary_button(p, s))
                    .on_press_maybe((!over_limit && !self.rename_input.trim().is_empty()).then_some(Message::RenameSubmitted)),
            ]
            .align_y(Alignment::Center),
            text("Tip: Reconnect Bluetooth after renaming if Linux still shows the cached name.")
                .size(11)
                .color(p.text_muted),
        ]
        .spacing(10);

        container(body)
            .padding(20)
            .width(Length::Fill)
            .style(move |_| theme::card_style(p))
            .into()
    }
}
