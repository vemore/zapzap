//! The key of a client for a per-client rate limit: its address behind the proxies.
//!
//! In production each proxy in front of the backend appends the address it was connected
//! from to `X-Forwarded-For` (`$proxy_add_x_forwarded_for`), so the client is the entry as
//! many from the right as there are proxies; whatever stands left of it was sent by the
//! client and is not trusted. How many depends on the domain the request came by, which
//! DSM's reverse proxy and the `zapzap-proxy` nginx (`nginx/nginx.conf`) pass on in `Host`
//! (`ProxyHops`):
//!
//! - `zapzap.vemore.fr.eu.org`: Cloudflare (proxied DNS record) appends the client, DSM (TLS
//!   to the origin) Cloudflare's edge, nginx DSM — 3 hops, `TRUSTED_PROXY_HOPS_BY_HOST` in
//!   `docker-compose.prod.yml`;
//! - `zapzap.ombivince.synology.me`, the domain before Cloudflare, kept while installed APKs
//!   call it, and any other or no `Host`: DSM appends the client, nginx DSM — 2 hops,
//!   `TRUSTED_PROXY_HOPS`.
//!
//! DSM appends only through a custom header on its rules (`.llmwiki/Deployment.md`). nginx's
//! `X-Real-IP` is DSM's address, the same for every client: not used. Nor is
//! `CF-Connecting-IP`: it can be trusted only on a request that came through Cloudflare,
//! which nothing here can check.
//!
//! The count is chosen here, from `Host`, rather than by nginx (`map $host` setting a header
//! the backend would trust): nginx's `$host` is the same client-sent `Host`, so that header
//! would carry no more trust, and the rule would be split across two files, one of them
//! tested only through an image. A `Host` is the client's to write, but it only picks the
//! count, and Cloudflare and DSM route by it. Through Cloudflare a request names the new
//! domain, the zone Cloudflare serves: 3 hops, keyed on Cloudflare's entry, which the client
//! cannot write (one that names another host through some other Cloudflare zone takes 2 and
//! is keyed on Cloudflare's edge: shared, never chosen). A request that reaches DSM directly
//! — the old domain, or the NAS's address on 443 — and names the old domain takes 2: DSM's
//! entry, its real address. Naming the new domain there instead, it takes 3 for two appended
//! entries: `[client, DSM]` alone falls back to the peer, one key shared by every such
//! request, and `[<forged>, client, DSM]` is keyed on `<forged>`. That is the one way left to
//! choose a key; it needs to skip Cloudflare, and `GUEST_GLOBAL` bounds it until 443 answers
//! Cloudflare's ranges alone (`.llmwiki/Deployment.md` § Behind Cloudflare). Should DSM stop
//! passing `Host` on, every request would take 2 hops: the new domain's keyed on Cloudflare's
//! edge, shared, never chosen.
//!
//! When every proxy appends and the request crossed them all, the key is never an entry the
//! client could have chosen: a header with fewer entries than the hop count (a proxy did not
//! append, so its leftmost entry may be the client's own), or an entry that is not an IP
//! address, falls back to the connection's peer. A forged entry does fill a missing one:
//! without DSM's entry, `X-Forwarded-For: <forged>` reaches the backend as `[<forged>,
//! client, DSM]` behind Cloudflare and `[<forged>, DSM]` on the old domain, which no hop
//! count tells from a complete header. An IPv6 address is keyed by its /64, the block one
//! subscriber gets; an IPv4-mapped one by its IPv4.

use std::net::{IpAddr, Ipv6Addr, SocketAddr};

use axum::http::{header, HeaderMap};

/// The hop count of a host `TRUSTED_PROXY_HOPS_BY_HOST` does not name, when
/// `TRUSTED_PROXY_HOPS` is unset: DSM, then nginx — the chain without Cloudflare. A count
/// above the proxies a request really crossed lets the client choose its key, one below keys
/// it on a proxy's address: the default is the shorter chain, so a host left out, or a
/// deploy that lost a variable, shares keys rather than trusting what clients write.
pub const DEFAULT_TRUSTED_PROXY_HOPS: usize = 2;

