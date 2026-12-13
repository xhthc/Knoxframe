use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process;

use pz_protocol::PROTOCOL_VERSION;
use pz_server::{PzServer, ServerConfig};

fn main() {
    let config = match parse_args(env::args().skip(1)) {
        Ok(cfg) => cfg,
        Err(msg) => {
            eprintln!("{msg}");
            eprintln!(
                "Usage: pz-server [--bind 127.0.0.1:16261] [--name \"Knoxframe\"] [--max-players 32] [--bootstrap-dir local/fixture] [--save-map-dir local/world/map] [--spawn-point x,y,z]"
            );
            process::exit(2);
        }
    };

    let mut server = match PzServer::bind(config.clone()) {
        Ok(s) => s,
        Err(err) => {
            eprintln!("failed to bind pz-server: {err}");
            process::exit(1);
        }
    };

    println!(
        "pz-server (Build {PROTOCOL_VERSION}) listening on {} as '{}' (max_players={})",
        config.bind_addr(),
        config.server_name(),
        config.max_players()
    );
    if let Err(err) = server.run_forever() {
        eprintln!("pz-server stopped with error: {err}");
        process::exit(1);
    }
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<ServerConfig, String> {
    let mut bind: SocketAddr = "127.0.0.1:16261"
        .parse()
        .map_err(|e| format!("bad default bind addr: {e}"))?;
    let mut name = "Knoxframe".to_owned();
    let mut max_players: u16 = 32;
    let mut bootstrap = None;
    let mut save_map = None;
    let mut spawn_point = None;

    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--bind" => {
                let val = args.next().ok_or("--bind requires a socket address")?;
                bind = val.parse().map_err(|e| format!("invalid --bind: {e}"))?;
            }
            "--name" => {
                name = args.next().ok_or("--name requires a string")?;
            }
            "--max-players" => {
                let val = args.next().ok_or("--max-players requires a number")?;
                max_players = val
                    .parse()
                    .map_err(|e| format!("invalid --max-players: {e}"))?;
            }
            "--bootstrap-dir" => {
                bootstrap = Some(PathBuf::from(
                    args.next()
                        .ok_or("--bootstrap-dir requires a fixture directory")?,
                ));
            }
            "--save-map-dir" => {
                save_map = Some(PathBuf::from(
                    args.next()
                        .ok_or("--save-map-dir requires a saved map directory")?,
                ));
            }
            "--spawn-point" => {
                let value = args.next().ok_or("--spawn-point requires x,y,z")?;
                let coordinates = value
                    .split(',')
                    .map(str::parse)
                    .collect::<Result<Vec<i32>, _>>()
                    .map_err(|_| "spawn coordinates must be integers")?;
                spawn_point = Some(
                    coordinates
                        .try_into()
                        .map_err(|_| "--spawn-point requires exactly three coordinates")?,
                );
            }
            "--help" | "-h" => {
                return Err(
                    "Knoxframe - native Rust server for Project Zomboid Build 42".to_owned(),
                );
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }

    let mut config = ServerConfig::new(bind, name, max_players);
    if let Some(path) = bootstrap {
        config = config
            .with_bootstrap(&path)
            .map_err(|err| format!("invalid bootstrap fixture: {err}"))?;
    }
    if let Some(path) = save_map {
        config = config
            .with_save_map(&path)
            .map_err(|err| format!("invalid save map directory: {err}"))?;
    }
    if let Some(point) = spawn_point {
        config = config
            .with_spawn_point(point)
            .map_err(|err| format!("invalid spawn point: {err}"))?;
    }
    Ok(config)
}

#[test]
fn server_name_defaults_to_knoxframe_and_can_be_overridden() {
    let default = parse_args(std::iter::empty()).unwrap();
    assert_eq!(default.server_name(), "Knoxframe");
    let custom = parse_args(["--name".into(), "Muldraugh".into()].into_iter()).unwrap();
    assert_eq!(custom.server_name(), "Muldraugh");
}
