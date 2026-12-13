# 42.22.2 local compatibility playtest

Two different endpoints were used for the December 5, 2026 test. Do not report them as the same:

- **Reference (127.0.0.1:16373):** unmodified 42.22.2 client with no mods, Rust UDP capture proxy, then the official Java dedicated server. The client loaded world chunks, received ConnectedPlayer and sent movement. No game files were committed.
- **Native (127.0.0.1:16374):** Rust socket and state machine, with a local fixture extracted from a successful reference login. The unmodified client completed native login/bootstrap and reached the first RequestZipList before the terrain patch. The next terrain patch added the 361 compressed startup chunks observed in the Muldraugh, KY test, two static service replies, and no Java process on its data path. Native character creation and movement had not yet been verified at that point; see the 16377 result below.

## Regenerate the native bootstrap

Use your own 42.22.2 installation (Steam build 26486631, revision `3d39148846`), Python 3 and a current stable Rust toolchain. Work from the repository root. Keep both servers on loopback. Use disposable profiles, a new test world and a test account. Raw captures can contain passwords and private game data. Keep them under `local/` and never upload them.

1. Start the official server in `-nosteam` mode with no mods on a free local port. The example uses `127.0.0.1:16372`. In another terminal, create a local directory and start the development proxy. Choose a new capture filename for each run.

   ```powershell
   New-Item -ItemType Directory -Force -Path local | Out-Null
   cargo run --locked -p pz-proxy -- --listen 127.0.0.1:16373 --upstream 127.0.0.1:16372 --capture local/oracle.pzdump
   ```

2. Start a clean 42.22.2 client with `-nosteam` and a disposable `-cachedir`. Join the proxy at `127.0.0.1:16373`, create a character, enter the world and note a walkable spawn point. Exit the client and stop your test proxy. The official server is no longer needed.
3. Extract the spawn regions, startup data, terrain, service replies and checksums. The output directory must be new.

   ```powershell
   python tools/extract-bootstrap.py local/oracle.pzdump local/test-bootstrap
   ```

4. Start Knoxframe directly. Replace the sample coordinates with a spawn covered by your test area. If you have an additional disposable map, you can append `--save-map-dir local/reference-save/map`.

   ```powershell
   cargo run --locked -p pz-server -- --bind 127.0.0.1:16374 --max-players 1 --bootstrap-dir local/test-bootstrap --spawn-point 10819,9433,0
   ```

5. Use a fresh client profile and connect to `127.0.0.1:16374`. Choose the same region, create a character and walk a few tiles. Look for `CreatePlayer`, `LoginQueueDone`, `PlayerConnect` and changing positions in the Rust server log.

On Windows, if GNU linking fails with missing `gcc_eh` or `gcc`, the installed Rust GNULLVM toolchain can be selected with `cargo +stable-x86_64-pc-windows-gnullvm` in place of `cargo`.

## Observed ordering

The reference capture corrected two assumptions in the initial notes:

- SpawnRegion messages are fragmented before ConnectionDetails, which itself is sent as RequestData chunks. A client acknowledgement of this transfer was the two-byte RequestData payload 03 00, with no fragment body.
- A fresh character's LoadPlayerProfile request has a one-byte index (00); the reference responds 00 00 for slot zero with no saved player. The client later requests the four startup resources, validates checksums, requests PlayerVisited, streams world chunks via RequestZipList/SentChunk, and creates a player. The observed order includes LoginQueueDone before PlayerConnect, not after it.

## Original native acceptance checks (completed on 16377)

1. Repeat the live native startup after the terrain patch and verify that every requested chunk was sent.
2. Implement player creation and initial player state from documented wire behavior; do not reuse a recorded player snapshot.
3. Confirm the native endpoint alone loads the map, spawns a character, and accepts movement.
   Repeat with a fresh isolated client profile. Synthetic Rust tests do not meet this gate.


## World-transfer framing observed on loopback

RequestZipList (41), client to server: big-endian i32 count, then count entries of
i32 request serial, i32 chunk X, i32 chunk Y and i64 cached checksum (20 bytes each).

SentChunk (40), server to client: six big-endian i32 values: current request serial,
part count, zero-based part index, total compressed bytes, byte offset, and part size.
The remaining bytes are a slice of the chunk's zlib stream. Observed full payload frames
had 24 bytes of header and up to 1,000 compressed bytes. Preserve byte offsets when
requests are retransmitted and associate every response with the current request serial.

The recorded pre-create session requested 361 unique chunks across 18 requests;
all 361 are present in its local fixture. This is coverage for that run, not the whole map.

## Saved terrain fallback

Optionally add --save-map-dir pointing to the world save's map directory.
Native Rust reads map/X/Y.bin for missing coordinates and wraps it in a valid zlib
stream before sending it. It never writes to the save. Use a disposable local
world; the directory may have been generated by the reference server offline, but
no Java backend is used on the Rust endpoint. Chunks missing on disk still need
native assembly. During the second clean-login test, 40 requested chunks were
outside the capture; the reference save has 1,431 additional chunk files.
The fallback uses stored zlib blocks until bandwidth is measured; it is not a
compression optimization.

For static map loading, pz-formats now indexes the installed LOTP/LOTH cells and
decodes tile stacks at a global chunk coordinate. Its actual 42.22.2 Muldraugh
check is separate from the network test. Tile stacks are not directly usable as
SentChunk; live object serialization is not implemented for untouched cells.
The indexed layout was checked against installed data and independently
documented by https://github.com/jinxlover/osm2zomboid/blob/main/lotwriter.py.

## Confirmed clean-client milestone on 16375

The clean 42.22.2 client passed login, loaded its world area with zero missing
chunks across 10 server batches, and exited the WorldStreamer wait. It then
sent CreatePlayer (5) and timed out because the native server did not return
player data. This is not a map failure and it is not a playable spawn.
The prototype at that point sent a clear disconnect instead of a player record.

## Native CreatePlayer playtest

The live 42.22.2 playtest on 16377 loaded all startup chunks and entered multiplayer.
The client reported `Player data received from the server`. Rust then logged position
updates from `[10819.125, 9432.534, 0.0]` to `[10813.993, 9435.252, 0.0]`.
The proxy and official reference were running separately on their own ports during this check.

That build left the chat panel uninitialized. The live client recorded one
welcome-message exception and 381 repeated `ISChat.makeFade` exceptions. It also
left timed interactions pending, including clicks on doors. The follow-up build
on 16378 sends chat initialization before ConnectedPlayer and rejects unsupported
timed actions so that the client can release the animation.