/// `TRUSTED_PROXY_HOPS`: how many proxies append to `X-Forwarded-For` before the backend,
/// `DEFAULT_TRUSTED_PROXY_HOPS` when unset or not a number; `0` trusts no header
pub fn trusted_proxy_hops_from(value: Option<String>) -> usize {
    value
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(DEFAULT_TRUSTED_PROXY_HOPS)
}

/// How many proxies append to `X-Forwarded-For` before the backend, by the request's `Host`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyHops {
    /// `TRUSTED_PROXY_HOPS`: a host not named below, or no `Host`
    pub default: usize,
    /// `TRUSTED_PROXY_HOPS_BY_HOST`: host names, lowercase, and their counts
    pub by_host: Vec<(String, usize)>,
}

impl Default for ProxyHops {
    fn default() -> Self {
        Self {
            default: DEFAULT_TRUSTED_PROXY_HOPS,
            by_host: Vec::new(),
        }
    }
}

impl ProxyHops {
    /// From `TRUSTED_PROXY_HOPS` and `TRUSTED_PROXY_HOPS_BY_HOST`. A malformed entry of the
    /// latter is an error: the server refuses to start rather than count other hops than
    /// were written.
    pub fn from_env() -> anyhow::Result<Self> {
        Self::parse(
            std::env::var("TRUSTED_PROXY_HOPS").ok(),
            std::env::var("TRUSTED_PROXY_HOPS_BY_HOST").ok().as_deref(),
        )
    }

    /// `default` as `trusted_proxy_hops_from` reads it; `by_host` as `host=hops` entries
    /// separated by commas (`zapzap.vemore.fr.eu.org=3`), each host a DNS name, compared in
    /// any case and without a trailing dot, named once
    pub fn parse(default: Option<String>, by_host: Option<&str>) -> anyhow::Result<Self> {
        let mut hosts: Vec<(String, usize)> = Vec::new();
        let entries = by_host.unwrap_or_default().split(',').map(str::trim);
        for entry in entries.filter(|entry| !entry.is_empty()) {
            let parsed = entry.split_once('=').and_then(|(host, hops)| {
                let host = host_name(host);
                let valid = !host.is_empty()
                    && host
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
                let hops = hops.trim().parse::<usize>().ok()?;
                valid.then_some((host, hops))
            });
            let Some((host, hops)) = parsed else {
                anyhow::bail!(
                    "TRUSTED_PROXY_HOPS_BY_HOST: {entry:?} is not host=hops, \
                     e.g. zapzap.example=3, several separated by commas"
                );
            };
            if hosts.iter().any(|(named, _)| *named == host) {
                anyhow::bail!("TRUSTED_PROXY_HOPS_BY_HOST: {host} is named twice");
            }
            hosts.push((host, hops));
        }
        Ok(Self {
            default: trusted_proxy_hops_from(default),
            by_host: hosts,
        })
    }

    /// The hop count of a request: that of its `Host` (without its port) when named, else
    /// the default
    pub fn for_request(&self, headers: &HeaderMap) -> usize {
        let host = headers
            .get(header::HOST)
            .and_then(|v| v.to_str().ok())
            .map(|v| host_name(strip_port(v)));
        host.and_then(|host| {
            self.by_host
                .iter()
                .find(|(named, _)| *named == host)
                .map(|(_, hops)| *hops)
        })
        .unwrap_or(self.default)
    }

    /// The start-up line that says which counts run
    pub fn log(&self) {
        let by_host: Vec<String> = self
            .by_host
            .iter()
            .map(|(host, hops)| format!("{host}={hops}"))
            .collect();
        let by_host = if by_host.is_empty() {
            "none".to_string()
        } else {
            by_host.join(", ")
        };
        tracing::info!(
            "Client address: {} X-Forwarded-For hops by default, by host: {by_host}",
            self.default
        );
    }
}

/// A host name as compared: trimmed, without a trailing dot, lowercase
fn host_name(host: &str) -> String {
    host.trim().trim_end_matches('.').to_ascii_lowercase()
}

/// `host:port` without its `:port`
fn strip_port(value: &str) -> &str {
    match value.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => host,
        _ => value,
    }
}

/// The client's rate-limit key, and what the log line that checks the hop count needs
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientIp {
    /// `rate_limit_key` of the client's address, or `unknown`
    pub key: String,
    /// The entries `X-Forwarded-For` held (0 without the header)
    pub forwarded_entries: usize,
}

