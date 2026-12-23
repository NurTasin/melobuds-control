# QCY MeloBuds Pro (HT08) Protocol Specification

Captured from Xperia 10 V (`SOG11`, Android 15) running `com.qcymall.googleearphonesetup` against `QCY MeloBuds Pro` (`84:AC:60:BA:7C:BE` BR/EDR, `C4:AC:60:BA:7C:BF` BLE, chip ID `"WQ00"`, characteristic `0x0007` = `02 00 06 02 00 06`).

## Transport & GATT Layout

- **BLE Manufacturer IDs scanned by app:** `0x521C` (`21020`), `0x522C` (`21036`, prefix `47 7E`), `0x05D6` (`1494`).
- **Control Service UUID:** `0000a001-0000-1000-8000-00805f9b34fb` (`0xA001`)
  - *Important:* Service `0x7033` also exposes `0x1001`/`0x1002` — always select characteristics inside service `0xA001`.

| UUID | ATT Handle (this FW) | Props | Purpose |
|---|---|---|---|
| `0x1001` | `0x0015` | Write No Resp | Framed command TX |
| `0x1002` | `0x0017` | Read, Notify | Framed responses (Notify) & full TLV state snapshot (Read) |
| `0x0008` | `0x001E` | Read, Notify | Battery `[L, R, Case]` in `%` (e.g. `5D 5B 00` = 93%, 91%, 0%) |
| `0x000D` | `0x001A` | Read, Write | Touch/key mappings (20 bytes) |
| `0x000B` | `0x0021` | Read, Write | Unused in these captures |
| `0x0007` | `0x001C` | Read | Firmware versions (`02 00 06 02 00 06` → 2.0.6 / 2.0.6) |

## Framing

- **Command / Response frame:** `FF <len> <cmd> <paramLen> <params...>`
  - `<len>` = number of bytes after `<len>` (i.e. `2 + paramLen`).
  - No checksum or encryption observed.
- **Query command:** `FF 03 FE 01 <cmd>`
  - Response on `0x1002` Notify: `FF <len> <cmd> <paramLen> <params...>`
- **Full state snapshot:** Reading `0x1002` directly returns `FF <len>` followed by concatenated `<cmd> <paramLen> <params...>` TLVs.

## Feature Commands

### General Settings & Device Control

| Feature | Cmd | Query | Set / Action | Notes |
|---|---|---|---|---|
| **Wear Detection** | `0x2C` | `FF 03 FE 01 2C` → `FF 06 2C 04 <en> 01 01 <b3>` | OFF: `FF 05 2C 03 00 01 01`<br>ON: `FF 05 2C 03 01 01 01` | Initial snapshot `01 01 01 01`. Byte 3 changed `00` ↔ `A5` in one reply (likely status/sensor). |
| **Game Mode** | `0x09` | `FF 03 FE 01 09` → `FF 03 09 01 <val>` | ON: `FF 03 09 01 01`<br>OFF: `FF 03 09 01 02` | Echoes state back via Notify. |
| **Sleep Mode** | `0x10` | `FF 03 FE 01 10` → `FF 03 10 01 <val>` | ON: `FF 03 10 01 01`<br>OFF: `FF 03 10 01 02` | Initial value `00` (off/unset). No echo Notify. |
| **LDAC** | `0x23` | `FF 03 FE 01 23` → `FF 03 23 01 <val>` | ON: `FF 03 23 01 01`<br>OFF: `FF 03 23 01 02` | Reboots earbuds (`reason=0x15`, ~2–3s). Enabling LDAC emits `FF 03 24 01 00` (auto-disables Dual Device). |
| **Dual Device (Multipoint)** | `0x24` | `FF 03 FE 01 24` → `FF 03 24 01 <val>` | ON: `FF 03 24 01 01`<br>OFF: `FF 03 24 01 02` | Reboots earbuds (`reason=0x15`, ~2–3s). Mutually exclusive with LDAC. |
| **Device Rename** | `0x18` | `FF 03 FE 01 18` → `FF 22 18 20 <32B null-padded>` | `FF <2+N> 18 <N> <UTF-8 bytes>` | Verified with `"QCY-TEST-1"`: `FF 0C 18 0A 5143592D544553542D31`. Max 32 bytes inferred from query reply length. |
| **Find Headset** | *(none)* | — | Standard A2DP audio + AVRCP `SetAbsoluteVolume` ramp | Observed `AVDTP START` → AVRCP volume `0x40 → 0x44 → 0x48 → 0x4C` → `AVDTP SUSPEND`. No BLE command. |

### ANC & Transparency (`0x17`)

- **Query:** `FF 03 FE 01 17` → `FF 05 17 03 <mode> <submode> <level>`
- **Set:** `FF 05 17 03 <mode> <submode> <level>`
- Earbuds echo the new state via Notify on `0x1002` (~0.5s later), followed ~1.5–3s later by `FF 03 28 01 01`.

