//! Asks the home network whether a router there opens ports for programs,
//! and whether its outside address is one the internet can reach. Changes
//! nothing; with `--show` it also prints the address.
//!
//! ```text
//! cargo run -p victory-online --example router [-- --show]
//! ```

use std::time::Duration;

use victory_online::router;

fn main() {
    let show = std::env::args().any(|a| a == "--show");
    println!("this PC on its home network: {}", router::home_address().map_or("?".into(), |a| a.to_string()));
    let Some(gateway) = router::find(Duration::from_secs(3)) else {
        println!("no router here opens ports for programs (UPnP is off, or there is none)");
        return;
    };
    println!("a router that opens ports for programs: {}", gateway.address().map_or("?".into(), |a| a.to_string()));
    match gateway.outside_address() {
        Some(ip) => println!(
            "its outside address is {}{}",
            if router::is_public(ip) { "public: friends outside can be let in" } else { "NOT public: opening a port on it does not help" },
            if show { format!(" ({ip})") } else { String::new() }
        ),
        None => println!("it did not say its outside address"),
    }
}
