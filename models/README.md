# Adding a New Earbud Model

Each supported earbud model is defined by a single `<model>.yaml` file in this directory (see [qcy-ht08.yaml](qcy-ht08.yaml) for a complete, verified example).

## Where Models Are Loaded From

At startup, `melobuds-core` loads:
1. Built-in models bundled at compile time (`models/qcy-ht08.yaml`).
2. Any `*.yaml` / `*.yml` files placed in `./models/` (relative to the working directory).
3. Any `*.yaml` / `*.yml` files placed in `~/.config/melobuds/models/` (Linux) or the OS config directory (`melobuds/models/`).

Files loaded from disk override built-in models with the same `id`, so you can add or tweak a model without recompiling.

## Required Sections

- **`id`, `name`, `vendor`, `model_code`, `chip_id`** — human/device identifiers (`chip_id` is matched against cmd `0x19` when present).
- **`match`** — BLE `manufacturer_ids` and fallback `name_prefixes`.
- **`gatt`** — service UUID (`0xA001` on QCY Wuqi buds) and characteristic UUIDs (`tx`, `rx`, `battery`, `firmware`, `keymap`). Characteristics are always resolved inside `gatt.service`.
- **`protocol`** — frame header (`0xFF`) and query command (`0xFE`).
- **`commands`** — command bytes for `anc`, `eq`, `rename`, `chip_id`, and optional `battery_poll_cmd`.
- **`features`** — optional `rename`, `find_headset`, and an ordered map of `toggles` (each specifying `cmd`, `on_value`, `off_value`, `extra_bytes`, `reboots`, and `exclusive_with`).
- **`anc_modes`** — ordered list of modes grouped into `off`, `anc`, or `transparency`, with their `mode`, `submode`, valid `levels`, `default_level`, and optional `level_labels`.
- **`eq`** — slot count, custom EQ IDs/frequencies/limits, and preset biquad band definitions.

## Quick Verification

After adding `models/<your-model>.yaml`:

```bash
cargo run -p melobuds-cli -- models
cargo run -p melobuds-cli -- status --model <your-model-id>
```
