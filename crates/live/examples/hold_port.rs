//! Another program on the live's port (spec 20261210-141616-direct-link FR-013, quickstart §5):
//! while it runs, Access shows **Port closed** and Go live is refused.
//!
//! ```sh
//! cargo run -p capturax-live --example hold_port -- [port]
//! ```
//!
//! Listens on 127.0.0.1 (port 8787 by default) until killed. The loopback address is enough to
//! hold the port against the live's server (probe P3), and nothing outside the PC can reach it, so
//! the Windows firewall does not ask.

use std::net::{Ipv4Addr, TcpListener};

fn main() {
    let port: u16 = match std::env::args().nth(1) {
        Some(text) => text.parse().expect("a port number"),
        None => 8787,
    };
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).expect("the port is free");
    println!("holding port {port}; Ctrl+C to let it go");
    // Connections are taken and closed: it speaks no protocol.
    for connection in listener.incoming() {
        drop(connection);
    }
}
