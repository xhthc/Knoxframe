# Project Zomboid Build 42.22 Network & File Protocol Notes

Target baseline verified from local installation (`Build 42.22`, build version `2`, client version string `"42.22.2"`, git revision `3d39148846`, Steam buildid `26486631`).

## 1. Transport Layer (RakNet over UDP)

- Default game server UDP port: `16261` (secondary direct/query port `16262`).
- Offline RakNet magic (16 bytes):
  `00 FF FF 00 FE FE FE FE FD FD FD FD 12 34 56 78`
- Key RakNet message IDs used by Project Zomboid:
  - `0x00` (`0`) — `ID_CONNECTED_PING` (`ping_time: i64 BE`)
  - `0x01` (`1`) — `ID_UNCONNECTED_PING`
  - `0x03` (`3`) — `ID_CONNECTED_PONG` (`ping_time: i64 BE`, `pong_time: i64 BE`)
  - `0x05` (`5`) — `ID_OPEN_CONNECTION_REQUEST_1`
  - `0x06` (`6`) — `ID_OPEN_CONNECTION_REPLY_1`
  - `0x07` (`7`) — `ID_OPEN_CONNECTION_REQUEST_2`
  - `0x08` (`8`) — `ID_OPEN_CONNECTION_REPLY_2`
  - `0x09` (`9`) — `ID_CONNECTION_REQUEST` (`client_guid: u64 BE`, `time: i64 BE`, `use_security: u8`)
  - `0x10` (`16`) — `ID_CONNECTION_REQUEST_ACCEPTED` (`client_addr`, `system_index: u16 BE`, 10 internal addresses, `request_time: i64 BE`, `reply_time: i64 BE`)
  - `0x13` (`19`) — `ID_NEW_INCOMING_CONNECTION` (`server_addr`, 10 internal addresses, `request_time: i64 BE`, `reply_time: i64 BE`)
  - `0x15` (`21`) — `ID_DISCONNECTION_NOTIFICATION`
  - `0x16` (`22`) — `ID_CONNECTION_LOST`
  - `0x1C` (`28`) — `ID_UNCONNECTED_PONG`
  - `0x2C..0x2E` (`44..46`) — RakVoice channel control
  - `0x80..0x8F` — RakNet connected datagram (`FrameSet`, bit `0x80` set)
  - `0xC0` — `ACK`, `0xA0` — `NACK`
  - `0x86` (`134`) — `ID_USER_PACKET_ENUM` (every PZ application payload starts with this byte)

## 2. PZ Application Envelope & Primitives

Inside a decoded RakNet user message:

| Offset | Type | Endianness | Description |
| :--- | :--- | :--- | :--- |
| `0` | `u8` | — | `0x86` (`134`, `ID_USER_PACKET_ENUM`) |
| `1..3` | `u16` (`i16`) | Big-Endian | `PacketType` ordinal (`0..=302` in Build 42.22) |
| `3..` | bytes | Big-Endian | Packet-specific payload |

- Integers and floats use **Big-Endian** (`java.nio.ByteBuffer` default).
- Enums (`ByteBufferWriter.putEnum`) serialize as a single **`u8`** ordinal (`ordinal() & 0xFF`).
- `StringUTF` (`GameWindow$StringUTF`): `len: i16` BE (`<= 0` decodes to `""`), followed by `len` UTF-8 bytes.

## 3. Verified `-nosteam` Connection State Machine (Build 42.22)

