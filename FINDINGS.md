# QCY MeloBuds Pro (HT08) Reverse-Engineering Findings

This document consolidates every verified finding from our reverse-engineering sessions on the **QCY MeloBuds Pro (HT08)** before starting the Rust desktop/CLI implementation. For the compact wire-level cheat sheet, see [docs/protocol.md](docs/protocol.md).

---

## 1. Capture Environment & Device Details

| Field | Value |
|---|---|
| Capture phone | Sony Xperia 10 V (`SOG11`, `SOG11_jp_kdi`), Android 15 (`68.2.A.3.123`) |
| Official companion app | `com.qcymall.googleearphonesetup` |
| Earbuds model | QCY MeloBuds Pro (HT08) |
| Classic BT (BR/EDR) MAC | `84:AC:60:BA:7C:BE` (CoD `0x248404`) |
| BLE MAC | `C4:AC:60:BA:7C:BF` *(Classic MAC with first byte `+0x40`, last byte `+0x01`)* |
| Initial Bluetooth name | `Tasin's Melobuds Pro` |
| Chipset ID (cmd `0x19`) | `"WQ00"` (`57 51 30 30`, Wuqi chipset) |
| Firmware version (char `0x0007`) | `02 00 06 02 00 06` (`2.0.6` L / `2.0.6` R) |
| BLE Manufacturer IDs scanned by app | `0x521C` (`21020`), `0x522C` (`21036`, data prefix `47 7E`), `0x05D6` (`1494`) |

### Capture Notes (What Worked)
- Android 15 requires **toggling Bluetooth OFF and back ON** after enabling *Developer Options → Enable Bluetooth HCI snoop log* before recording begins. Verify via `adb shell dumpsys bluetooth_manager | grep sSnoopLog` that `sSnoopLogSettingAtEnable = FULL` (not `EMPTY` or `FILTERED`).
- Direct `adb pull /data/misc/bluetooth/logs/btsnoop_hci.log` is blocked by SELinux on unrooted Android 15; pulling via `adb bugreport` extracts `FS/data/misc/bluetooth/logs/btsnoop_hci.log` cleanly.
- The QCY Android app also logs raw GATT reads/writes/notifications under the `QCYCmdManager` logcat tag (plus `ANCWatch` and `EQTestLog`), which makes correlating UI actions with packet bytes easy.
- **Timestamp quirk:** Android wrote local wall-clock time (`+06:00`) directly into the `btsnoop` timestamp field, so [tools/parse_btsnoop.py](tools/parse_btsnoop.py) formats timestamps using `timezone.utc` to match wall-clock time.

### Captured Artifacts
- `captures/bugreport_session1.zip` / `captures/session1/btsnoop_hci.log` (136 KB, 3,323 HCI packets) + `captures/logcat_session1.txt` — Wear Detection, Game Mode, Sleep Mode, LDAC, Dual Device, Find Headset, Rename.
- `captures/bugreport_session2.zip` / `captures/session2/btsnoop_hci.log` + `captures/session2/parsed.txt` + `captures/logcat_session2.txt` — ANC modes & levels, Transparency & levels, EQ presets, Custom EQ, Spatial Sound.

---

## 2. BLE GATT Layout

Full service table discovered on `C4:AC:60:BA:7C:BF` (negotiated ATT MTU: `517`):

| Service UUID | Handle Range | Notes |
|---|---|---|
| `0x1800` | `0x0001`–`0x0003` | Generic Access (`0x2A00` Device Name) |
| `0x1801` | `0x0004`–`0x0007` | Generic Attribute (`0x2A05` Service Changed) |
| `0x7033` | `0x0008`–`0x0012` | Secondary/OTA service (also exposes `0x1001`/`0x1002` and `0x2001`/`0x2002`) |
| **`0xA001`** | **`0x0013`–`0x0021`** | **QCY Control Service (`0000a001-0000-1000-8000-00805f9b34fb`)** |

> **Important implementation detail:** Both service `0x7033` and service `0xA001` contain characteristics with short UUIDs `0x1001` and `0x1002`. Always resolve characteristics **scoped to service `0xA001`**, never by characteristic UUID alone.

### Characteristics in Control Service `0xA001`

| Short UUID | ATT Value Handle | CCCD | Properties | Purpose |
|---|---|---|---|---|
| `0x1001` | `0x0015` | — | Write Without Response (`0x04`) | Framed command TX |
| `0x1002` | `0x0017` | `0x0018` | Read, Notify (`0x12`) | Framed Notify responses & full TLV state snapshot (Read) |
| `0x000D` | `0x001A` | — | Read, Write (`0x06`) | Touch/key mappings (20 bytes; observed `0100020003010401050406030700080000000000`) |
| `0x0007` | `0x001C` | — | Read (`0x02`) | Firmware version (`02 00 06 02 00 06` → `2.0.6` / `2.0.6`) |
| `0x0008` | `0x001E` | `0x001F` | Read, Notify (`0x12`) | Battery `[Left, Right, Case]` in percent (`5D 5B 00` = L 93%, R 91%, Case 0%) |
| `0x000B` | `0x0021` | — | Read, Write (`0x06`) | Unused in Sessions 1 & 2 |

