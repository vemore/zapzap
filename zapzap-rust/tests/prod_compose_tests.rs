//! The backend environment `docker-compose.prod.yml` gives production, read through the
//! parsers the backend itself runs on it. The values are defaults in the compose file
//! (`${NAME:-default}`), which production's `.env` does not override
//! (`.llmwiki/Deployment.md` § The backend service).

use zapzap_backend::infrastructure::client_ip::trusted_proxy_hops_from;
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

#[test]
fn production_trusts_three_proxy_hops() {
    // Cloudflare, DSM, nginx (client_ip.rs): the default of the code is the chain
    // without Cloudflare, so production must say 3
    assert_eq!(
        trusted_proxy_hops_from(Some(prod_default("TRUSTED_PROXY_HOPS"))),
        3
    );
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
