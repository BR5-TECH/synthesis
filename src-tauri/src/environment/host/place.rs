//! Where the service listens on the network, and what it names to a laptop
//! (RNC-FR-DOFF, RNC-FR-HCXM, RNC-FR-YWRJ).

use std::future::Future;
use std::net::IpAddr;
use std::time::Duration;

use super::record::{DIRECT_PORT, TAILSCALE};
use crate::tailscale::{is_address_of_a_tailnet, Tailnet};

/// How often the service looks at its address in the tailnet.
const CHECK: Duration = Duration::from_secs(60);

/// Where to listen, as `address` or `address:port`. The word `tailscale` is the
/// tailnet alone.
pub fn parse(text: &str) -> Option<(String, u16)> {
    if let Some(rest) = text.strip_prefix(TAILSCALE) {
        let port = match rest {
            "" => DIRECT_PORT,
            rest => rest.strip_prefix(':')?.parse().ok().filter(|port| *port > 0)?,
        };
        return Some((TAILSCALE.to_string(), port));
    }
    if let Ok(both) = text.parse::<std::net::SocketAddr>() {
        return Some((both.ip().to_string(), both.port()));
    }
    let address = text.parse::<std::net::IpAddr>().ok()?;
    Some((address.to_string(), DIRECT_PORT))
}

/// The address to bind. `None` where the author chose the tailnet alone, and
/// Tailscale gives this host no address now.
pub async fn to_bind<F: Future<Output = Tailnet>>(
    listens_on: &str,
    tailnet: impl Fn() -> F,
) -> Option<String> {
    if listens_on != TAILSCALE {
        return Some(listens_on.to_string());
    }
    tailnet().await.addresses.first().map(ToString::to_string)
}

/// [`to_bind`] for a setup that the author makes now.
pub async fn to_set_up<F: Future<Output = Tailnet>>(
    listens_on: &str,
    tailnet: impl Fn() -> F,
) -> Result<String, String> {
    to_bind(listens_on, tailnet).await.ok_or_else(|| {
        "Tailscale does not run on this host, or it is not signed in. Connect it there, then try again."
            .to_string()
    })
}

/// Whether the service takes a connection from `peer`. A computer on another
/// network of the host can send to the address in the tailnet too. Tailscale
/// drops a packet from there that names a sender in the tailnet.
pub fn accepts(listens_on: &str, peer: IpAddr) -> bool {
    listens_on != TAILSCALE || is_address_of_a_tailnet(peer)
}

/// Ends when Tailscale gives this host another address than `bound`. A Tailscale
/// that is away for some time changes nothing.
pub async fn moved<F: Future<Output = Tailnet>>(
    listens_on: &str,
    bound: &str,
    tailnet: impl Fn() -> F,
) {
    if listens_on != TAILSCALE {
        return std::future::pending().await;
    }
    loop {
        tokio::time::sleep(CHECK).await;
        if to_bind(listens_on, &tailnet).await.is_some_and(|address| address != bound) {
            return;
        }
    }
}

/// The address with which this computer reaches the network.
fn route() -> Option<String> {
    // No packet goes out: the connect of a UDP socket only chooses a route.
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    Some(socket.local_addr().ok()?.ip().to_string())
}

/// The addresses that a laptop can try.
pub fn addresses(listens_on: &str, tailnet: &Tailnet) -> Vec<String> {
    let ip = tailnet.addresses.first().map(ToString::to_string);
    let there = ip.into_iter().chain(Some(tailnet.name.clone()));
    let mut found: Vec<String> = match listens_on {
        TAILSCALE => there.collect(),
        "0.0.0.0" | "::" | "" => {
            let own = [route(), Some(crate::environment::computer_name())];
            own.into_iter().flatten().chain(there).collect()
        }
        one => vec![one.to_string()],
    };
    let mut seen = std::collections::HashSet::new();
    found.retain(|address| !address.is_empty() && seen.insert(address.clone()));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    // RNC-FR-DOFF.
    #[test]
    fn the_author_names_a_place_to_listen() {
        for (text, expected) in [
            ("0.0.0.0:80", Some(("0.0.0.0", 80))),
            ("192.0.2.7", Some(("192.0.2.7", DIRECT_PORT))),
            ("tailscale", Some(("tailscale", DIRECT_PORT))),
            ("tailscale:80", Some(("tailscale", 80))),
            ("tailscale:", None),
            ("tailscale0", None),
            ("box", None),
        ] {
            let expected = expected.map(|(address, port)| (address.to_string(), port));
            assert_eq!(parse(text), expected, "{text}");
        }
    }

    // RNC-FR-HCXM: the service follows its address in the tailnet, and a
    // Tailscale that is away changes nothing.
    #[tokio::test(start_paused = true)]
    async fn the_service_follows_its_address_in_the_tailnet() {
        const BOUND: &str = "100.64.0.1";
        for (name, listens_on, now, ends) in [
            ("the same", TAILSCALE, Some(BOUND), false),
            ("away", TAILSCALE, None, false),
            ("another", TAILSCALE, Some("100.64.0.2"), true),
            ("each network", "0.0.0.0", Some("100.64.0.2"), false),
        ] {
            let addresses: Vec<IpAddr> = now.iter().map(|ip| ip.parse().unwrap()).collect();
            let tailnet = || {
                let addresses = addresses.clone();
                async move { Tailnet { addresses, ..Default::default() } }
            };
            let expected = if listens_on == TAILSCALE { now } else { Some(listens_on) };
            assert_eq!(to_bind(listens_on, tailnet).await.as_deref(), expected, "{name}");
            assert_eq!(to_set_up(listens_on, tailnet).await.ok().as_deref(), expected, "{name}");
            let ended = tokio::time::timeout(CHECK * 3, moved(listens_on, BOUND, tailnet)).await;
            assert_eq!(ended.is_ok(), ends, "{name}");
        }
    }

    // RNC-FR-HCXM: a neighbour on another network of the host is no computer of
    // the tailnet.
    #[test]
    fn only_the_tailnet_reaches_a_service_that_listens_there() {
        for (listens_on, peer, accepted) in [
            (TAILSCALE, "100.64.0.2", true),
            (TAILSCALE, "fd7a:115c:a1e0::2", true),
            (TAILSCALE, "172.18.0.4", false),
            ("0.0.0.0", "172.18.0.4", true),
        ] {
            assert_eq!(accepts(listens_on, peer.parse().unwrap()), accepted, "{listens_on} {peer}");
        }
    }

    // RNC-FR-YWRJ.
    #[test]
    fn the_service_names_its_place_in_the_tailnet() {
        let found = Tailnet {
            addresses: ["100.64.0.1", "fd7a:115c:a1e0::1"].map(|ip| ip.parse().unwrap()).to_vec(),
            name: "box.tail1.ts.net".to_string(),
            ..Default::default()
        };
        let there = ["100.64.0.1", "box.tail1.ts.net"];
        assert_eq!(addresses(TAILSCALE, &found), there);
        assert_eq!(addresses("192.0.2.7", &found), ["192.0.2.7"]);
        assert!(addresses("0.0.0.0", &found).ends_with(&there.map(str::to_string)));
        assert!(addresses(TAILSCALE, &Tailnet::default()).is_empty());
    }
}