### Initialization Sequence Observed From Official App
1. Exchange MTU (requested `517` — needed so 147-byte EQ frames fit in a single ATT Write Command!).
2. Subscribe to notifications on `0x1002` (`0xA001`) and `0x0008` (CCCD write `0x0100`).
3. Read `0x0008` (battery), `0x000D` (key mappings), `0x1002` (full TLV state snapshot), `0x0007` (firmware).
4. Query individual commands as needed using `FF 03 FE 01 <cmd>`.

---

## 3. Packet Framing

- **No encryption, no sequence counter, no checksum.**
- **Frame:** `FF <len> <cmd> <paramLen> <params...>`
  - `len` = total bytes following `<len>` = `2 + paramLen`.
  - Total packet size = `4 + paramLen` bytes.
- **Query frame:** `FF 03 FE 01 <cmd>`
  - Earbuds respond on `0x1002` Notify with `FF <len> <cmd> <paramLen> <params...>`.
- **Full state snapshot (Read `0x1002`):**
  - `FF <len>` followed by concatenated `<cmd> <paramLen> <params...>` TLV records.
  - Example (50 bytes): `FF30 2C0401010101 08034C4C0F 090102 1703010500 100100 160132 040102 230100 240100 1F020500 1D02080F 190457513030`
    - `0x2C`: Wear Detection (`01 01 01 01`)
    - `0x08`: Battery (`4C 4C 0F` = 76%, 76%, 15% — or cached/last-case reading; live `0x0008` char read gave `5B 5A 00`)
    - `0x09`: Game Mode (`02` = OFF)
    - `0x17`: ANC/Transparency (`01 05 00` = Adaptive ANC)
    - `0x10`: Sleep Mode (`00` = OFF/unset)
    - `0x16`: `32` (`50` decimal, unconfirmed)
    - `0x04`: `02` (unconfirmed)
    - `0x23`: LDAC (`00` = OFF, `01` = ON)
    - `0x24`: Dual Device (`00` = OFF, `01` = ON)
    - `0x1F`: `05 00` (unconfirmed)
    - `0x1D`: `08 0F` (unconfirmed)
    - `0x19`: Chip ID (`57 51 30 30` = `"WQ00"`)

---

## 4. Complete Verified Command Reference

### 4.1 General Settings & Device Control

| Feature | Cmd | Query Response | Set Command | Behavior / Side Effects |
|---|---|---|---|---|
| **Wear Detection** | `0x2C` | `FF 06 2C 04 <en> 01 01 <b3>` | OFF: `FF 05 2C 03 00 01 01`<br>ON: `FF 05 2C 03 01 01 01` | Initial snapshot was `01 01 01 01`. Byte 3 in query reply was `00` or `A5` (likely sensor/wear status). |
| **Game Mode** | `0x09` | `FF 03 09 01 <val>` | ON: `FF 03 09 01 01`<br>OFF: `FF 03 09 01 02` | Echoes new state via Notify on `0x1002`. |
| **Sleep Mode** | `0x10` | `FF 03 10 01 <val>` | ON: `FF 03 10 01 01`<br>OFF: `FF 03 10 01 02` | Initial value `00` (off/unset). No echo Notify observed. |
| **LDAC** | `0x23` | `FF 03 23 01 <val>` | ON: `FF 03 23 01 01`<br>OFF: `FF 03 23 01 02` | Triggers **disconnect (`HCI reason 0x15`) & reboot** (~2–3s). Enabling LDAC automatically emits `FF 03 24 01 00` (turns **Dual Device** off). |
| **Dual Device (Multipoint)** | `0x24` | `FF 03 24 01 <val>` | ON: `FF 03 24 01 01`<br>OFF: `FF 03 24 01 02` | Triggers **disconnect (`HCI reason 0x15`) & reboot** (~2–3s). **Mutually exclusive with LDAC.** |
| **Bluetooth Rename** | `0x18` | `FF 22 18 20 <32B null-padded UTF-8>` | `FF <2+N> 18 <N> <UTF-8 bytes>` | Verified with `"QCY-TEST-1"` (`FF 0C 18 0A 5143592D544553542D31`). Max 32 bytes inferred from query reply length. |
| **Find Headset** | *(none)* | — | Standard A2DP audio + AVRCP `SetAbsoluteVolume` ramp | **No BLE command!** Over Classic BT: `AVDTP START` → AVRCP volume `0x40 → 0x44 → 0x48 → 0x4C` (~2s steps) → `AVDTP SUSPEND`. |