```text
Client                                                    Server
  |--- UnconnectedPing (0x01) --------------------------->|
  |<-- UnconnectedPong (0x1C) ----------------------------|
  |--- OpenConnectionRequest1/2 (0x05 / 0x07) ----------->|
  |<-- OpenConnectionReply1/2 (0x06 / 0x08) --------------|
  |--- FrameSet(ID_CONNECTION_REQUEST 0x09) ------------->|
  |<-- FrameSet(ID_CONNECTION_REQUEST_ACCEPTED 0x10) -----|
  |--- FrameSet(ID_NEW_INCOMING_CONNECTION 0x13) -------->|
  |--- [Optional server-list query] Ping (116) ---------->|
  |<-- Ping reply (116: ip, players, max_players) --------|
  |--- Login (1: user, pass, version, auth_type) -------->|
  |<-- [On error] AccessDenied (102: reason) -------------|
  |<-- [On ok] SpawnRegion (117) * N ---------------------|
  |<-- RequestData (43: ConnectionDetails) ---------------|
  |--- [If chunked] RequestData PartDataACK (43) -------->|
  |--- LoginQueueRequest (2) ---------------------------->|
  |<-- LoginQueueRequest (2: ConnectionImmediate | Queue)-|
  |--- Checksum (0: pkt=1, lua/script/anim) ------------->|
  |<-- Checksum (0: pkt=1, ok_lua/ok_script/ok_anim) -----|
  |--- RequestData (43) chain:                            |
  |      ZombieOutfitDescriptors -> PlayerZombieDescriptors
  |      -> RadioData -> WorldMap ----------------------->|
  |--- RequestZipList (41: startup terrain) ------------->|
  |<-- SyncClock (106), then SentChunk (40) --------------|
 |--- CreatePlayer (5: slot, descriptor, visuals) ----->|
 |<-- CreatePlayer (5: slot, player record) -------------|
  |--- LoginQueueDone (3: loading_time_ms i64) ---------->|
  |<-- LoginQueueDone (3: 0i64) --------------------------|
  |--- TimeSync (100) ----------------------------------->|
 |--- PlayerConnect (6: index, range, extra_flags) ----->|
  |<-- TimeSync (100) ------------------------------------|
 |<-- InitPlayerChat (269), Join (270), Ready (277) -----|
 |<-- ConnectedPlayer (7), MetaData (110), Climate (191)-|
```

## 4. Verified Connection & Service Packet Layouts

### `Checksum` (ID `0`)
- Header: `pkt: i16` (`1=TotalChecksum`, `2=GroupChecksum`, `3=FileChecksums`, `4=Error`).
- `C->S` `pkt=1`: `lua_checksum: StringUTF`, `script_checksum: StringUTF`, `anim_checksum: StringUTF`.
- `S->C` `pkt=1`: `ok_lua: bool`, `ok_script: bool`, `ok_anim: bool`.
- `S->C` `pkt=2`: `group_index: i16`, `matched: bool`.
- `S->C` `pkt=3`: `group_index: i16`, `rel_path: StringUTF`, `reason: u8` (`1=Different`, `2=NotOnServer`, `3=NotOnClient`).
- `pkt=4`: `error: StringUTF`.

### `Login` (ID `1`)
- `username: StringUTF`, `password: StringUTF`, `client_version: StringUTF`, `auth_type: i32`.

### `LoginQueueRequest` / `QueuePacket` (ID `2`)
- `C->S`: ignored by server (trigger only; optionally `0u8`).
- `S->C`: `type: u8` (`0=None`, `1=ConnectionImmediate`, `2=PlaceInQueue`).
- When `PlaceInQueue (2)`, followed by:
  - `place_in_queue: u8`, `max_players: i16`, `count_players: i16`
  - 8× `i32` daily stats (`count_zombies`, `zombies_killed_by_fire`, `zombies_killed`, `zombified_players`, `players_killed_by_fire`, `players_killed_by_zombie`, `players_killed_by_player`, `burned_corpses`)
  - Time: `minutes: u8`, `hour: u8`, `day: u8`, `month: u8`, `year: i16`
  - Climate: `base_temp: f32`, `humidity: f32`, `rain: f32`, `windspeed_kph: f32`, `wind_angle_deg: f32`, `fog: f32`, `season_id: u8`, `moon: u8`.

### `LoginQueueDone` (ID `3`)
- `loading_time_ms: i64` (`C->S` reports client loading duration; `S->C` echoes `0i64`).

### `PlayerConnect` (ID `6`)
- `index: u8`, `range: u8`, `extra_info_flags: u8`.

### `RequestData` (ID `43`)
- `type: u8` (`0=None`, `1=Request`, `2=FullData`, `3=PartData`, `4=PartDataACK`).
- `id: u8` (`0=ConnectionDetails`, `1=ZombieOutfitDescriptors`, `2=PlayerZombieDescriptors`, `3=RadioData`, `4=WorldMap`, `5=PlayerVisited`).
- `FullData` (payload `< 1024` bytes): remaining bytes are the raw blob.
- `PartData` (payload `>= 1024` bytes): `total_size: i32`, `offset: i32`, `part_size: i32`, `bytes[part_size]`.
  - Server transmits `1024`-byte chunks in windows of `204,800` bytes (`200 KiB`), then waits for `PartDataACK` before sending the next window.

