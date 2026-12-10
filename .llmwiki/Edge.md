# Edge

> Scope: the path a request takes from a client to the backend — Cloudflare, DSM's Web
> Station, the Synology relay container, the NAS's `zapzap-proxy` — what each hop is
> configured with by hand, and how the client address survives it. The NAS's own containers:
> [[Deployment]]. The guest rate-limit rule: [[Api]] § Guest accounts.
> Related: [[Backend]] · [[Architecture]]
> Updated: 2026-12-10

## Facts

### The chain

```
client → Cloudflare (TLS) → DSM Web Station :443 (TLS) → Synology relay nginx :9999
       → NAS 192.168.1.147 zapzap-proxy nginx :8092 → backend
```

Nothing but the relay's copy is in the repository; the rest is set by hand in dashboards and
GUIs (checked live 2026-12-10). **DSM's Control Panel › Login Portal › Advanced › Reverse
Proxy has no rule** — the Web Station portals below are what route.

| Hop | Where | Setting | Why |
|---|---|---|---|
| 1. Cloudflare | zone `vemore.fr.eu.org`, DNS | the `zapzap` CNAME to `zapzap.ombivince.synology.me`, **Proxied** | the Synology DDNS keeps the target current, and the new name does not publish the home IP (the old one still does) |
| | SSL/TLS | **Full (strict)**, a wildcard Cloudflare Origin CA certificate `*.vemore.fr.eu.org` (expires 2041) installed on DSM | Flexible would reach the NAS in plain HTTP, Full would accept any certificate; strict refuses an unknown one (error 526) |
| | Configuration Rule "zapzap: no email obfuscation" | `http.host eq "zapzap.vemore.fr.eu.org"` → Email Obfuscation off (zone-wide it stays on, another site needs it) | on, it rewrites the `mailto:` links of `/privacy` into a Cloudflare script |
| | Caching, Security | no cache rule (the API answers `cf-cache-status: DYNAMIC`); Bot Fight Mode **off** | the Android app cannot answer a bot challenge |
| 2. DSM `192.168.1.25` | Web Station › Web Portal | one name-based portal per host name: `zapzap.ombivince.synology.me` (old, direct, Let's Encrypt) and `zapzap.vemore.fr.eu.org` (new, ports 80/443, no HSTS), both to the service "zapzap_proxy (project)" | Web Station is DSM's nginx: it sets `X-Real-IP` and appends to `X-Forwarded-For` |
| | Control Panel › Security › Certificate › Settings | the new portal is assigned the certificate "CloudFlare Origin Certificate" | the old portal keeps Let's Encrypt |
| 3. Synology relay | Container Manager project `zapzap_proxy`, `/volume1/docker/zapzap_proxy` | `nginx:mainline-alpine`, host port 9999 → container 80 | Web Station reaches it at 127.0.0.1:9999; reference copy in `deploy/synology-relay/` |
| 4. NAS `192.168.1.147` | Ubuntu, not a Synology | the repository's `zapzap-proxy` nginx on :8092 → backend ([[Deployment]]) | |
| Google Cloud | project `zapzap-481109`, the OAuth web client | `https://zapzap.vemore.fr.eu.org`, besides the old domain and `localhost:5173`, among the authorised JavaScript origins and the redirect URIs | the PWA's Google sign-in on the new origin |

### The relay

`deploy/synology-relay/` holds `compose.yaml` and `nginx.conf` as they run on the Synology
(README there). **The repository copy is a reference: no script deploys it; the Synology's
copy runs.** To change it: edit the file with File Station (no SSH to the Synology), restart
the container from Container Manager, run § The check, copy the change into the repository.

What its `nginx.conf` does, and why each line is there:

- `set_real_ip_from 172.16.0.0/12` and `real_ip_header X-Real-IP`: Web Station reaches the
  container through Docker's NAT, so the source address nginx sees is the bridge gateway; the
  client's address is in the `X-Real-IP` Web Station set. These two make `$remote_addr` the
  client's.
- `proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for`: what arrived (the client,
  Cloudflare's edge on the new domain, as Web Station appended them) plus `$remote_addr`.
- `proxy_set_header Host $host`: the public name goes on to the backend, which reads it to
  count the proxies (`TRUSTED_PROXY_HOPS_BY_HOST`). Added 2026-12-10 after #201's deploy:
  without it the backend saw `Host: 192.168.1.147`, counted 2 hops on the new domain and keyed
  guests on a Cloudflare edge address.

### The client address

Cloudflare appends the address it was connected from to `X-Forwarded-For`, after whatever
the client sent; Web Station and the relay append as well. Measured 2026-12-10: the backend
sees 3 entries on the new domain, the client third from the right, and 2 on the old one, which
skips Cloudflare (`[…, client, DSM]`). So the count follows the request's `Host`, which every
hop must pass on:
`TRUSTED_PROXY_HOPS_BY_HOST=zapzap.vemore.fr.eu.org=3`, `TRUSTED_PROXY_HOPS=2` for the old
domain and any other host (`docker-compose.prod.yml`; `ProxyHops`,
`zapzap-rust/src/infrastructure/client_ip.rs`; the rule: [[Api]] § Guest accounts). A count
above the proxies a request really crossed lets the client choose its key, one below only
makes clients share a proxy's: an unnamed host, and the code's default, take the shorter
chain, so a lost variable fails toward sharing.

| Request | Host | `X-Forwarded-For` at the backend | Hops | Key |
|---|---|---|---|---|
| through Cloudflare | new | `[…, client, edge, DSM]` | 3 | the client, whatever it wrote left of it |
| the old domain, straight to DSM | old | `[…, client, DSM]` | 2 | the client, the same |
| straight to DSM (the home IP on 443) | new, written by the client | `[client, DSM]` | 3 | nginx's address, shared by every such request |
| the same, one forged entry | new | `[<forged>, client, DSM]` | 3 | `<forged>`: the one key a client can choose; `GUEST_GLOBAL` (300/h) bounds it until 443 answers Cloudflare's ranges alone |
| through another Cloudflare zone pointed at the NAS | any other | `[…, client, edge, DSM]` | 2 | Cloudflare's edge: shared, never chosen |

`Host` is the client's to write, but Cloudflare and Web Station route by it, and it only
picks the count: why the backend reads it rather than an nginx `map` turns it into a header,
the module doc of `client_ip.rs`. `CF-Connecting-IP` is not read: it can be trusted only on a
request that came through Cloudflare, which the backend cannot tell while 443 answers
everyone. **The relay must pass `Host` on**; if it did not, every request would take 2 hops
and the new domain's guests would share Cloudflare's edge addresses — never a chosen key.

### The check

After any change to the relay, a Web Station portal or certificate, a DSM upgrade or a
Cloudflare rule: on a phone on mobile data (Wi-Fi off), note its public address (any "what is
my IP" page), create a guest at `https://zapzap.vemore.fr.eu.org/app/` (« Jouer sans
compte »), then `ssh vemore@192.168.1.147 'cd /home/vemore/docker/zapzap && docker compose
-p zapzap -f compose.yaml logs backend | grep "Guest account created" | tail -1'` must read
`for <that address> (3 X-Forwarded-For entries, 3 hops for host zapzap.vemore.fr.eu.org)`
(`<prefix>::/64` over IPv6). `2` entries and a `172.x` address (the fallback peer) means a
hop stopped appending; `2 hops` or another host means `Host` is not passed on. Then the same
from `https://zapzap.ombivince.synology.me/app/` (or an APK from before 2026-12-10): `(2
X-Forwarded-For entries, 2 hops for host zapzap.ombivince.synology.me)` and the phone's
address. A guest's line before 2026-12-10 has no hops nor host. Verified 2026-12-10 after
adding `Host $host`: the new domain 3 entries, 3 hops, keyed on the client's IPv6 /64; the old
domain 2 entries, 2 hops. Also: `dig +short zapzap.vemore.fr.eu.org` answers Cloudflare's
addresses only; `curl -sI https://zapzap.vemore.fr.eu.org/api/health` answers 200 with
`server: cloudflare` and a `cf-ray` header.

### Through Cloudflare

**SSE.** Cloudflare streams a proxied response rather than buffering it, but closes a
connection idle past its proxy read timeout, about 100 s (error 524 before the first byte;
raisable on the Enterprise plan only). `/suscribeupdate` sends a keep-alive comment every 15
s (`KeepAlive::default()`, `zapzap-rust/src/api/sse.rs:257`), so a quiet stream is never idle
that long; nginx's `proxy_read_timeout 86400s` on that location stays the longer limit. A
keep-alive interval raised past 100 s would cut every quiet stream. No `/api/` answer comes
near 100 s.

**Caching.** Cloudflare caches by file extension and honours the origin's `Cache-Control`:
the PWA's files answer `no-cache` (`no-store` for `index.html` and the bootstrap,
[[Deployment]] § The Flutter PWA), so a deploy shows at once; `/api/` and `/suscribeupdate`
carry no cached extension. No Cache Rule is needed.

**The old domain, during the transition.** An installed APK calls the `productionUrl` it was
built with ([[FrontendFlutter]] § API configuration), so `zapzap.ombivince.synology.me` keeps
its Web Station portal, its certificate, its `ALLOWED_ORIGINS` entry and its 2 hops until the
Android release carrying the new URL is at 100 % and the old domain's traffic is near zero
(the wip entry `2026-12-10-drop-domain-ombivince-synology-me`). The NAS's address stays public
until then: that name resolves to the home IP and 443 answers everyone. Dropping it lets 443
answer Cloudflare's IP ranges alone, which closes the forged-entry row above.

## Decisions & History

- **Production moves behind Cloudflare (2026-12-10, feat/domain-cloudflare, user
  decision).** The DDNS name resolved to the home IP; a proxied record on `vemore.fr.eu.org`
  hides it. The client address takes a hop count of 3 rather than `CF-Connecting-IP` or a
  list of Cloudflare's ranges in the backend: the header is any client's to write while 443
  answers everyone, and a range list would be one more thing to keep current in the
  repository, for a hole that restricting 443 to those ranges closes at the network once the
  old domain goes. The counts live in the production compose file, as `ALLOWED_ORIGINS` does,
  and the code's default stays 2, the direction that fails toward shared keys. After review
  (same PR, user decision): one count of 3 for every request made the old domain — every APK
  on Play then — fall back to nginx's address, all its guests sharing 5 per hour; the count
  follows `Host` (`TRUSTED_PROXY_HOPS_BY_HOST`), read by the backend rather than set by an
  nginx `map $host`, which would trust the same client-sent `Host` from a second file. A
  forged `Host` does no worse than the forged entry 3 hops already allowed off Cloudflare.
  The deploy refuses a `.env` that sets the three compose-owned variables, so the tested
  defaults are the values that run.
- **The relay passes `Host` on (2026-12-10, docs/edge-chain).** After #201's deploy the new
  domain keyed guests on a Cloudflare edge address: the relay did not forward `Host`. One line
  fixed it on the Synology; the relay's config is now versioned in `deploy/synology-relay/`.
- **A false premise corrected (2026-12-10, docs/edge-chain).** From 2026-09-29 the wiki said
  DSM appended `X-Forwarded-For` through a custom header on a "zapzap rule" of Login Portal ›
  Reverse Proxy. No such rule exists: Web Station's portals route, and Web Station appends by
  itself. The 2026-09-29 verification (2 entries from a phone on 4G) was right, its stated
  cause was not.
