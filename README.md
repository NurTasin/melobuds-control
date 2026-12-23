<div align="center">

<img src="assets/icons/png/melobuds-control-128.png" width="96" height="96" alt="MeloBuds Control icon" />

# MeloBuds Control

**Open-source, cross-platform desktop & CLI controller for QCY earbuds**
Built with Rust, [`btleplug`](https://github.com/deviceplug/btleplug), and [`iced`](https://github.com/iced-rs/iced) — driven by simple `<model>.yaml` definitions.

</div>

---

## Why This Exists

QCY's official companion app is mobile-only (and can be flaky on newer Android releases), leaving Linux/desktop users without a way to switch ANC modes, toggle LDAC, adjust EQ, or rename their earbuds.

MeloBuds Control communicates directly with the earbuds over Bluetooth Low Energy (GATT service `0xA001`) using a reverse-engineered protocol — no cloud account, no phone required.

## Features

- **Auto-connect splash screen** — connects immediately on launch with a smooth animated indicator and a **Try again** fallback if the buds aren't in range.
- **Unified hero device card** — shows **Left & Right earbuds** inside mirrored circular battery progress rings (smoothly colored **green → amber → red**), **Charging Case** battery, active ANC/EQ chips, chip ID, firmware version, and BLE address.
- **Noise Control (ANC & Transparency)** — Normal, Adaptive, Indoor (3 levels), Commuting (3 levels), Noisy (3 levels), Anti-Wind, and Transparency (levels 1–6).
- **Equalizer & Spatial Sound** — all 6 built-in presets (*Normal, Pop, Heavy Bass, Rock, Soft, Classic*), **Spatial Sound**, and a **custom 7-band EQ** (*250 Hz – 16 kHz*, `-10 dB` to `+10 dB`) with preview & save.
- **Device Toggles** — Wear Detection, Game Mode, Sleep Mode, **LDAC Codec**, and **Dual Device Connection** (handles mutual exclusion and automatic reconnect after the earbuds reboot).
- **Bluetooth Rename** — read and update the earbuds' broadcast name (up to 32 UTF-8 bytes).
- **Light & Dark themes** — custom rounded card UI with cohesive styling in both themes.
- **Model-driven via YAML** — add new QCY earbuds by dropping a `<model>.yaml` file into `./models/` or `~/.config/melobuds/models/` without recompiling.
- **Full CLI** — script or test every feature from the terminal, including raw hex command debugging.

## Supported Models

| Model | File | Chip | Status |
|---|---|---|---|
| **QCY MeloBuds Pro (HT08)** | [`models/qcy-ht08.yaml`](models/qcy-ht08.yaml) | `WQ00` | Verified on FW `2.0.6` (Linux / BlueZ) |

> Have another QCY model? See [Adding a New Model](#adding-a-new-model) and [`models/README.md`](models/README.md).

## Installation (Linux)

### One-line install from GitHub
```bash
curl -fsSL https://raw.githubusercontent.com/NurTasin/melobuds-control/refs/heads/main/install.sh | bash
```
If a prebuilt release tarball is available on GitHub Releases, it downloads that; otherwise it clones and builds from source with `cargo`.

Options:
- `--local` — build & install from the current repository directory
- `--from-source` — force cloning and building from source
- `--repo OWNER/REPO` — override the GitHub repository slug
- `--ref REF` — choose a branch or tag (default: `main`)
- `--prefix DIR` — install prefix (default: `~/.local`, no `sudo` required)
- `--uninstall` — remove installed binaries, icons, and desktop entry

### Build dependencies (when building from source)
Requires **Rust** (`rustup`) and BLE/GUI development libraries:

- **Fedora / RHEL (`dnf`):**
  ```bash
  sudo dnf install dbus-devel fontconfig-devel freetype-devel libxkbcommon-devel wayland-devel libX11-devel libXcursor-devel libXrandr-devel libXi-devel mesa-libEGL-devel
  ```
- **Ubuntu / Debian (`apt`):**
  ```bash
  sudo apt-get install build-essential pkg-config libdbus-1-dev libfontconfig1-dev libfreetype-dev libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev libegl-dev
  ```
- **Arch (`pacman`):**
  ```bash
  sudo pacman -S base-devel dbus fontconfig freetype2 libxkbcommon wayland libx11 libxcursor libxrandr libxi mesa
  ```

### Install from a local clone
```bash
git clone https://github.com/NurTasin/melobuds-control.git
cd melobuds-control
./install.sh --local
```

This installs:
- `~/.local/bin/melobuds-gui` — desktop application (searchable in your app drawer as **MeloBuds Control**)
- `~/.local/bin/melobuds` — CLI controller
- `~/.local/share/applications/melobuds-control.desktop` — freedesktop desktop entry
- `~/.local/share/icons/hicolor/.../apps/melobuds-control.{svg,png}` — scalable & raster icons

### Uninstall
```bash
./uninstall.sh
# or remotely:
bash <(curl -fsSL https://raw.githubusercontent.com/NurTasin/melobuds-control/refs/heads/main/install.sh) --uninstall
```

## CLI Usage

```bash
melobuds models                      # List built-in and user YAML models
melobuds scan                        # Scan for matching QCY earbuds
melobuds status                      # Show battery, FW, chip ID, ANC, EQ, and toggles

# Noise control
melobuds anc adaptive
melobuds anc indoor --level 2        # 0 = Light, 1 = Balanced, 2 = Deep
melobuds anc commuting --level 1
melobuds anc noisy --level 2
melobuds anc anti_wind
melobuds anc transparency --level 4  # 1..6
melobuds anc normal

# Toggles (ldac and dual_device reboot the earbuds and are mutually exclusive)
melobuds set wear_detection on
melobuds set game_mode on
melobuds set sleep_mode off
melobuds set ldac on
melobuds set dual_device on

# Equalizer & Spatial Sound
melobuds eq heavy_bass               # normal | pop | heavy_bass | rock | soft | classic | spatial
melobuds custom-eq 3,-3,2,7,-3,5,-2  # Add --preview to test without saving

# Rename device (max 32 UTF-8 bytes)
melobuds rename "My MeloBuds Pro"

# Send a raw protocol frame (debug / reverse engineering)
melobuds raw FF03FE0117
```

## Adding a New Model

Every model is defined by a single `<model>.yaml` file loaded from:
1. Built-in definitions bundled at compile time (`models/qcy-ht08.yaml`)
2. `./models/*.yaml` (relative to the working directory)
3. `~/.config/melobuds/models/*.yaml` (or OS equivalent)

Files on disk override built-in models with the same `id`. See [`models/README.md`](models/README.md) for the schema, and [`tools/parse_btsnoop.py`](tools/parse_btsnoop.py) to decode Android Bluetooth HCI snoop logs (`btsnoop_hci.log`).

## Development

```bash
cargo test --workspace       # Run protocol byte-for-byte unit tests
cargo run -p melobuds-gui    # Launch the desktop GUI
cargo run -p melobuds-cli -- status
```

### Repository Layout
```
├── assets/icons/            # App icon (scalable SVG + 64/128/256/512 PNG)
├── crates/
│   ├── melobuds-core/       # YAML model registry, protocol codec, btleplug BLE client
│   ├── melobuds-cli/        # CLI controller binary (`melobuds`)
│   └── melobuds-gui/        # iced 0.14 desktop GUI (`melobuds-gui`)
├── docs/protocol.md         # Concise wire protocol reference
├── models/                  # Model YAML definitions & guide
├── packaging/               # freedesktop .desktop entry
├── tools/parse_btsnoop.py   # Android btsnoop_hci.log parser
├── FINDINGS.md              # Detailed reverse-engineering notes
├── install.sh               # Local + GitHub one-line installer
└── uninstall.sh             # Clean uninstaller
```

## Cross-Platform Status

- **Linux (x86_64):** Built, tested, and verified on real hardware (Fedora 44 / Wayland / BlueZ).
- **macOS & Windows:** `btleplug` and `iced` support both natively; prebuilt packages can be built via native runners (e.g. GitHub Actions). Cross-compiling macOS from Linux isn't recommended due to CoreBluetooth/Metal SDK requirements.

## Disclaimer

This is an unofficial, community-made reverse-engineering project and is not affiliated with or endorsed by QCY (Dongguan Hele Electronics). Protocol behavior was verified on firmware `2.0.6` — use at your own risk.

## License

MIT
