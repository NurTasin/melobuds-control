# MeloBuds Control

Cross-platform Rust controller for **QCY MeloBuds Pro (HT08)** and future YAML-defined QCY earbuds, built on **`btleplug`** (BLE GATT) and **`iced`** (modern desktop GUI with Light & Dark themes).

Protocol reverse-engineering notes are documented in [FINDINGS.md](FINDINGS.md) and [docs/protocol.md](docs/protocol.md).

## Workspace Structure

- **`models/qcy-ht08.yaml`** — Data-driven model definition (GATT UUIDs, command IDs, ANC modes/levels, EQ presets, toggles, rename limit). See [models/README.md](models/README.md) to add new models without recompiling.
- **`crates/melobuds-core`** — Pure protocol codec, YAML model registry, and async `btleplug` BLE client (strictly scoped to control service `0xA001`).
- **`crates/melobuds-cli`** — `melobuds` CLI for testing and scripting all controls.
- **`crates/melobuds-gui`** — `melobuds-gui` desktop app with Light/Dark theme switcher, battery cards, ANC/Transparency controls, EQ presets + custom 7-band EQ, feature toggles, and device rename.
- **`tools/parse_btsnoop.py`** — Helper script for parsing Android `btsnoop_hci.log` captures.

## Quickstart

### Build & test
```bash
cargo test -p melobuds-core
cargo build --workspace
```

### Run the GUI
```bash
cargo run -p melobuds-gui
```

### Run the CLI
```bash
cargo run -p melobuds-cli -- models
cargo run -p melobuds-cli -- scan
cargo run -p melobuds-cli -- status

# ANC / Transparency
cargo run -p melobuds-cli -- anc adaptive
cargo run -p melobuds-cli -- anc indoor --level 2
cargo run -p melobuds-cli -- anc transparency --level 4
cargo run -p melobuds-cli -- anc normal

# Toggles (ldac and dual_device reboot the earbuds and are mutually exclusive)
cargo run -p melobuds-cli -- set wear_detection on
cargo run -p melobuds-cli -- set game_mode on
cargo run -p melobuds-cli -- set sleep_mode off
cargo run -p melobuds-cli -- set ldac on
cargo run -p melobuds-cli -- set dual_device on

# Equalizer & Spatial Sound
cargo run -p melobuds-cli -- eq heavy_bass
cargo run -p melobuds-cli -- eq spatial
cargo run -p melobuds-cli -- custom-eq 3,-3,2,7,-3,5,-2

# Rename Bluetooth device (up to 32 UTF-8 bytes)
cargo run -p melobuds-cli -- rename "My MeloBuds Pro"
```

## Adding a New Model

Drop a `<model>.yaml` file into `./models/` or `~/.config/melobuds/models/` following [models/README.md](models/README.md). Both the CLI and GUI load it automatically at startup.