### 4.2 ANC & Transparency (`0x17`)

- Frame: `FF 05 17 03 <mode> <submode> <level>`
- Earbuds echo the new state via Notify on `0x1002` ~0.5s later, then emit `FF 03 28 01 01` ~1.5–3s later.

| Mode | `mode` | `submode` | `level` | Exact Hex Frame(s) |
|---|---|---|---|---|
| **Normal (Off)** | `0x02` | `0x00` | `0x00` | `FF051703020000` |
| **Adaptive ANC** | `0x01` | `0x05` | `0x00` | `FF051703010500` |
| **Indoor ANC** | `0x01` | `0x01` | `0x00`–`0x02` | `FF051703010100`, `01`, `02` |
| **Commuting ANC** | `0x01` | `0x02` | `0x00`–`0x02` | `FF051703010200`, `01`, `02` |
| **Noisy ANC** | `0x01` | `0x03` | `0x00`–`0x02` | `FF051703010300`, `01`, `02` |
| **Anti-wind ANC** | `0x01` | `0x04` | `0x00` | `FF051703010400` *(single level)* |
| **Transparency** | `0x03` | `0x01` | `0x02`, `0x04`, `0x05` observed | `FF051703030102`, `04`, `05` *(likely 1–6: `0x01`–`0x06`; verify bounds on hardware)* |

### 4.3 Equalizer & Spatial Sound (`0x22`)

- **Frame length:** 147 bytes (requires BLE MTU ≥ 150; `517` negotiated in capture).
- **Layout:** `FF 91 22 8F <presetId> 00 00 <20 × 7-byte biquad slots>`
- **Biquad slot (7 bytes, little-endian `<HhHB`):**
  - `freq`: `uint16` Hz
  - `gain`: `int16` in `0.01 dB` (e.g., `-800` = `-8.00 dB`, `+400` = `+4.00 dB`)
  - `q`: `uint16` in `0.01` (e.g., `100` = `1.00`)
  - `ftype`: `uint8` (`0x00` = peaking filter, `0x04` = shelf/HPF at 30 Hz, `0xFF` = user-slider band when `freq != 0` or unused slot when `freq == 0`)

#### Decoded Presets

| Preset ID | Name | Active Biquad Bands (`freq Hz / gain dB / Q / type`) |
|---|---|---|
| `0x01` | **Normal / Default** | 30 / 0.00 / 0.70 / `04`, 220 / -8.00 / 1.00 / `00`, 900 / -2.00 / 1.50 / `00`, 2800 / +4.00 / 1.00 / `00`, 12000 / +3.00 / 0.80 / `00`, 5300 / -3.00 / 2.00 / `00` |
| `0x02` | **Pop** | 30 / 0.00 / 0.40 / `04`, 220 / -8.00 / 1.00 / `00`, 2800 / +3.50 / 1.00 / `00`, 12000 / +3.00 / 0.80 / `00`, 5300 / -3.00 / 2.00 / `00`, 60 / -3.00 / 0.50 / `00` |
| `0x03` | **Heavy Bass** | 30 / 0.00 / 0.70 / `04`, 220 / -8.00 / 1.00 / `00`, 2800 / +1.00 / 1.00 / `00`, 12000 / +8.00 / 0.80 / `00`, 5300 / -5.00 / 2.00 / `00`, 60 / +5.00 / 0.60 / `00` |
| `0x04` | **Rock** | 30 / 0.00 / 0.70 / `04`, 220 / -10.00 / 1.00 / `00`, 2800 / +2.00 / 1.00 / `00`, 12000 / +3.00 / 0.80 / `00`, 5300 / -1.00 / 2.00 / `00`, 60 / +3.00 / 0.60 / `00` |
| `0x05` | **Soft** | 30 / 0.00 / 0.40 / `04`, 220 / -8.00 / 1.00 / `00`, 2800 / +1.00 / 1.00 / `00`, 12000 / +1.00 / 0.80 / `00`, 5300 / -3.00 / 2.00 / `00`, 60 / -2.00 / 0.50 / `00` |
| `0x06` | **Classic** | 30 / 0.00 / 0.70 / `04`, 220 / -5.00 / 1.00 / `00`, 2800 / +1.00 / 1.00 / `00`, 12000 / +1.00 / 0.80 / `00`, 5300 / -5.00 / 2.00 / `00`, 60 / +2.00 / 0.60 / `00` |
| `0x0A` | **Spatial Sound** | Identical bands to `0x01` Normal — preset ID `0x0A` activates spatial DSP on the earbuds |
| `0x80` | **Custom (preview)** | Sent live as each slider is dragged |
| `0x81` | **Custom (saved)** | Slots 0–6 hold 7 user bands (`250, 500, 1000, 2000, 4000, 8000, 16000 Hz`, `Q = 1.00`, `type = 0xFF`), followed by the base voicing bands (e.g., `0x06 Classic` in our capture). **The preset name (`"test"`) is never sent to the buds** — it is stored locally in the app. |

