"""Extract only bootstrap fixtures from an owned localhost 42.22.2 reference capture.

Uses the observed client/server wire, not a live endpoint or packet injection.
No login, chat, player profiles, or raw trace are written to the fixture directory.
The destination must be new and under the repo's ignored local/ directory.
"""

import argparse
import struct
from pathlib import Path

BUILD = "42.22.2"
MAX_RECORD = 65_507
MAX_BLOB = 52_428_800
CHUNK = 1024


def records(path, allow_live_tail=False):
    with path.open("rb") as file:
        if file.read(6) != b"PZDM\x01\x00":
            raise ValueError("not a v1 .pzdump")
        while raw := file.read(13):
            if allow_live_tail and len(raw) < 13:
                break
            _, direction, size = struct.unpack("<QBI", raw)
            if direction not in (0, 1) or size > MAX_RECORD:
                raise ValueError("invalid record")
            payload = file.read(size)
            if len(payload) != size:
                if allow_live_tail:
                    break
                raise ValueError("truncated record")
            yield direction, payload


def messages(path, allow_live_tail=False):
    splits = {}
    for direction, packet in records(path, allow_live_tail):
        if not packet or packet[0] & 0xE0 != 0x80:
            continue
        cursor = 4
        while cursor + 3 <= len(packet):
            flags, bits = struct.unpack_from(">BH", packet, cursor)
            reliability = flags >> 5
            cursor += 3
            cursor += 3 * (reliability in (2, 3, 4, 6, 7))
            cursor += 3 * (reliability in (1, 4))
            cursor += 4 * (reliability in (1, 3, 4, 7))
            fragmented = bool(flags & 0x10)
            if fragmented:
                count, part_id, index = struct.unpack_from(">IHI", packet, cursor)
                cursor += 10
                if not 0 <= index < count <= 256:
                    raise ValueError("invalid split metadata")
            size = (bits + 7) // 8
            message = packet[cursor:cursor + size]
            if len(message) != size:
                raise ValueError("truncated frame")
            cursor += size
            if fragmented:
                key = (direction, part_id)
                if key not in splits and len(splits) == 128:
                    del splits[next(iter(splits))]
                parts = splits.setdefault(key, {})
                parts[index] = message
                if len(parts) != count:
                    continue
                message = b"".join(parts[i] for i in range(count))
                del splits[key]
            if len(message) >= 3 and message[0] == 0x86:
                yield direction, int.from_bytes(message[1:3], "big"), message[3:]


def extract(path):
    spawns = []
    blobs = {}
    incoming = {}
    expected = None
    candidate = None
    for direction, packet, body in messages(path):
        if direction == 0 and packet == 0 and body.startswith(b"\x00\x01"):
            candidate = body
        if direction != 1:
            continue
        if packet == 0 and body == b"\x00\x01\x01\x01\x01" and candidate:
            expected = candidate
        if packet == 117 and body not in spawns:
            spawns.append(body)
        if packet == 43 and len(body) >= 2:
            kind, ident = body[:2]
            if ident > 5 or ident in blobs:
                continue
            if kind == 2:
                blobs[ident] = body[2:]
            if kind == 3 and len(body) >= 14:
                total, offset, size = struct.unpack_from(">III", body, 2)
                data = body[14:]
                if (
                    not 0 < total <= MAX_BLOB or offset >= total or offset % CHUNK
                    or size != min(CHUNK, total - offset) or size != len(data)
                ):
                    raise ValueError("invalid data fragment")
                ref_size, parts = incoming.setdefault(ident, (total, {}))
                if ref_size != total:
                    raise ValueError("inconsistent data length")
                parts[offset] = data
                if len(parts) == (total + CHUNK - 1) // CHUNK:
                    blobs[ident] = b"".join(parts[i] for i in range(0, total, CHUNK))
                    del incoming[ident]
        if expected and len(blobs) == 6 and spawns:
            return spawns, blobs, expected
    raise ValueError("capture lacks accepted checksums or complete spawn and RequestData records")



def extract_terrain(path):
    requests = {}
    compressed = {}
    inflight = {}
    static = {}
    for direction, packet, body in messages(path, allow_live_tail=True):
        if direction == 0 and packet == 41 and len(body) >= 4:
            count, = struct.unpack_from(">I", body)
            if count <= 128 and len(body) == 4 + count * 20:
                for request_id, x, y, _ in struct.iter_unpack(">iiiQ", body[4:]):
                    requests[request_id] = (x, y)
        elif direction == 1 and packet in (218, 294) and body:
            static.setdefault(packet, body)
        elif direction == 1 and packet == 40 and len(body) > 24:
            serial, count, index, total, offset, size = struct.unpack_from(">IIIIII", body)
            xy = requests.get(serial)
            if xy is None or xy in compressed:
                continue
            data = body[24:]
            if not 0 < total <= 196 * 1024 or not 0 <= index < count <= 256:
                continue
            if size != len(data) or offset + size > total:
                continue
            prev_total, prev_count, parts = inflight.setdefault(serial, (total, count, {}))
            if (prev_total, prev_count) != (total, count):
                continue
            parts[index] = (offset, data)
            if len(parts) == count:
                combined = bytearray()
                for start, part in sorted(parts.values()):
                    if len(combined) != start:
                        break
                    combined.extend(part)
                if len(combined) == total:
                    compressed[xy] = combined
                del inflight[serial]
        if direction == 0 and packet == 6:
            # Startup-world fixtures only. Do not export game activity after spawn.
            break
    return compressed, static


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("capture", type=Path)
    cli.add_argument("destination", type=Path)
    opts = cli.parse_args()
    local = (Path(__file__).resolve().parents[1] / "local").resolve()
    dst = opts.destination.resolve()
    if local not in dst.parents:
        cli.error("destination must be below local/")
    spawns, blobs, checksum = extract(opts.capture)
    terrain, services = extract_terrain(opts.capture)
    dst.mkdir()
    (dst / "version.txt").write_text(BUILD + "\n", encoding="ascii")
    (dst / "checksums.bin").write_bytes(checksum)
    for n, data in enumerate(spawns):
        (dst / f"spawn-{n}.bin").write_bytes(data)
    for ident, data in blobs.items():
        (dst / f"data-{ident}.bin").write_bytes(data)
    (dst / "chunks").mkdir()
    for (x, y), data in terrain.items():
        (dst / "chunks" / f"{x}_{y}.bin").write_bytes(data)
    for ident, data in services.items():
        (dst / f"service-{ident}.bin").write_bytes(data)
    print(f"Extracted {len(spawns)} spawn regions, {len(blobs)} data blobs and {len(terrain)} startup chunks")


if __name__ == "__main__":
    main()