| Mode | Submode | Level | Hex Frame | Notes |
|---|---|---|---|---|
| **Normal (Off)** | `0x00` | `0x00` | `FF051703020000` | `mode = 0x02` |
| **Adaptive ANC** | `0x05` | `0x00` | `FF051703010500` | `mode = 0x01`, single level |
| **Indoor ANC** | `0x01` | `0x00`–`0x02` | `FF051703010100` / `01` / `02` | Levels 1–3 (`0x00`–`0x02`) |
| **Commuting ANC** | `0x02` | `0x00`–`0x02` | `FF051703010200` / `01` / `02` | Levels 1–3 (`0x00`–`0x02`) |
| **Noisy ANC** | `0x03` | `0x00`–`0x02` | `FF051703010300` / `01` / `02` | Levels 1–3 (`0x00`–`0x02`) |
| **Anti-wind ANC** | `0x04` | `0x00` | `FF051703010400` | Single level (app sent `00` three times) |
| **Transparency** | `0x01` | `0x02`, `0x04`, `0x05` observed | `FF051703030102` / `04` / `05` | `mode = 0x03` (levels likely 1–6: `0x01`–`0x06`, test bounds on hardware) |

### Equalizer & Spatial Sound (`0x22`)

- **Query:** `FF 03 FE 01 22` → 147-byte `0x22` response on `0x1002` Notify.
- **Set:** 147-byte frame: `FF 91 22 8F <presetId> 00 00 <20 × 7-byte biquad slots>`
- **7-byte slot format** (little-endian `<HhHB`):
  - `freq` (`uint16`): frequency in Hz
  - `gain` (`int16`): gain in `0.01 dB` (e.g., `-800` = `-8.00 dB`, `+400` = `+4.00 dB`)
  - `Q` (`uint16`): Q factor in `0.01` (e.g., `100` = `1.00`)
  - `type` (`uint8`): `0x00` = peaking filter, `0x04` = shelf/HPF (at 30 Hz), `0xFF` = user-EQ band (if `freq != 0`) or unused slot (if `freq == 0`)

**Preset IDs observed:**
- `0x01`: Normal / Default
- `0x02`: Pop
- `0x03`: Heavy Bass
- `0x04`: Rock
- `0x05`: Soft
- `0x06`: Classic
- `0x0A`: Spatial Sound *(same 6 biquad bands as `0x01` Normal; firmware enables spatial DSP based on ID `0x0A`!)*
- `0x80`: Custom EQ live preview (sent while dragging sliders)
- `0x81`: Custom EQ saved slot *(note: the custom name `"test"` is **not** sent to the earbuds — stored app-side only!)*
  - User slider bands in slots 0–6 use `250, 500, 1000, 2000, 4000, 8000, 16000 Hz`, `Q = 1.00`, `type = 0xFF`, followed by the base voicing curve (in our capture, `0x06 Classic` was appended into slots 7–12).

**Exact preset hex payloads (captured verbatim):**
- `0x01` Normal: `FF91228F0100001E000000460004DC00E0FC640000840338FF960000F00A9001640000E02E2C01500000B414D4FEC80000000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF`
- `0x02` Pop: `FF91228F0200001E000000280004DC00E0FC640000F00A5E01640000E02E2C01500000B414D4FEC800003C00D4FE320000000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF`
- `0x03` Heavy Bass: `FF91228F0300001E000000460004DC00E0FC640000F00A6400640000E02E2003500000B4140CFEC800003C00F4013C0000000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF`
- `0x04` Rock: `FF91228F0400001E000000460004DC0018FC640000F00AC800640000E02E2C01500000B4149CFFC800003C002C013C0000000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF`
- `0x05` Soft: `FF91228F0500001E000000280004DC00E0FC640000F00A6400640000E02E6400500000B414D4FEC800003C0038FF320000000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF`
- `0x06` Classic: `FF91228F0600001E000000460004DC000CFE640000F00A6400640000E02E6400500000B4140CFEC800003C00C8003C0000000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF`
- `0x0A` Spatial Sound: `FF91228F0A00001E000000460004DC00E0FC640000840338FF960000F00A9001640000E02E2C01500000B414D4FEC80000000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF`

## Unconfirmed / Miscellaneous Observed Commands

- `0x0F`: `FF 06 0F 04 6B 2B 75 CC` — sent once right before entering the custom EQ editor (`0x80`). Purpose unconfirmed; test whether custom EQ works without it.
- `0x14`: polled every 60s (`FF 03 FE 01 14` → `FF 06 14 04 FF FF 00 00`).
- `0x16`: `32` (`50` decimal).
- `0x19`: `57 51 30 30` (`"WQ00"`, chipset ID).
- `0x1D`: `08 0F`.
- `0x1F`: `05 00`.
- `0x04`: `02`.
- `0x28`: `01` (spontaneous Notify ~1.5–3s after ANC/mode changes).
- `0x20`, `0x44`: queried during init, no reply observed.
