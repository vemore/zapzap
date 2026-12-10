//! The defaults `docker-compose.prod.yml` commits for the backend's environment
//! (`${NAME:-default}`), read through the parsers the backend itself runs on them. This
//! checks the committed default only: a line of the NAS's `.env` would replace it, which
//! `scripts/deploy_nas.sh` refuses for these variables (`.llmwiki/Deployment.md` § Behind
//! Cloudflare).

use axum::http::{header, HeaderMap};
use zapzap_backend::infrastructure::client_ip::ProxyHops;
use zapzap_backend::infrastructure::cors::AllowedOrigins;

/// The default `docker-compose.prod.yml` gives `name` in the backend's environment
/// (`- NAME=${NAME:-<default>}`)
fn prod_default(name: &str) -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../docker-compose.prod.yml");
    let compose = std::fs::read_to_string(path).expect("docker-compose.prod.yml");
    let prefix = format!("- {name}=${{{name}:-");
    let line = compose
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with(&prefix))
        .unwrap_or_else(|| panic!("no `{prefix}...}}` line in docker-compose.prod.yml"));
    line[prefix.len()..]
        .strip_suffix('}')
        .unwrap_or_else(|| panic!("{line}: not `${{NAME:-default}}`"))
        .to_string()
}

/// The hop count production gives a request for `host`
fn hops_for(hops: &ProxyHops, host: &str) -> usize {
    let mut headers = HeaderMap::new();
    headers.insert(header::HOST, host.parse().unwrap());
    hops.for_request(&headers)
}

#[test]
fn production_trusts_three_hops_on_the_new_domain_and_two_on_the_old() {
    // Cloudflare, DSM, nginx on the new domain; DSM, nginx on the old one and any other
    // host (client_ip.rs)
    let hops = ProxyHops::parse(
        Some(prod_default("TRUSTED_PROXY_HOPS")),
        Some(&prod_default("TRUSTED_PROXY_HOPS_BY_HOST")),
    )
    .unwrap();
    assert_eq!(hops_for(&hops, "zapzap.vemore.fr.eu.org"), 3);
    assert_eq!(hops_for(&hops, "zapzap.ombivince.synology.me"), 2);
    assert_eq!(hops.for_request(&HeaderMap::new()), 2);
}

#[test]
fn production_cors_answers_the_new_and_the_old_domain() {
    let origins = AllowedOrigins::parse(Some(&prod_default("ALLOWED_ORIGINS"))).unwrap();
    let AllowedOrigins::List(origins) = origins else {
        panic!("not a list of origins: {origins:?}");
    };
    let origins: Vec<&str> = origins.iter().map(|o| o.to_str().unwrap()).collect();
    // The old domain stays while installed APKs still call it, until it is dropped
    // (.llmwiki/Deployment.md § Behind Cloudflare)
    assert_eq!(
        origins,
        [
            "https://zapzap.vemore.fr.eu.org",
            "https://zapzap.ombivince.synology.me",
        ]
    );
}