### `TimeSync` (ID `100`)
- `client_time: i64`, `server_time: i64` (nanoseconds).

### `AccessDenied` (ID `102`)
- `reason: StringUTF` (e.g. `ClientVersionMismatch##<client>##<server>`, `ServerFull`, `AlreadyConnected`, `Banned`, `AccessDenied`).

### `SyncClock` (ID `106`)
- Server to client, nine bytes in the stock 42.22.2 `-nosteam` trace. A one-byte
  `fast_forward` flag precedes the big-endian `time_of_day: f32` in hours and
  big-endian `nights_survived: i32`. The reference used RakNet Reliable (2),
  which has no order channel. The Rust server uses ReliableOrdered (3).
- The first 09:00 snapshot (fast-forward off, zero nights) arrived 1.992 s after
  the first `RequestZipList`, 14 ms before the first `SentChunk`, and 9.090 s
  before `PlayerConnect`. During steady play, snapshots arrived roughly every
  10 seconds and the hour advanced by about 0.044 per update, or about 90 real
  minutes per game day.
- Rust makes a loading session eligible for its first clock snapshot when it
  accepts a nonempty startup terrain request. It starts the shared clock at
  09:00 when the first eligible session is serviced, then sends at most one new
  snapshot per session every 10 real seconds across loading and play. A session
  that reaches `PlayerConnect` without a startup terrain request also receives
  the current time. Rust wraps to 00:00 and increments the night counter at midnight.
  The reference trace did not cross midnight.

#### Lighting during startup

- In the stock 42.22.2 `-nosteam` capture, `Weather` (188, 48 bytes) immediately
  preceded `ConnectedPlayer` at 13 ms after `PlayerConnect`. The first
  `ClimateManagerPacket` (191) followed 1 ms later, just before `MetaData`.
  Weather, climate, and clock used RakNet Reliable (2), without an order channel.
  `ConnectedPlayer` used ReliableOrdered (3) on channel 0.
- The stock clock decoder updates `GameTime`. The stock climate handler supplies
  the render settings with ambient light, daylight strength, night strength, and
  global light. An isolated run against the installed 42.22.2 Java classes
  applied the first clock payload, changing 06:00 to 09:00 with ambient and daylight
  still at zero. At completed interpolation, the stock climate payload raised
  both values to about 0.82 at the same hour. The Rust-encoded climate payload
  passed the same headless decode and raised both values to 0.85. The legacy `Weather`
  handler sets GameTime parameters such as the maximum view distance, the world
  weather label, and erosion state. Its view-distance minimum and maximum are
  big-endian floats at body offsets 15 and 19.
- Rust sends one synthetic, dry morning climate snapshot per successful local
  join. It follows `ConnectedPlayer` and `MetaData` on the existing
  ReliableOrdered channel 0 so the existing join replies keep their send priority.
  It sends a climate view distance of 42 and leaves the legacy GameTime maximum
  at its default of 42. The snapshot supplies fixed light values as the in-game
  clock advances.
- The outdoor spawn in the 16411 playtest came from the explicit fixture option
  `--spawn-point 10819,9433,0`.

##### 09:00 daylight comparison

An isolated 42.22.2 dedicated server started at 09:00 on July 9, 1993
with Muldraugh, KY, no mods, zero nights survived, and a 90-minute day.
Both its join-state serializer and the earlier stock join capture reported
`sunny`, with no active climate weather period, precipitation, fog, or night
strength. Their temperatures and cloud cover differed.

| Applied after the join snapshot | Rust `3f72e52` | Stock join capture | Fresh stock serializer |
| --- | --- | --- | --- |
| Ambient and daylight strength | 0.85000 | 0.82007 | 0.85467 |
| Global light intensity | 0.35000 | 0.33448 | 0.34859 |
| Exterior global light RGBA | 0.400, 0.440, 0.490, 0.560 | 0.432, 0.486, 0.562, 0.703 | 0.566, 0.642, 0.677, 0.739 |
| Climate view distance | 42.00 | 80.96 | 82.60 |
| Legacy GameTime view distance (min–max) | 19.00–42.00 | 57.00–86.22 | 57.00–86.95 |

The isolated stock client calculation used exterior alpha as the blend weight.
The Rust RGB multipliers fell between the two stock samples, and all three
reached full sky-light RGB. Applying stock `Weather` to the Rust snapshot
changed the legacy range while the climate range and calculated light inputs
stayed at their Rust values. Omitting `Weather` from the stock sequence left
the legacy range at 19–42 and preserved the stock climate range. The stock
client passes both the climate range and legacy maximum to native lighting.

