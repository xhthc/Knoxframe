use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process;

use pz_proxy::{ProxyConfig, UdpProxy};

fn main() {
    let config = match parse_args(env::args().skip(1)) {
        Ok(cfg) => cfg,
        Err(msg) => {
            eprintln!("{msg}");
            eprintln!(
                "Usage: pz-proxy [--listen 127.0.0.1:16263] [--upstream 127.0.0.1:16261] [--capture path.pzdump] [--quiet]"
            );
            process::exit(2);
        }
    };

    let mut proxy = match UdpProxy::bind(&config) {
        Ok(p) => p,
        Err(err) => {
            eprintln!("failed to start pz-proxy: {err}");
            process::exit(1);
        }
    };

    println!(
        "pz-proxy listening on {} -> forwarding to {}",
        config.listen_addr(),
        config.upstream_addr()
    );
    if let Err(err) = proxy.run_forever() {
        eprintln!("pz-proxy stopped with error: {err}");
        process::exit(1);
    }
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<ProxyConfig, String> {
    let mut listen: SocketAddr = "127.0.0.1:16263"
        .parse()
        .map_err(|e| format!("bad default listen addr: {e}"))?;
    let mut upstream: SocketAddr = "127.0.0.1:16261"
        .parse()
        .map_err(|e| format!("bad default upstream addr: {e}"))?;
    let mut capture: Option<PathBuf> = None;
    let mut quiet = false;

    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--listen" => {
                let val = args.next().ok_or("--listen requires a socket address")?;
                listen = val.parse().map_err(|e| format!("invalid --listen: {e}"))?;
            }
            "--upstream" => {
                let val = args.next().ok_or("--upstream requires a socket address")?;
                upstream = val
                    .parse()
                    .map_err(|e| format!("invalid --upstream: {e}"))?;
            }
            "--capture" => {
                let val = args.next().ok_or("--capture requires a file path")?;
                capture = Some(PathBuf::from(val));
            }
            "--quiet" => quiet = true,
            "--help" | "-h" => {
                return Err("pz-proxy: Project Zomboid Build 42 UDP MITM inspector".to_owned());
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }

    Ok(ProxyConfig::new(listen, upstream, capture, quiet))
}
