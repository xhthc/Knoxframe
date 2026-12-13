<p align="center">
  <img src="docs/assets/knoxframe.png" width="144" alt="Pixel art of a radio tower above a lit cabin">
</p>
<h1 align="center">Knoxframe</h1>
<p align="center"><strong>A native Rust dedicated server for Project Zomboid Build 42</strong></p>
<p align="center">
  English · <a href="README.ru.md">Русский</a> · <a href="docs/PLAYTEST.md">Playtest guide</a> · <a href="docs/PROTOCOL.md">Protocol notes</a> · <a href="https://github.com/xhthc/Knoxframe/issues">Issues</a>
</p>

Knoxframe runs a multiplayer session directly in Rust. In a Windows playtest, one player connected with an unmodified **42.22.2** client, created a character, loaded a small area of Muldraugh and walked around. The official Java server runs separately to prepare local test data and check behavior. It can be shut down before playing on Knoxframe.

> [!WARNING]
> **Local prototype.** Use a disposable profile on `127.0.0.1` with `-nosteam` and no mods. The server does not authenticate players or save progress. Keep it off the public internet.

## What works today

| Area | Current behavior |
| --- | --- |
| Connection | One stock 42.22.2 client has joined and moved in the test area. Compatibility with 42.23 is still unverified. |
| Map | The server streams prepared chunks and can read missing ones from a local test save. It cannot generate new terrain yet. |
| Character | Creation works. The starting inventory is empty, including clothes selected in the editor. |
| Interactions | A pickup can loop indefinitely. Clicking a door can cancel the action. Door changes are not shared or saved. |
| Time and weather | The clock advances. Lighting starts from a fixed morning snapshot. |
| Multiplayer | Shared world state, reconnects and persistence remain unfinished. |

Zombie simulation, vehicles, crafting, Steam authentication and mod support are outside the current build.

## Build and test

Use a current stable Rust toolchain. The regular tests run without Project Zomboid.

```sh
git clone https://github.com/xhthc/Knoxframe.git
cd Knoxframe
cargo build --locked -p pz-server
cargo test --workspace --locked
```

For a local playtest, follow the [setup guide](docs/PLAYTEST.md) to prepare startup data from your own copy of Project Zomboid **42.22.2**. The repository contains no game files or ready-made world.

Run this example from the repository root. Choose a free loopback port and a spawn point inside your recorded area. The coordinates below are for the Muldraugh test.

```sh
cargo run --locked -p pz-server -- --bind 127.0.0.1:16374 --max-players 1 --bootstrap-dir local/test-bootstrap --spawn-point 10819,9433,0
```

Join `127.0.0.1:16374` from the stock client with a fresh `-cachedir`. The default server name is `Knoxframe`. Pass `--name` to change it.

## Next milestone

Two players join the same world, see each other move, open the same door and transfer an item exactly once. After a restart, the door and the item should still be where the players left them.

## Source guide

| Crate | Responsibility |
| --- | --- |
| [pz-server](crates/pz-server) | Sessions, character creation, terrain streaming and the game clock |
| [pz-raknet](crates/pz-raknet) | UDP transport, framing and fragmentation |
| [pz-protocol](crates/pz-protocol) | Packet IDs, encoding and decoding |
| [pz-formats](crates/pz-formats) | Map file formats and tile data |
| [pz-proxy](crates/pz-proxy) | Local comparison with the official server during development |

When [reporting a bug](https://github.com/xhthc/Knoxframe/issues), include the client build, reproduction steps and expected result. Keep credentials, raw traffic, saves and game files private.

## License

Knoxframe's original code is available under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. These licenses do not cover Project Zomboid or its assets. Knoxframe is an independent project with no affiliation to The Indie Stone.
