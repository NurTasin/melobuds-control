#!/usr/bin/env python3
"""Minimal btsnoop_hci.log parser focused on BLE ATT (GATT) & Classic BT events."""
import struct
import sys
import uuid
from datetime import datetime, timezone, timedelta

BTSNOOP_EPOCH_DELTA_US = 0x00DCDDB30F2F8000
LOCAL_TZ = timezone.utc  # Android btsnoop writes local wall-clock time as UTC epoch offset


def ts_to_str(ts_us: int) -> str:
    unix_us = ts_us - BTSNOOP_EPOCH_DELTA_US
    dt = datetime.fromtimestamp(unix_us / 1_000_000, tz=LOCAL_TZ)
    return dt.strftime("%H:%M:%S.%f")[:-3]


def fmt_uuid(b: bytes) -> str:
    if len(b) == 2:
        return f"0x{struct.unpack('<H', b)[0]:04x}"
    if len(b) == 16:
        # Little-endian ATT UUID bytes
        return str(uuid.UUID(bytes=b[::-1]))
    return b.hex()


def parse_btsnoop(path: str, show_all_att: bool = False):
    with open(path, "rb") as f:
        data = f.read()

    if data[:8] != b"btsnoop\x00":
        raise ValueError(f"Not a btsnoop file: {data[:8]!r}")
    version, datalink = struct.unpack(">II", data[8:16])
    print(f"btsnoop v{version}, datalink={datalink}, size={len(data)} bytes")

    offset = 16
    handle_buf: dict[tuple[int, int], bytearray] = {}  # (handle, direction) -> buf
    handle_expected: dict[tuple[int, int], int] = {}
    handle_uuid: dict[int, str] = {}  # ATT handle -> UUID
    pending_read_handle: dict[int, int] = {}  # conn_handle -> att_handle
    conn_addr: dict[int, str] = {}
    last_l2cap_cid: dict[int, int] = {}
    total_pkts = 0

    while offset + 24 <= len(data):
        orig_len, incl_len, flags, drops, ts_us = struct.unpack(
            ">IIIIQ", data[offset : offset + 24]
        )
        offset += 24
        pkt = data[offset : offset + incl_len]
        offset += incl_len
        total_pkts += 1
        if not pkt:
            continue

        is_recv = bool(flags & 1)  # 1 = controller -> host (RX), 0 = host -> controller (TX)
        is_cmd_evt = bool(flags & 2)
        direction = "RX" if is_recv else "TX"
        tstr = ts_to_str(ts_us)

        h4 = pkt[0]
        payload = pkt[1:]

        # HCI Events (0x04)
        if h4 == 0x04 and len(payload) >= 2:
            evt_code, plen = payload[0], payload[1]
            ev = payload[2 : 2 + plen]
            if evt_code == 0x03 and len(ev) >= 11:  # Connection Complete
                status = ev[0]
                chandle = struct.unpack("<H", ev[1:3])[0]
                addr = ":".join(f"{b:02X}" for b in ev[3:9][::-1])
                ltype = "SCO" if ev[9] == 0 else ("ACL" if ev[9] == 1 else str(ev[9]))
                conn_addr[chandle] = addr
                print(f"{tstr} [EVT] ConnComplete status={status} handle=0x{chandle:04x} addr={addr} type={ltype}")
            elif evt_code == 0x05 and len(ev) >= 4:  # Disconnection Complete
                status = ev[0]
                chandle = struct.unpack("<H", ev[1:3])[0]
                reason = ev[3]
                print(f"{tstr} [EVT] Disconnect handle=0x{chandle:04x} ({conn_addr.get(chandle, '?')}) reason=0x{reason:02x}")
            elif evt_code == 0x3E and len(ev) >= 1:  # LE Meta Event
                sub = ev[0]
                if sub in (0x01, 0x0A) and len(ev) >= 12:
                    status = ev[1]
                    chandle = struct.unpack("<H", ev[2:4])[0]
                    role = ev[4]
                    addr_type = ev[5]
                    addr = ":".join(f"{b:02X}" for b in ev[6:12][::-1])
                    conn_addr[chandle] = addr
                    print(f"{tstr} [EVT] LE_ConnComplete(sub=0x{sub:02x}) status={status} handle=0x{chandle:04x} role={role} addr={addr}")
            elif evt_code == 0x07 and len(ev) >= 8:  # Remote Name Request Complete
                status = ev[0]
                addr = ":".join(f"{b:02X}" for b in ev[1:7][::-1])
                name = ev[7:].split(b"\x00", 1)[0].decode("utf-8", errors="replace")
                print(f"{tstr} [EVT] RemoteName addr={addr} status={status} name={name!r}")
            continue

        # HCI ACL (0x02)
        if h4 == 0x02 and len(payload) >= 4:
            hdr, acl_len = struct.unpack("<HH", payload[:4])
            chandle = hdr & 0x0FFF
            pb = (hdr >> 12) & 0x03
            acl_data = payload[4 : 4 + acl_len]
            key = (chandle, is_recv)

            # For RX, pb==0x02 is start; for TX, pb==0x00 or pb==0x02 is start; pb==0x01 is continuation
            if pb in (0x00, 0x02):
                if len(acl_data) < 4:
                    continue
                l2cap_len, cid = struct.unpack("<HH", acl_data[:4])
                handle_buf[key] = bytearray(acl_data)
                handle_expected[key] = 4 + l2cap_len
            elif pb == 0x01:
                if key not in handle_buf:
                    continue
                handle_buf[key].extend(acl_data)
            else:
                continue

            if len(handle_buf[key]) < handle_expected[key]:
                continue

            l2cap_pkt = bytes(handle_buf.pop(key))
            l2cap_len, cid = struct.unpack("<HH", l2cap_pkt[:4])
            sdu = l2cap_pkt[4 : 4 + l2cap_len]

            # ATT (BLE GATT) CID 0x0004
            if cid == 0x0004 and sdu:
                op = sdu[0]
                if op == 0x09 and len(sdu) >= 2:  # Read By Type Response
                    entry_len = sdu[1]
                    pos = 2
                    while pos + entry_len <= len(sdu):
                        entry = sdu[pos : pos + entry_len]
                        pos += entry_len
                        if entry_len == 7:  # 16-bit characteristic declaration
                            decl_h, props, val_h, u16 = struct.unpack("<HBHH", entry)
                            handle_uuid[val_h] = f"0x{u16:04x}"
                            if show_all_att:
                                print(f"{tstr} [ATT {direction}] h=0x{chandle:04x} CharDecl decl=0x{decl_h:04x} val=0x{val_h:04x} props=0x{props:02x} uuid=0x{u16:04x}")
                        elif entry_len == 21:  # 128-bit characteristic declaration
                            decl_h, props, val_h = struct.unpack("<HBH", entry[:5])
                            u = fmt_uuid(entry[5:21])
                            handle_uuid[val_h] = u
                            if show_all_att:
                                print(f"{tstr} [ATT {direction}] h=0x{chandle:04x} CharDecl decl=0x{decl_h:04x} val=0x{val_h:04x} props=0x{props:02x} uuid={u}")
                elif op == 0x11 and len(sdu) >= 2:  # Read By Group Type Response
                    entry_len = sdu[1]
                    pos = 2
                    while pos + entry_len <= len(sdu):
                        entry = sdu[pos : pos + entry_len]
                        pos += entry_len
                        sh, eh = struct.unpack("<HH", entry[:4])
                        u = fmt_uuid(entry[4:])
                        if show_all_att:
                            print(f"{tstr} [ATT {direction}] h=0x{chandle:04x} Service 0x{sh:04x}-0x{eh:04x} uuid={u}")
                elif op == 0x05 and len(sdu) >= 2:  # Find Info Response
                    fmt = sdu[1]
                    step = 4 if fmt == 1 else 18
                    pos = 2
                    while pos + step <= len(sdu):
                        ah = struct.unpack("<H", sdu[pos : pos + 2])[0]
                        u = fmt_uuid(sdu[pos + 2 : pos + step])
                        if ah not in handle_uuid:
                            handle_uuid[ah] = u
                        pos += step
                elif op in (0x12, 0x52) and len(sdu) >= 3:  # Write Req / Write Cmd
                    ah = struct.unpack("<H", sdu[1:3])[0]
                    val = sdu[3:]
                    u = handle_uuid.get(ah, "?")
                    kind = "WriteReq" if op == 0x12 else "WriteCmd"
                    print(f"{tstr} [ATT {direction}] h=0x{chandle:04x} {kind:8s} att=0x{ah:04x} ({u}) len={len(val):3d} {val.hex().upper()}")
                elif op == 0x0A and len(sdu) >= 3:  # Read Request
                    ah = struct.unpack("<H", sdu[1:3])[0]
                    pending_read_handle[chandle] = ah
                    if show_all_att:
                        u = handle_uuid.get(ah, "?")
                        print(f"{tstr} [ATT {direction}] h=0x{chandle:04x} ReadReq  att=0x{ah:04x} ({u})")
                elif op == 0x0B:  # Read Response
                    ah = pending_read_handle.pop(chandle, None)
                    val = sdu[1:]
                    u = handle_uuid.get(ah, "?") if ah is not None else "?"
                    ah_s = f"0x{ah:04x}" if ah is not None else "?"
                    print(f"{tstr} [ATT {direction}] h=0x{chandle:04x} ReadRsp  att={ah_s} ({u}) len={len(val):3d} {val.hex().upper()}")
                elif op in (0x1B, 0x1D) and len(sdu) >= 3:  # Notify / Indicate
                    ah = struct.unpack("<H", sdu[1:3])[0]
                    val = sdu[3:]
                    u = handle_uuid.get(ah, "?")
                    kind = "Notify  " if op == 0x1B else "Indicate"
                    print(f"{tstr} [ATT {direction}] h=0x{chandle:04x} {kind} att=0x{ah:04x} ({u}) len={len(val):3d} {val.hex().upper()}")
                elif op == 0x03 and len(sdu) >= 2:  # Exchange MTU Response
                    mtu = struct.unpack("<H", sdu[1:3])[0]
                    print(f"{tstr} [ATT {direction}] h=0x{chandle:04x} MTU={mtu}")
                elif op == 0x01 and len(sdu) >= 5:  # Error Response
                    req_op, ah, err = struct.unpack("<BHB", sdu[1:5])
                    if show_all_att:
                        print(f"{tstr} [ATT {direction}] h=0x{chandle:04x} ErrorReq=0x{req_op:02x} att=0x{ah:04x} err=0x{err:02x}")
            elif cid >= 0x0040 and show_all_att:
                # Non-ATT dynamic L2CAP channel (Classic BT RFCOMM / AVDTP / AVCTP)
                print(f"{tstr} [L2CAP {direction}] h=0x{chandle:04x} cid=0x{cid:04x} len={len(sdu)} {sdu[:32].hex().upper()}")

    print(f"\nTotal HCI packets parsed: {total_pkts}")
    print("\nDiscovered ATT handles -> UUID:")
    for ah in sorted(handle_uuid):
        print(f"  0x{ah:04x}: {handle_uuid[ah]}")


if __name__ == "__main__":
    path = sys.argv[1]
    show_all = "--all" in sys.argv
    parse_btsnoop(path, show_all_att=show_all)