/// The key of `ip`: an IPv4 address whole; an IPv6 one by its /64 (`2001:db8:1:2::/64`),
/// since one subscriber gets a whole /64 and would otherwise hold 2^64 keys; an
/// IPv4-mapped IPv6 one (`::ffff:203.0.113.7`) as its IPv4
pub fn rate_limit_key(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => v4.to_string(),
            None => {
                let [a, b, c, d, ..] = v6.segments();
                format!("{}/64", Ipv6Addr::new(a, b, c, d, 0, 0, 0, 0))
            }
        },
    }
}

/// The client's key: that of the `X-Forwarded-For` entry `hops` from the right when the
/// header holds at least `hops` entries and that entry is an IP address; else that of the
/// connection's peer (no header, `hops` 0, a proxy that did not append, an entry that is
/// not an address); else `unknown` (the API tests, which have no connection)
pub fn client_ip(headers: &HeaderMap, peer: Option<SocketAddr>, hops: usize) -> ClientIp {
    let entries: Vec<&str> = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .collect();
    let forwarded = if hops == 0 || entries.len() < hops {
        None
    } else {
        entries[entries.len() - hops].parse::<IpAddr>().ok()
    };
    let key = forwarded
        .or_else(|| peer.map(|p| p.ip()))
        .map(rate_limit_key)
        .unwrap_or_else(|| "unknown".to_string());
    ClientIp {
        key,
        forwarded_entries: entries.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(xff: &[&str]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for v in xff {
            h.append("x-forwarded-for", v.parse().unwrap());
        }
        h
    }

    fn peer() -> Option<SocketAddr> {
        Some("172.18.0.5:41000".parse().unwrap())
    }

    fn key(ip: &str) -> String {
        rate_limit_key(ip.parse().unwrap())
    }

    #[test]
    fn behind_dsm_and_nginx_the_client_is_second_from_the_right() {
        let got = client_ip(&headers(&["203.0.113.7, 192.168.1.25"]), peer(), 2);
        assert_eq!(got.key, "203.0.113.7");
        assert_eq!(got.forwarded_entries, 2);
    }

    #[test]
    fn behind_cloudflare_dsm_and_nginx_the_client_is_third_from_the_right() {
        // Production: Cloudflare appends the client, DSM Cloudflare's edge, nginx DSM
        // (3 hops: `TRUSTED_PROXY_HOPS_BY_HOST`, docker-compose.prod.yml)
        let h = headers(&["203.0.113.7, 162.158.1.1, 192.168.1.25"]);
        let got = client_ip(&h, peer(), 3);
        assert_eq!(got.key, "203.0.113.7");
        assert_eq!(got.forwarded_entries, 3);
        // Cloudflare appends to what the client sent: that stays left of the client
        let h = headers(&["1.2.3.4, 203.0.113.7, 162.158.1.1, 192.168.1.25"]);
        assert_eq!(client_ip(&h, peer(), 3).key, "203.0.113.7");
        // Two clients behind the same edge are two keys, not the edge's
        let h = headers(&["203.0.113.8, 162.158.1.1, 192.168.1.25"]);
        assert_eq!(client_ip(&h, peer(), 3).key, "203.0.113.8");
        let h = headers(&["2001:db8:1:2::aa, 2a06:98c0::1, 192.168.1.25"]);
        assert_eq!(client_ip(&h, peer(), 3).key, "2001:db8:1:2::/64");
    }

    /// Production's counts (docker-compose.prod.yml)
    fn production() -> ProxyHops {
        ProxyHops::parse(Some("2".into()), Some("zapzap.vemore.fr.eu.org=3")).unwrap()
    }

    /// A request for `host` whose `X-Forwarded-For` reached the backend as `xff`
    fn request(host: &str, xff: &str) -> HeaderMap {
        let mut h = headers(&[xff]);
        h.insert(header::HOST, host.parse().unwrap());
        h
    }

    /// The key `production()` gives the request
    fn key_of(host: &str, xff: &str) -> String {
        let h = request(host, xff);
        client_ip(&h, peer(), production().for_request(&h)).key
    }

    #[test]
    fn the_hop_count_follows_the_host() {
        // The new domain: Cloudflare, DSM, nginx
        let new = "zapzap.vemore.fr.eu.org";
        assert_eq!(
            key_of(new, "203.0.113.7, 162.158.1.1, 192.168.1.25"),
            "203.0.113.7"
        );
        // What the client sent stays left of Cloudflare's entry
        let forged = "1.2.3.4, 203.0.113.7, 162.158.1.1, 192.168.1.25";
        assert_eq!(key_of(new, forged), "203.0.113.7");
        // The old domain, every APK installed before 2026-12-10: DSM, nginx. Its clients
        // keep a key each rather than sharing the peer's
        let old = "zapzap.ombivince.synology.me";
        assert_eq!(key_of(old, "203.0.113.7, 192.168.1.25"), "203.0.113.7");
        assert_eq!(key_of(old, "203.0.113.8, 192.168.1.25"), "203.0.113.8");
        assert_eq!(
            key_of(old, "1.2.3.4, 203.0.113.7, 192.168.1.25"),
            "203.0.113.7"
        );
        // The host is compared as a host: any case, a port, a trailing dot
        for host in [
            "ZapZap.Vemore.fr.eu.org",
            "zapzap.vemore.fr.eu.org:443",
            "zapzap.vemore.fr.eu.org.",
        ] {
            assert_eq!(production().for_request(&request(host, "x")), 3, "{host}");
        }
        // Another host, or none: the default
        assert_eq!(production().for_request(&request("localhost:9999", "x")), 2);
        assert_eq!(production().for_request(&HeaderMap::new()), 2);
    }

    #[test]
    fn naming_the_new_domain_without_cloudflare_chooses_no_better_key() {
        // Straight to DSM (the home IP on 443) with `Host: zapzap.vemore.fr.eu.org`: two
        // entries for three hops, the peer's key, shared by every such request
        let new = "zapzap.vemore.fr.eu.org";
        assert_eq!(key_of(new, "203.0.113.7, 192.168.1.25"), "172.18.0.5");
        // The known limit until 443 answers Cloudflare alone: one entry the client wrote
        // makes three, and it is the key (module doc; GUEST_GLOBAL bounds it)
        assert_eq!(
            key_of(new, "198.51.100.66, 203.0.113.7, 192.168.1.25"),
            "198.51.100.66"
        );
        // Through Cloudflare under another host: two hops, Cloudflare's edge, never chosen
        let other = "1.2.3.4, 203.0.113.7, 162.158.1.1, 192.168.1.25";
        assert_eq!(key_of("other.example", other), "162.158.1.1");
    }

    #[test]
    fn the_hop_counts_by_host_are_parsed_or_refused() {
        let parsed = ProxyHops::parse(None, Some(" Zapzap.Example. = 3 , b.example=1,")).unwrap();
        assert_eq!(parsed.default, 2);
        assert_eq!(
            parsed.by_host,
            [
                ("zapzap.example".to_string(), 3),
                ("b.example".to_string(), 1)
            ]
        );
        assert_eq!(ProxyHops::parse(None, None).unwrap(), ProxyHops::default());
        assert_eq!(
            ProxyHops::parse(Some("1".into()), Some(""))
                .unwrap()
                .default,
            1
        );
        for bad in [
            "zapzap.example",
            "zapzap.example=x",
            "=3",
            "a/b=3",
            "a:443=3",
            "a b=3",
            "a=3,A=2",
        ] {
            assert!(ProxyHops::parse(None, Some(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn what_the_client_sent_itself_is_not_trusted() {
        // The client sent `X-Forwarded-For: 1.2.3.4`; DSM and nginx appended theirs
        let h = headers(&["1.2.3.4, 203.0.113.7, 192.168.1.25"]);
        let got = client_ip(&h, peer(), 2);
        assert_eq!(got.key, "203.0.113.7");
        assert_eq!(got.forwarded_entries, 3);
        // Several header lines read as one list
        let h = headers(&["1.2.3.4", "203.0.113.7, 192.168.1.25"]);
        assert_eq!(client_ip(&h, peer(), 2).key, "203.0.113.7");
    }

    #[test]
    fn a_missing_hop_keys_on_the_peer_not_on_what_the_client_wrote() {
        // DSM did not append: the one entry may be the client's own, `X-Forwarded-For:
        // <forged>` passed on untouched
        let got = client_ip(&headers(&["198.51.100.66"]), peer(), 2);
        assert_eq!(got.key, "172.18.0.5");
        // The log line still counts the entries: 1 of 2 tells a hop is missing
        assert_eq!(got.forwarded_entries, 1);
        let got = client_ip(&headers(&["198.51.100.66, 192.168.1.27"]), peer(), 3);
        assert_eq!(got.key, "172.18.0.5");
        assert_eq!(got.forwarded_entries, 2);
        // Without a connection: `unknown`, one key for every such request
        assert_eq!(
            client_ip(&headers(&["198.51.100.66"]), None, 2).key,
            "unknown"
        );
    }

    #[test]
    fn an_entry_that_is_not_an_address_is_never_the_key() {
        for forged in ["not-an-ip", "203.0.113.7:4444", "[2001:db8::1]", "unknown"] {
            let h = headers(&[&format!("{forged}, 192.168.1.25")]);
            let got = client_ip(&h, peer(), 2);
            assert_eq!(got.key, "172.18.0.5", "{forged}");
            assert_eq!(got.forwarded_entries, 2);
        }
        // Left of the client's entry, anything changes nothing
        let h = headers(&["garbage, 203.0.113.7, 192.168.1.25"]);
        assert_eq!(client_ip(&h, peer(), 2).key, "203.0.113.7");
    }

    #[test]
    fn an_ipv6_client_is_keyed_by_its_64() {
        let h = headers(&["2001:db8:1:2::aa, 192.168.1.25"]);
        let first = client_ip(&h, peer(), 2).key;
        assert_eq!(first, "2001:db8:1:2::/64");
        let h = headers(&["2001:db8:1:2:ffff:ffff:ffff:ffff, 192.168.1.25"]);
        assert_eq!(client_ip(&h, peer(), 2).key, first);
        // The next /64 is another client
        assert_ne!(key("2001:db8:1:3::aa"), first);
        // The peer is keyed the same way
        let v6_peer = Some("[2001:db8:1:2::bb]:41000".parse().unwrap());
        assert_eq!(client_ip(&HeaderMap::new(), v6_peer, 2).key, first);
    }

    #[test]
    fn an_ipv4_client_is_keyed_by_its_whole_address() {
        assert_eq!(key("203.0.113.7"), "203.0.113.7");
        assert_ne!(key("203.0.113.7"), key("203.0.113.8"));
        // IPv4-mapped IPv6, in the header or as the peer of a dual-stack socket
        assert_eq!(key("::ffff:203.0.113.7"), "203.0.113.7");
        let h = headers(&["::ffff:203.0.113.7, 192.168.1.25"]);
        assert_eq!(client_ip(&h, peer(), 2).key, "203.0.113.7");
        let mapped_peer = Some("[::ffff:172.18.0.5]:41000".parse().unwrap());
        assert_eq!(
            client_ip(&HeaderMap::new(), mapped_peer, 2).key,
            "172.18.0.5"
        );
    }

    #[test]
    fn without_the_header_or_trust_the_peer_answers() {
        assert_eq!(client_ip(&HeaderMap::new(), peer(), 2).key, "172.18.0.5");
        let got = client_ip(&headers(&["203.0.113.7, 192.168.1.25"]), peer(), 0);
        assert_eq!(got.key, "172.18.0.5");
        assert_eq!(got.forwarded_entries, 2);
        assert_eq!(client_ip(&HeaderMap::new(), None, 2).key, "unknown");
        // With `TRUSTED_PROXY_HOPS=1` (nginx alone in front, set by hand; the default is
        // 2, production sets 3), nginx's entry names the client
        assert_eq!(
            client_ip(&headers(&["203.0.113.7"]), peer(), 1).key,
            "203.0.113.7"
        );
    }

    #[test]
    fn the_hop_count_defaults_to_two() {
        assert_eq!(trusted_proxy_hops_from(None), 2);
        assert_eq!(trusted_proxy_hops_from(Some("x".into())), 2);
        assert_eq!(trusted_proxy_hops_from(Some(" 1 ".into())), 1);
        assert_eq!(trusted_proxy_hops_from(Some("0".into())), 0);
    }
}