On the next captured clock packet (09:00:13), all applied light values persisted.
The separate stock climate update 342 ms later changed the light values. Rust
sends a single climate snapshot. The headless comparison measured the inputs
to native lighting. The effect on the rendered scene, live join timing, and
day-to-night parity still require a stock-client playtest.

To isolate the reported dimness, compare the stock scene and Rust baseline with
the same clean client at `10819,9433,0`, at 09:00 with matching zoom, facing, and
weather. Capture the same view after join and after the first clock correction.
On Rust, test the measured climate range first, then add the matched legacy
range in a separate run. If the gap persists, hold the ranges fixed and test the
measured exterior RGBA. Keep the full weather and climate values with each
observation so cloud cover and later climate updates can be accounted for.

#### `ClimateManagerPacket` (ID `191`), subtype 0

The seven subtype-0, inactive-weather snapshots in the stock 42.22.2 capture
had 149-byte bodies. Offsets exclude the three-byte PZ envelope. The installed
client decoder takes the following fields in order.

| Offset | Type | Fields |
| --- | --- | --- |
| 0 | u8 | Subtype 0, climate variable update |
| 1–52 | 13 f32 BE | Desaturation, global light intensity, night strength, precipitation intensity, temperature, fog intensity, wind intensity, wind angle intensity, cloud intensity, ambient, view distance, daylight strength, humidity |
| 53–116 | 16 f32 BE | Global light and fog colors. Each has interior RGBA followed by exterior RGBA. |
| 117 | bool | Precipitation is snow |
| 118–141 | 6 f32 BE | Air mass, daily air mass, air mass temperature, current snow fraction, snow strength, wind power |
| 142–147 | bool, f32 BE, bool | Daily fog, daily fog strength, winter sprites enabled |
| 148 | bool | Weather period active. A false value ends the body. |

### `WorldMessage` (ID `112`)
- `username: StringUTF`, `message: StringUTF`.

### `Kicked` (ID `115`)
- `description: StringUTF`, `reason: StringUTF`.

### `Ping` (ID `116`)
- `C->S`: `ip: StringUTF`.
- `S->C`: `ip: StringUTF`, `current_players: i32`, `max_players: i32`.

## 5. Build 42 World File Headers

- `.lotheader`: 4-byte ASCII magic `LOTH` (`[0x4C, 0x4F, 0x54, 0x48]`), little-endian `i32` version, tile list, chunk dimensions, min/max Z levels.
- `.lotpack`: 4-byte ASCII magic `LOTP` (`[0x4C, 0x4F, 0x54, 0x50]`), little-endian `i32` version, chunk count (`1024` for 32×32 cells).

## 6. Capture Format (`.pzdump` from `pz-proxy`)

- File header: `b"PZDM"` (4 bytes) + `version: u16` LE (`1`).
- Repeated records: `timestamp_ms: u64` LE, `direction: u8` (`0=C->S`, `1=S->C`), `len: u32` LE, `payload: [u8; len]`.

## 7. Native player creation gate (B42.22.2)

The localhost reference capture contains the following exchange after the last startup chunk.

| Direction | ID | Body |
| --- | --- | --- |
| C→S | 5 | Create request, 746 bytes in the reference |
| S→C | 5 | Slot and world-version 251 player record, 3,850 bytes in the reference |
| C→S | 3 | Loading duration in milliseconds (i64) |
| S→C | 3 | i64 zero, releases the client's loading gate |
| C→S | 6 | u8 slot, u8 chunk-grid width, u8 extra flags (observed `00 13 00`) |
| S→C | 269 / 270 / 277 | Initialize the main chat tab and join its stock channels |
| S→C | 7 | Local-player connection record, 415 bytes in the reference |
| S→C | 110 | World metadata |
| C→S | 12 / 13 | Reliable / unreliable position updates |

TimeSync (100) and service packets interleaved with these steps. The fixed-spawn
path uses one local slot (0).