#### Verbatim Preset Hex Frames
- `0x01` Normal: `FF91228F0100001E000000460004DC00E0FC640000840338FF960000F00A9001640000E02E2C01500000B414D4FEC80000000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF`
- `0x02` Pop: `FF91228F0200001E000000280004DC00E0FC640000F00A5E01640000E02E2C01500000B414D4FEC800003C00D4FE320000000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF`
- `0x03` Heavy Bass: `FF91228F0300001E000000460004DC00E0FC640000F00A6400640000E02E2003500000B4140CFEC800003C00F4013C0000000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF`
- `0x04` Rock: `FF91228F0400001E000000460004DC0018FC640000F00AC800640000E02E2C01500000B4149CFFC800003C002C013C0000000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF`
- `0x05` Soft: `FF91228F0500001E000000280004DC00E0FC640000F00A6400640000E02E6400500000B414D4FEC800003C0038FF320000000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF`
- `0x06` Classic: `FF91228F0600001E000000460004DC000CFE640000F00A6400640000E02E6400500000B4140CFEC800003C00C8003C0000000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF`
- `0x0A` Spatial Sound: `FF91228F0A00001E000000460004DC00E0FC640000840338FF960000F00A9001640000E02E2C01500000B414D4FEC80000000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF000000000000FF`

*(Also observed in `EQTestLog`: UUID list `0a, 01, 02, 03, 04, 05, 06, 81, ff` — `0xff` likely represents "none/unset".)*

---

## 5. Unconfirmed / Observed Commands & Edge Cases

- `0x0F`: `FF 06 0F 04 6B 2B 75 CC` — sent once immediately before opening the custom EQ editor (`0x80`). Test on hardware whether custom EQ (`0x80`/`0x81`) works without it.
- `0x14`: polled every 60s (`FF 03 FE 01 14` → `FF 06 14 04 FF FF 00 00`).
- `0x16`: `32` (`50` decimal).
- `0x1D`: `08 0F`.
- `0x1F`: `05 00`.
- `0x04`: `02`.
- `0x28`: `01` (spontaneous Notify ~1.5–3s after ANC/setting changes).
- `0x20`, `0x44`: queried during init, no reply observed.

### Known Hardware / Linux Behavior to Verify
1. **Transparency bounds:** confirm whether `level` accepts `0x00`–`0x05` or `0x01`–`0x06`.
2. **LDAC / Dual Device reboot:** client should gracefully handle disconnect (`reason 0x15`), wait ~2–4s, and reconnect automatically; UI should warn users about mutual exclusion.
3. **Rename caching on Linux:** after writing `0x18`, verify whether BlueZ updates the device name immediately or after disconnect/reconnect (`bluetoothctl remove` shouldn't be required, verify on hardware).
4. **Dual-connection BLE + A2DP on Linux:** confirm BlueZ allows writing to `0xA001`/`0x1001` while A2DP audio is actively streaming.
5. **Custom EQ base voicing:** test whether sending only the 7 user bands (slots 0–6) works, or if the 6 base voicing bands (slots 7–12) should always be appended.
6. **Custom EQ without `0x0F`:** test directly on hardware.

---

## 6. Rust Implementation Notes

- **Workspace layout:** split into a Cargo workspace:
  - `crates/melobuds-core`: pure protocol codec (frame encoder/decoder, TLV parser, ANC/EQ/rename types, preset tables) + async BLE transport via `btleplug` (uses BlueZ/D-Bus on Linux, plus works cross-platform on macOS/Windows later).
  - `crates/melobuds-cli`: fast CLI binary (`status`, `anc`, `transparency`, `eq`, `spatial`, `ldac`, `dual`, `wear`, `game`, `sleep`, `rename`, `find`).
  - `crates/melobuds-gui`: desktop UI (`egui`/`eframe`, `iced`, or `gtk4-rs` — see check of installed system libraries before picking).
- **Important `btleplug` / BlueZ details:**
  - Filter services explicitly for `0000a001-0000-1000-8000-00805f9b34fb` before selecting `0x1001` and `0x1002`.
  - Use `WriteType::WithoutResponse` on `0x1001`.
  - Verify negotiated MTU ≥ 150 before sending 147-byte `0x22` EQ frames (BlueZ negotiates max MTU automatically on connect).
