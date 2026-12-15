<p align="center">
  <img src="docs/assets/knoxframe.png" width="126" alt="Radio tower above a cabin with a lit window">
</p>

<h1 align="center">Knoxframe</h1>

<p align="center">
  <strong>A native Rust dedicated server for Project Zomboid Build 42</strong>
</p>

<p align="center">
  <a href="SECURITY.md"><img alt="Local prototype" src="https://img.shields.io/badge/status-local_prototype-A34B23?style=flat-square&amp;labelColor=29332B"></a>
  <a href="docs/PLAYTEST.md"><img alt="Tested client: 42.22.2" src="https://img.shields.io/badge/client-42.22.2-586732?style=flat-square&amp;labelColor=29332B"></a>
  <a href="Cargo.toml"><img alt="Rust edition 2024" src="https://img.shields.io/badge/Rust-2024-7E5132?style=flat-square&amp;labelColor=29332B"></a>
  <a href="#license"><img alt="MIT OR Apache-2.0" src="https://img.shields.io/badge/license-MIT_or_Apache--2.0-416253?style=flat-square&amp;labelColor=29332B"></a>
</p>

<p align="center">
  <a href="README.ru.md">Русский</a> · <a href="#build-and-test">Build</a> · <a href="docs/PLAYTEST.md">Playtest</a> · <a href="docs/PROTOCOL.md">Protocol</a> · <a href="CONTRIBUTING.md">Contributing</a> · <a href="https://github.com/xhthc/Knoxframe/issues">Issues</a>
</p>

In the [Windows playtest](docs/PLAYTEST.md#native-createplayer-playtest), one player joined with an unmodified 42.22.2 client, created a survivor and walked around a small part of Muldraugh. Rust runs the session. You can shut down the official Java server once you've prepared the test data.

> [!WARNING]
> **Local tests only.** Knoxframe doesn't authenticate players or save progress. Keep it on `127.0.0.1` and use a disposable profile.

## What works today

| In the game | What to expect |
| :--- | :--- |
| Join a world | One player, no mods, `-nosteam`. We haven't tested 42.23. |
| Explore Muldraugh | Knoxframe streams recorded chunks and can read more from a local save. The map ends where that data runs out. |
| Create a survivor | You start with an empty inventory, even if you picked clothes in the editor. Rejoining won't restore your survivor. |
| Open a door or pick up an item | A door click can cancel the action. Pickups can loop. Knoxframe doesn't share door changes between players. |
| Watch the clock | Time advances, but the light stays at the morning setting. |

Zombies, vehicles, crafting, Steam authentication and mods aren't supported yet.

### Next playtest

Two players enter the same world. One opens a door and puts a can in a cupboard. The other sees the open door, walks through and takes the can. After a server restart, both return as the same survivors. The door stays open, the cupboard is empty and the second player has exactly one can.

## Build and test

Use stable Rust. You don't need Project Zomboid for the default test suite.

```sh
git clone https://github.com/xhthc/Knoxframe.git
cd Knoxframe
cargo build --locked -p pz-server
cargo test --workspace --locked
```

<details>
<summary>Windows: the GNU linker can't find <code>gcc_eh</code> or <code>gcc</code></summary>

If you already have the GNULLVM toolchain, use `cargo +stable-x86_64-pc-windows-gnullvm` in place of `cargo` for the build, tests and local run.

</details>

### Join a local session

First, [prepare the startup data](docs/PLAYTEST.md#regenerate-the-native-bootstrap) using your own 42.22.2 installation and Python 3. The repository includes no game files or prebuilt world.

From the repository root in PowerShell, choose a free port and a spawn inside your recorded area. These coordinates are from the Muldraugh test:

```powershell
cargo run --locked -p pz-server -- `
  --bind 127.0.0.1:16374 --max-players 1 `
  --bootstrap-dir local/test-bootstrap `
  --spawn-point 10819,9433,0
```

Start the stock client with `-nosteam`, a fresh `-cachedir` and no mods. Join `127.0.0.1:16374` and walk a few tiles. Look for `PlayerConnect` in the server log, then `PlayerUpdate` with changing coordinates.

## Where to start in the code

| Crate | Responsibility |
| :--- | :--- |
| [pz-server](crates/pz-server) | Sessions, character creation, terrain streaming and the game clock |
| [pz-raknet](crates/pz-raknet) | UDP transport, framing and fragmentation |
| [pz-protocol](crates/pz-protocol) | Packet IDs, encoding and decoding |
| [pz-formats](crates/pz-formats) | Map file formats and tile data |
| [pz-proxy](crates/pz-proxy) | Local comparison with the official server during development |

[Contributing](CONTRIBUTING.md) covers bug reports, test data and pull requests. For sensitive reports, follow the [security policy](SECURITY.md). See also the [code of conduct](CODE_OF_CONDUCT.md).

## License

Knoxframe's original code is available under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. These licenses do not cover Project Zomboid or its assets. Knoxframe is an independent project with no affiliation to The Indie Stone.

---

<p align="center">
  <a href="https://github.com/topics/project-zomboid">#project-zomboid</a> · <a href="https://github.com/topics/project-zomboid-build-42">#project-zomboid-build-42</a> · <a href="https://github.com/topics/rust">#rust</a> · <a href="https://github.com/topics/dedicated-server">#dedicated-server</a> · <a href="https://github.com/topics/game-server">#game-server</a> · <a href="https://github.com/topics/raknet">#raknet</a>
</p>