**Chat initialization.** InitPlayerChat (269) is i16 tab count, followed by
(i16 tab ID, UTF translation key). Tab 0 initializes and activates the main
client chat panel. PlayerJoinChat (270) is i32 channel type, i16 tab ID,
i32 channel ID, and a boolean for optional settings. The single-player
server registers the stock general (0), radio (6), say (2), server (8), and
shout (3) channels with client defaults. PlayerConnectedToChat (277) has an
empty body. The reference also sent AddChatTab (275) after each channel.
The native main tab is already active after 269. The server channel must
exist before ConnectedPlayer displays the welcome message.

**CreatePlayer request.** Big-endian u8 slot, StringUTF region, then the descriptor: i32 ID,
StringUTF given name, family name and torso, i32 gender (0/1), StringUTF profession. The rest
of the descriptor is an i32 extras-present flag (if set, i32 count and UTF values), i32 XP boost
count with (UTF perk ID, i32 boost) entries, UTF voice prefix, f32 pitch and i32 voice type.
Next come i16 worn-item count and records (UTF location, type and texture, four f32 color
components, two i32 texture indices and four f32 tint components), HumanVisual and i16 trait
count with UTF registry IDs. HumanVisual has one presence byte for RGB triplets and optional
skin/beard/hair strings, then body hair, skin index and rot stage bytes. Blood, dirt and hole
arrays have u8 lengths. A u8-counted body visual list, UTF unattached hair and a second presence
byte with optional natural hair/beard RGB triplets finish the visual. Each body item visual has
flags, three UTF identifiers, optional tint, textures, hue and decal, and six u8-counted arrays.

**CreatePlayer response.** The world version comes from the build and is not prefixed in the
payload. The slot is followed by serialization flag/type bytes (1, 1), two f32 offsets, f32 x/y/z,
i32 direction, optional object table, descriptor-presence byte, descriptor and HumanVisual.
The character block then contains the inventory container, sleep flag and wake time, 24 f32
stats, 17 body-part damage records, general damage and optional thermoregulator, XP and traits,
hand indices, fire/medicine state, books, recipes, sleep and appearance timers, flags, reading
history, pet timestamp and cheats. The player block then carries lifetime and kills, worn
inventory references, equipped hand indices, survivor kills, nutrition, chat/tag/display
settings, vehicle presence, mechanics and fitness history, read media, voice and craft history.
The test server assigns its own descriptor ID and spawn, copies the validated customization
fields from the current request, and constructs fresh health, XP and player state. The initial
inventory and worn gear are empty for this gate.

**ConnectedPlayer local response.** i16 -1, u8 slot, i16 online ID, then game time
(f32 multiplier, i32 nights/target, f32 previous/current time, i32 day/month/year, two f32 and
one i32 legacy fields, u8 optional Lua-table flag). After that come i32 bare-hands ID, f32 x/y/z,
UTF account name, two safety bytes and two f32 timers, role (UTF name/description, RGBA floats,
i32 rank, u8 count followed by capability bytes and a read-only byte), u8 extra flags, UTF tag,
three f32 tag colors, f64 hours, i32 zombie kills, UTF display name, three f32 chat colors,
three boolean bytes, i32 attachment count, and i32 sneak/strength/fitness levels.
An empty MetaData contains four i32 zero collection counts.

**Movement.** In stock 42.22.2, PlayerUpdateReliable is ID 13 and PlayerUpdateUnreliable is ID 14. The Rust constants still use 12 and 13, so ID 14 is currently unhandled. Both stock packets start with i16 local slot, u8 prediction type, then
f32 x/y/z, direction, move direction and speed, and u8 distance. Type 2 adds two f32 path
coordinates. Then come i16 state flags, u8 variable count with (u8 ID, f32 value) entries,
u8 disconnect flag and i16 hit vehicle ID. The server accepts the position for the current
slot after PlayerConnect and its reply.

**Timed actions.** NetTimedAction (122) begins with u8 transaction ID, u8 state
(0 reject, 1 request, 2 accept, 3 done), and i16 player reference
(client slot inbound, server online ID outbound). A request continues with two UTF strings
and an argument table. In the 42.22.2 non-Steam capture, opening a door sent an `ISOpenCloseDoor`
request and received a 12-byte Accept (the header plus i64 duration in milliseconds), followed
by a four-byte Done for the same ID. Both directions used reliable ordered RakNet channel 1.
The walk-only server sends a four-byte Reject on channel 1 with its own ordering sequence.
Action replies have reserved capacity when the regular reliable send window fills with world
data. The client can then cancel the pending action even while earlier world packets await
delivery. Door state remains outside this profile.
