# DeployScript

> Scope: what `scripts/deploy_nas.sh` assumes of the NAS — which Compose it calls, which
> services it holds essential for the health wait — beyond the steps of [[Deployment]]
> § How a deploy happens. Procedure: the `deploy` skill.
> Related: [[Deployment]] · [[Testing]]
> Updated: 2026-12-10

## Facts

### Which Compose

The remote preflight picks it once (`pick_compose`, `scripts/deploy_nas.sh`): `docker
compose` when `docker compose version` answers, else `docker-compose` on PATH, else a refusal
before anything is built. It prints `🐳 Compose: docker compose 5.5.1`, and every call —
`config`, `pull`, `down`, `up -d`, `ps`, `port`, `logs`, deploy and rollback alike — goes
through it. The NAS answers v2 since 2026-09-28; v1 stays a fallback.

**v2 manages the containers v1 created**: both select them by the label
`com.docker.compose.project=zapzap`, and every service sets `container_name`, so v2's
`<project>-<service>-1` naming never applies; the network is `zapzap_zapzap-network` under
both, with the labels v2 checks. On the NAS, 2026-09-28, before any v2 deploy, `docker compose
-p zapzap -f compose.yaml ps` listed the four v1 containers (label `version=1.29.2`) healthy,
and `port nginx 80` answered one line, `0.0.0.0:8092`. What v2 changes:

- **`depends_on: condition: service_healthy` holds `up -d`** until `backend` is healthy
  (`frontend` too before 2026-09-29); if it turns unhealthy, `up -d` exits 1 (`dependency failed to start`) and
  leaves `zapzap-proxy` in `Created` (checked locally, 5.5.1). `START FAILED` then names each
  essential container not healthy, its state and last 30 log lines. (The 2026-09-23 entry
  recorded v1.29.2 as ignoring the condition.)
- **`ps` lists running containers only** unless `-a`: the health checks call `ps -a -q`, so
  the proxy reads `nginx(created)`, not `nginx(no container)`.
- **Orphans** fail a `down` on the network where v1 only warned: `--remove-orphans`, below.

### What the script calls essential, and what it does not

`ESSENTIAL_SERVICES` is `backend frontend-flutter nginx` — the proxy, the service its
`depends_on: condition: service_healthy` waits on (`backend`, what `/api/` and
`/suscribeupdate` reach), and since 2026-09-29 the PWA, the only web client, what `/app/`
reaches and every old React URL redirects to. nginx still resolves the PWA per request, so
an unhealthy one leaves `/api/` (the Android app) serving — but the web has nothing else,
so the deploy calls it an outage and names the rollback. `PROXY_SERVICE` is `nginx`, and the
published port comes from `port "$PROXY_SERVICE" 80` rather than being assumed to be 80.
Both names live in one place in the script, with a comment tying them to the two other files.

Any other service is **not** essential. `docker-compose.prod.yml` declares none today; the
split stays for one added later outside the proxy's `depends_on`. (A rollback to a compose
file from before 2026-09-29 is not such a case: its proxy `depends_on` the React client's
`frontend` being healthy, so under Compose v2 an unhealthy `frontend` fails `up -d` —
`START FAILED`, exit 1.) The exit status:

| Exit | Meaning |
|---|---|
| `0` | deployed, every container healthy |
| `1` | refused before touching anything, or an outage (an essential service, or `/api/health`) |
| `2` | deployed and serving, but a non-essential service is not healthy |

Exit 2 prints a `⚠ WARNING` naming the container and its state, says which services *are*
serving and that `/app/`, `/api/` and `/suscribeupdate` are unaffected, shows the
container's last 30 log lines, says a rollback is **optional**, and ends with `⚠ Deployed,
DEGRADED: …` instead of `✨ Deployment complete!`.
Non-zero so no script can miss it, distinct so no script mistakes it for an outage.

**Everything that can fail slowly happens before the `down`**: the build and the push on the
dev machine, the `config` and the `pull` on the NAS. Any of them failing stops nothing and
leaves `compose.yaml` as it was — production serves what it served. The backup comes before
the `down` too; only `down` and `up -d` remain, local to the NAS. The build's room — ≥ 6 GB for
Docker (the Flutter builder stage alone ~3.5 GB) and ≥ 2 GB of RAM for `dart2js` — is needed
on the dev machine now; the NAS stores only the pulled images.

**Downtime is measured to the first 200, not to `up -d` returning.** `up -d` exits 0 as soon
as the containers are created — a container crash-looping under `restart: unless-stopped`
satisfies it — so the health wait is the gate: it exits non-zero, names each container with
its state, prints its last 30 log lines and the `--rollback` command with the previous tag.
Measured locally against the real four-container stack: **12.9 s** (2026-09-23, the
containers' own start-up, the proxy's `depends_on` health conditions included). A failing
`down` immediately retries `up -d` before giving up, because that is the one step that can
leave nothing running.

`--remove-orphans` is on every `down`: a container the compose file no longer declares
otherwise survives, and the `down` then reports `Network ... Resource is still in use` —
reproduced locally on Compose v2, what the NAS runs since 2026-09-28; v1 1.29.2 only warned.

`scripts/deploy_nas_selftest.sh` pins all of this offline (the `hooks` CI job, 223 cases): a
sandbox repository and deploy directory, `ssh` stubbed to run the remote half locally, and
`docker`, `curl`, `jq` and `sleep` stubbed, the `docker` stub answering a state per service.
Compose is one stub behind `docker compose` (v2, its `ps` hiding a `Created` container
without `-a`) and `docker-compose` (v1), the host's own kept off PATH: the suite runs on v2
alone, asserting no call reached v1; then v1 alone, both (v2 wins) and neither (refused). It asserts each refusal and that it builds, pulls and stops nothing, the
order `pull`, `down --remove-orphans`, `up -d`, the online backup and its naming, the pinned
and stored `compose.yaml`, that a failed `down` restarts the old file, the `wget` refusal,
`--build-only`, the split health verdict (exit 1 / 2), and `--rollback` (stored compose,
rendered from git, no pull when the images are present, refusals).
