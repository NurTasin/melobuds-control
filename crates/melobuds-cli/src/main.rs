use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use clap::{Parser, Subcommand};
use melobuds_core::{EarbudsClient, ModelRegistry};

#[derive(Parser)]
#[command(
    name = "melobuds",
    version,
    about = "Cross-platform CLI controller for QCY earbuds (YAML model-driven)"
)]
struct Cli {
    /// Restrict matching to a specific model ID from models/*.yaml
    #[arg(short, long, global = true)]
    model: Option<String>,

    /// BLE scan timeout in seconds
    #[arg(short, long, global = true, default_value_t = 8)]
    timeout: u64,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// List loaded model definitions (built-in and disk YAML overrides)
    Models,
    /// Scan for matching QCY earbuds over BLE
    Scan,
    /// Connect and print current battery, firmware, ANC, EQ, and toggles
    Status,
    /// Set ANC / Transparency mode (e.g. normal, adaptive, indoor, commuting, noisy, anti_wind, transparency)
    Anc {
        mode: String,
        #[arg(short, long)]
        level: Option<u8>,
    },
    /// Set a model toggle (e.g. wear_detection, game_mode, sleep_mode, ldac, dual_device)
    Set {
        feature: String,
        /// on | off | true | false | 1 | 0
        value: String,
    },
    /// Set an EQ preset (e.g. normal, pop, heavy_bass, rock, soft, classic, spatial)
    Eq { preset: String },
    /// Set custom EQ band gains in dB (comma-separated, e.g. 3,-3,2,7,-3,5,-2)
    CustomEq {
        #[arg(value_delimiter = ',', allow_hyphen_values = true)]
        gains: Vec<f32>,
        /// Send as live preview instead of saving to the custom slot
        #[arg(long)]
        preview: bool,
    },
    /// Change the Bluetooth device name (up to model max_bytes UTF-8)
    Rename { name: String },
    /// Send a raw hex frame to characteristic 0x1001 and print replies
    Raw { hex: String },
}

fn parse_bool(s: &str) -> Result<bool> {
    match s.to_ascii_lowercase().as_str() {
        "on" | "true" | "1" | "enable" | "enabled" => Ok(true),
        "off" | "false" | "0" | "disable" | "disabled" => Ok(false),
        _ => Err(anyhow!("invalid toggle value '{s}' (use on/off)")),
    }
}

fn parse_hex(s: &str) -> Result<Vec<u8>> {
    let clean: String = s.chars().filter(|c| !c.is_whitespace() && *c != ':').collect();
    if clean.len() % 2 != 0 {
        return Err(anyhow!("hex string must have an even number of digits"));
    }
    (0..clean.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&clean[i..i + 2], 16).context("invalid hex byte"))
        .collect()
}

fn fmt_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let registry = ModelRegistry::load_default();
    let timeout = Duration::from_secs(cli.timeout);

    match cli.command {
        Commands::Models => {
            println!("Search dirs:");
            for dir in ModelRegistry::search_dirs() {
                println!("  {}", dir.display());
            }
            println!("\nLoaded models:");
            for m in registry.all() {
                let src = registry.source(&m.id).unwrap_or("unknown");
                println!(
                    "  {:<12} {:<22} chip={:<6} source={src}",
                    m.id,
                    m.name,
                    m.chip_id.as_deref().unwrap_or("-"),
                );
            }
        }
        Commands::Scan => {
            println!("Scanning for QCY earbuds ({}s)...", cli.timeout);
            let found = EarbudsClient::scan(&registry, timeout).await?;
            if found.is_empty() {
                println!("No matching devices found.");
            } else {
                for d in found {
                    println!(
                        "  {} | {} | model={} | rssi={}",
                        d.address,
                        d.name.as_deref().unwrap_or("(unnamed)"),
                        d.model_id,
                        d.rssi
                            .map(|r| format!("{r} dBm"))
                            .unwrap_or_else(|| "?".into()),
                    );
                }
            }
        }
        Commands::Status => {
            let client =
                EarbudsClient::scan_and_connect(&registry, cli.model.as_deref(), timeout).await?;
            let state = client.state().await;
            let model = client.model();
            println!("{} ({})", model.name, client.address());
            if let Some(name) = &state.device_name {
                println!("  Name:      {name}");
            }
            if let Some(chip) = &state.chip_id {
                println!("  Chip ID:   {chip}");
            }
            if let Some(fw) = &state.firmware {
                println!("  Firmware:  {fw}");
            }
            if let Some(bat) = state.battery {
                println!("  Battery:   L {}%  |  R {}%  |  Case {}%", bat.left, bat.right, bat.case);
            }
            if let Some(anc) = &state.anc {
                let label = anc
                    .mode_id
                    .as_deref()
                    .and_then(|id| model.find_anc_mode(id))
                    .map(|m| {
                        if m.levels.len() > 1 {
                            format!("{} ({})", m.label, m.level_label(anc.level))
                        } else {
                            m.label.clone()
                        }
                    })
                    .unwrap_or_else(|| {
                        format!("unknown (0x{:02X}/0x{:02X}/0x{:02X})", anc.mode, anc.submode, anc.level)
                    });
                println!("  ANC Mode:  {label}");
            }
            if let Some(eq) = &state.eq {
                let eq_label = eq
                    .preset_key
                    .as_deref()
                    .and_then(|k| model.find_eq_preset_by_key(k))
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| {
                        if let Some(gains) = &eq.custom_gains_db {
                            format!("Custom ({gains:?})")
                        } else {
                            format!("Preset 0x{:02X}", eq.preset_id)
                        }
                    });
                println!("  EQ:        {eq_label}");
            }
            if !model.features.toggles.is_empty() {
                println!("  Toggles:");
                for (key, spec) in &model.features.toggles {
                    let val = match state.toggles.get(key) {
                        Some(true) => "ON",
                        Some(false) => "OFF",
                        None => "unknown",
                    };
                    println!("    {:<16} {:<8} ({})", key, val, spec.label);
                }
            }
            client.disconnect().await?;
        }
        Commands::Anc { mode, level } => {
            let client =
                EarbudsClient::scan_and_connect(&registry, cli.model.as_deref(), timeout).await?;
            client.set_anc(&mode, level).await?;
            tokio::time::sleep(Duration::from_millis(600)).await;
            println!("Set ANC mode to '{mode}' (level={level:?}).");
            client.disconnect().await?;
        }
        Commands::Set { feature, value } => {
            let enabled = parse_bool(&value)?;
            let client =
                EarbudsClient::scan_and_connect(&registry, cli.model.as_deref(), timeout).await?;
            let reboots = client.set_toggle(&feature, enabled).await?;
            tokio::time::sleep(Duration::from_millis(400)).await;
            println!(
                "Set '{feature}' to {}.{}",
                if enabled { "ON" } else { "OFF" },
                if reboots {
                    " (earbuds will reboot and reconnect in ~2-3s)"
                } else {
                    ""
                }
            );
            client.disconnect().await?;
        }
        Commands::Eq { preset } => {
            let client =
                EarbudsClient::scan_and_connect(&registry, cli.model.as_deref(), timeout).await?;
            client.set_eq_preset(&preset).await?;
            tokio::time::sleep(Duration::from_millis(300)).await;
            println!("Set EQ preset to '{preset}'.");
            client.disconnect().await?;
        }
        Commands::CustomEq { gains, preview } => {
            let client =
                EarbudsClient::scan_and_connect(&registry, cli.model.as_deref(), timeout).await?;
            client.set_custom_eq(&gains, !preview).await?;
            tokio::time::sleep(Duration::from_millis(300)).await;
            println!(
                "{} custom EQ: {gains:?}",
                if preview { "Previewed" } else { "Saved" }
            );
            client.disconnect().await?;
        }
        Commands::Rename { name } => {
            let client =
                EarbudsClient::scan_and_connect(&registry, cli.model.as_deref(), timeout).await?;
            client.rename(&name).await?;
            tokio::time::sleep(Duration::from_millis(300)).await;
            println!("Renamed device to '{name}'.");
            client.disconnect().await?;
        }
        Commands::Raw { hex } => {
            let bytes = parse_hex(&hex)?;
            let client =
                EarbudsClient::scan_and_connect(&registry, cli.model.as_deref(), timeout).await?;
            let mut rx = client.subscribe();
            client.write_raw(&bytes).await?;
            println!("TX: {}", fmt_hex(&bytes));
            let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
            loop {
                match tokio::time::timeout_at(deadline, rx.recv()).await {
                    Ok(Ok(melobuds_core::ClientEvent::RawFrame(f))) => {
                        if let Ok(raw) = f.encode(client.model().protocol.header) {
                            println!("RX: {}", fmt_hex(&raw));
                        }
                    }
                    Ok(Ok(_)) => continue,
                    _ => break,
                }
            }
            client.disconnect().await?;
        }
    }

    Ok(())
}
