#!/bin/bash

# ZapZap - build, push and deploy production to the NAS through the LAN registry.
#
# Usage: scripts/deploy_nas.sh                   build HEAD, push it, deploy it
#        scripts/deploy_nas.sh --build-only      build HEAD and push it; the NAS is not touched
#        scripts/deploy_nas.sh --rollback <sha>  redeploy an earlier deploy: its images and
#                                                the compose file it ran with
#        scripts/deploy_nas.sh --help
#
# Runs on the dev machine, from a clean checkout of the commit to deploy. It builds three
# images from HEAD — zapzap-backend (CARGO_FEATURES=bedrock), zapzap-frontend-flutter and
# zapzap-proxy (nginx/Dockerfile) —, tags each with the first
# 12 characters of the commit sha and `latest`, pushes them to $REGISTRY, writes
# docker-compose.prod.yml to $NAS_DEPLOY_DIR/compose.yaml with the registry and the tag
# written in, and has the NAS pull and start them. The NAS holds no clone and builds
# nothing. Each deployed compose file is kept there as composes/compose.<tag>.yaml (the
# last 10), which is what a rollback restores.
#
# Configuration: scripts/deploy.env (gitignored; copy scripts/deploy.env.example), or the
# same variables in the environment: REGISTRY, NAS_SSH, NAS_DEPLOY_DIR, PUBLIC_URL, and
# VITE_GOOGLE_OAUTH_CLIENT_ID (else read from the repository's .env; the PWA's Google
# client id, under the name the removed React build gave it).
#
# The part that runs on the NAS is this same file, sent over ssh and run as
# `deploy_nas.sh --remote <check|deploy|rollback> <dir> [tag]`. Its order is what makes a
# failed deploy a no-op rather than an outage: every refusal, the `pull` and the database
# backup happen while the old containers serve; then `down` with the old compose file, and
# only once it succeeded the new compose file, `up -d`, and a health wait that does not
# call a deploy done until the site answers.
#
# Compose on the NAS: the v2 plugin (`docker compose`) since 2026-09-28, the v1 binary
# (`docker-compose`) before. The remote part picks one in its preflight — `docker compose`
# when it answers, else `docker-compose` — and every compose call goes through it.
#
# Exit status: 0 deployed, every container healthy; 1 refused (nothing stopped) or an
# outage (the message says which); 2 deployed and serving, but a non-essential service is
# not healthy — none in docker-compose.prod.yml today. (A rollback to a compose file from
# before 2026-09-29 is not one: its proxy depends on the React client's `frontend` being
# healthy, so under Compose v2 an unhealthy one fails `up -d` — START FAILED, exit 1.)
#
# Procedure and why: .claude/skills/deploy/SKILL.md, .llmwiki/Deployment.md
# Self-test: scripts/deploy_nas_selftest.sh

set -uo pipefail

SELF="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/$(basename "${BASH_SOURCE[0]}")"

# Which services serve the site, and which one is the reverse proxy. Both are tied to two
# other files: `nginx` is the proxy service of docker-compose.prod.yml, whose published port
# the health wait asks for and whose health decides the site; `backend` is its
# `depends_on: condition: service_healthy` entry, what nginx/nginx.conf proxies `/api/` and
# `/suscribeupdate` to; `frontend-flutter` is the only web client since the React one went
# (2026-09-29), what `/app/` proxies to and every other path redirects to. nginx still
# resolves it per request, so an unhealthy PWA leaves `/api/` — the Android app — serving,
# but the web has nothing else: the deploy calls it an outage. Anything else is NOT
# essential. Renaming or adding a service means changing docker-compose.prod.yml,
# nginx/nginx.conf and this line together.
PROXY_SERVICE=nginx
ESSENTIAL_SERVICES="backend frontend-flutter $PROXY_SERVICE"

# The images, by compose service: <service>:<image name>:<build context>
IMAGES="backend:zapzap-backend:zapzap-rust frontend-flutter:zapzap-frontend-flutter:frontend-flutter nginx:zapzap-proxy:nginx"

# How many deployed compose files the NAS keeps (composes/), hence how far back a rollback
# can restore the exact compose file a tag ran with.
KEEP_COMPOSES=10

# The backend variables whose value is docker-compose.prod.yml's default and nothing else:
# the NAS's .env (or its shell) must not set them (remote_preflight).
COMPOSE_OWNED_VARS="ALLOWED_ORIGINS TRUSTED_PROXY_HOPS TRUSTED_PROXY_HOPS_BY_HOST"

# The uid the backend image runs as (zapzap-rust/Dockerfile). DEPLOY_DATA_UID exists for
# the self-test only, whose sandbox files belong to whoever runs it.
DATA_UID="${DEPLOY_DATA_UID:-1000}"

die() { printf '%s\n' "$@" >&2; exit 1; }

# ================================================================ on the NAS

# Milliseconds since the epoch, so the reported downtime does not truncate to seconds.
now_ms() {
    local t
    if [ -n "${EPOCHREALTIME:-}" ]; then
        t=${EPOCHREALTIME/,/.}
        printf '%s%s\n' "${t%%.*}" "$(printf '%s' "${t#*.}000" | cut -c1-3)"
        return 0
    fi
    t=$(date +%s%3N 2>/dev/null || true)
    case "$t" in
        ''|*[!0-9]*) printf '%s000\n' "$(date +%s)" ;;
        *) printf '%s\n' "$t" ;;
    esac
}

seconds_of() { printf '%d.%ds' "$(( $1 / 1000 ))" "$(( ($1 % 1000) / 100 ))"; }

is_essential() { case " $ESSENTIAL_SERVICES " in *" $1 "*) return 0 ;; *) return 1 ;; esac; }

# The Compose the NAS has, chosen once by pick_compose: `docker compose` (the v2 plugin),
# else `docker-compose` (v1). Every compose call goes through `compose`, or `dc` for the
# running compose.yaml.
COMPOSE=()
pick_compose() {
    if docker compose version >/dev/null 2>&1; then
        COMPOSE=(docker compose)
    elif command -v docker-compose >/dev/null 2>&1; then
        COMPOSE=(docker-compose)
    else
        return 1
    fi
}
compose() { "${COMPOSE[@]}" "$@"; }
dc() { compose -f compose.yaml "$@"; }

# The image references of a compose file, one per line.
images_of() { sed -nE 's/^[[:space:]]*image:[[:space:]]*([^[:space:]]+).*/\1/p' "$1"; }

# Echoes "<service>(<state>)" for every service of $1 that is not healthy or running.
# `ps -a`: Compose v2 lists only running containers without it, so a proxy left in Created
# by a failed dependency would read as "no container" instead of "created".
not_healthy() {
    local service cid state out=""
    for service in $1; do
        cid=$(dc ps -a -q "$service" 2>/dev/null | head -1)
        if [ -z "$cid" ]; then
            out="$out $service(no container)"
            continue
        fi
        state=$(docker inspect -f \
            '{{if .State.Health}}{{.State.Health.Status}}{{else}}{{.State.Status}}{{end}}' \
            "$cid" 2>/dev/null || true)
        case "$state" in
            healthy|running) ;;
            *) out="$out $service(${state:-unknown})" ;;
        esac
    done
    printf '%s' "$out"
}

log_tails() {
    local entry service
    for entry in $1; do
        service=${entry%%(*}
        echo ""
        echo "  --- last 30 lines of $service ---"
        dc logs --tail 30 "$service" 2>/dev/null || true
    done
}

# What every remote mode checks first, before anything is pulled or stopped.
remote_preflight() {
    [ -f .env ] || die "✗ REFUSING TO DEPLOY: $PWD/.env is missing." \
        "  It holds the production secrets (JWT_SECRET, Google, AWS) and is placed there by" \
        "  hand, never by this script: .claude/skills/deploy/SKILL.md, first deploy."
    # The CORS origins and the proxy hop counts are defaults of docker-compose.prod.yml,
    # tested there (zapzap-rust/tests/prod_compose_tests.rs); a .env line or a variable of
    # this shell would replace them unseen — the guest rate limit's key, or which sites may
    # read the API. Refused, not warned: a warning scrolls past a deploy's output, and
    # nothing has been built yet. The names only: .env holds secrets.
    local key overridden=""
    for key in $COMPOSE_OWNED_VARS; do
        # `KEY=value`, `export KEY=value`, and the YAML-style `KEY: value` Compose also reads
        if grep -qE "^[[:space:]]*(export[[:space:]]+)?$key[[:space:]]*[=:]" .env; then
            overridden="$overridden $key (.env)"
        elif [ -n "${!key+set}" ]; then
            overridden="$overridden $key (the NAS shell's environment)"
        fi
    done
    [ -z "$overridden" ] || die "✗ REFUSING TO DEPLOY: set outside docker-compose.prod.yml:$overridden." \
        "  Its default there is what production must run (.llmwiki/Deployment.md § Behind" \
        "  Cloudflare). Remove the line from $PWD/.env (or unset the variable), or change the" \
        "  default in docker-compose.prod.yml in a pull request. Nothing was pulled or stopped."
    [ -f data/zapzap.db ] || die "✗ REFUSING TO DEPLOY: $PWD/data/zapzap.db is missing." \
        "  The backend would start on an empty database, which reads as every account lost." \
        "  Copy the production database there first (.claude/skills/deploy/SKILL.md)."
    local wrong
    wrong=$(find data -maxdepth 2 \( -path data -o -name 'zapzap.db*' -o -path 'data/bot-strategies*' \) \
        ! -name '*.bak-*' ! -uid "$DATA_UID" 2>&1)
    if [ -n "$wrong" ]; then
        printf '%s\n' "✗ REFUSING TO DEPLOY: not owned by uid $DATA_UID, the user the backend runs as:" >&2
        printf '%s\n' "$wrong" | sed 's/^/    /' >&2
        die "  SQLite would fail to write the database or its journal, or the LLM bots their" \
            "  memory. Nothing was pulled or stopped. Fix it (a container can chown, you cannot):" \
            "    docker run --rm -v \"$PWD/data:/data\" alpine sh -c \\" \
            "      \"chown $DATA_UID:$DATA_UID /data && chown -R $DATA_UID:$DATA_UID /data/bot-strategies /data/zapzap.db*\""
    fi
    pick_compose || die "✗ REFUSING TO DEPLOY: no Compose on the NAS: neither \`docker compose\` (the v2 plugin)" \
        "  answers \`docker compose version\`, nor is docker-compose (v1) on PATH ($PATH)." \
        "  Nothing was pulled or stopped."
    echo "🐳 Compose: ${COMPOSE[*]} $(compose version --short 2>/dev/null || echo '(version unknown)')"
    command -v python3 >/dev/null 2>&1 || die "✗ REFUSING TO DEPLOY: python3 is not on PATH (the database backup needs it)."
}

# A consistent copy of the live database, through SQLite's online backup API rather than a
# file copy that can catch a write half-way; checked with integrity_check. Prints nothing
# but an error.
backup_database() {  # destination
    python3 - data/zapzap.db "$1" <<'PY'
import sqlite3, sys
src = sqlite3.connect(sys.argv[1])
dst = sqlite3.connect(sys.argv[2])
with dst:
    src.backup(dst)
check = dst.execute("PRAGMA integrity_check").fetchone()[0]
dst.close()
src.close()
sys.exit(0 if check == "ok" else "integrity_check of the backup: " + check)
PY
}

remote() {  # mode, deploy dir, [tag]
    local mode="$1" dir="$2" tag="${3:-}"
    # The project the clone ran as (its directory was named zapzap): the first deploy from
    # the deploy directory then replaced those containers instead of clashing with them. It
    # is also why Compose v2 manages the containers v1 created: same project label, same
    # container_name values, same network (zapzap_zapzap-network).
    export COMPOSE_PROJECT_NAME=zapzap
    cd "$dir" 2>/dev/null || die "✗ REFUSING TO DEPLOY: no deploy directory $dir on the NAS."

    # Whatever happens next, the candidate files never outlive a deploy or a rollback, a
    # refusal of the preflight included: compose.yaml stays what runs until the new file is
    # swapped in, after a successful `down`. Not for `check`, which runs before the candidate
    # is sent. (Expanded now: the function's locals are gone when the trap runs.)
    if [ "$mode" != check ]; then
        # shellcheck disable=SC2064
        trap "rm -f '$PWD/compose.yaml.next' '$PWD/compose.yaml.rendered'" EXIT
    fi
    remote_preflight
    if [ "$mode" = check ]; then
        echo "✓ NAS ready: $dir has .env and data/zapzap.db, owned by uid $DATA_UID"
        return 0
    fi

    # A rollback restores the compose file the tag ran with — its environment and health
    # checks, not only its images. Kept by every deploy; failing that, rendered from git by
    # the dev machine (compose.yaml.rendered). Never the current file with its tags swapped.
    if [ "$mode" = rollback ]; then
        if [ -f "composes/compose.$tag.yaml" ]; then
            cp "composes/compose.$tag.yaml" compose.yaml.next
            echo "📄 Restoring composes/compose.$tag.yaml, the compose file $tag was deployed with"
        elif [ -f compose.yaml.rendered ]; then
            mv compose.yaml.rendered compose.yaml.next
            echo "📄 No compose file stored for $tag here: using docker-compose.prod.yml of $tag, rendered from git"
        else
            die "✗ REFUSING TO ROLL BACK to $tag: the NAS keeps no compose file for it" \
                "  (composes/ holds the last $KEEP_COMPOSES deploys: $(ls composes 2>/dev/null | tr '\n' ' '))" \
                "  and none could be rendered from git: run the rollback from a checkout that has" \
                "  commit $tag (\`git fetch origin\`). Nothing was pulled or stopped."
        fi
    fi
    [ -f compose.yaml.next ] || die "✗ REFUSING TO DEPLOY: no compose.yaml.next in $dir."
    local pinned
    pinned=$(grep -cE "^[[:space:]]*image:[[:space:]]*[^[:space:]]*/zapzap-[a-z-]+:$tag[[:space:]]*\$" compose.yaml.next)
    if [ "$pinned" -eq 0 ] || grep -E '^[[:space:]]*image:' compose.yaml.next | grep -vqE ":$tag[[:space:]]*\$"; then
        die "✗ REFUSING TO DEPLOY: not every image of the compose file is pinned to $tag." \
            "  Nothing was pulled or stopped."
    fi

    # A compose file Compose cannot read — a .env without JWT_SECRET, which the Rust
    # backend has no default for — or one missing an essential service is refused here.
    local declared service
    if ! declared=$(compose -f compose.yaml.next config --services); then
        die "" "✗ REFUSING TO DEPLOY: ${COMPOSE[*]} cannot read the compose file — its reason is above." \
            "  Nothing was pulled or stopped. The usual cause: a variable the compose file" \
            "  requires is missing from .env — JWT_SECRET. Fix .env (never print it), then retry."
    fi
    for service in $ESSENTIAL_SERVICES; do
        case " $(printf '%s\n' "$declared" | tr '\n' ' ') " in
            *" $service "*) ;;
            *)
                printf '%s\n' "" "✗ REFUSING TO DEPLOY: deploy_nas.sh expects a service named '$service'," \
                    "  which this compose file does not declare. It declares:" >&2
                printf '%s\n' "$declared" | sed 's/^/    /' >&2
                die "  Nothing was pulled or stopped. ESSENTIAL_SERVICES and PROXY_SERVICE in" \
                    "  scripts/deploy_nas.sh, docker-compose.prod.yml and nginx/nginx.conf" \
                    "  have to be changed together." ;;
        esac
    done

    # A rollback whose images are all still on the NAS needs no registry: it must work with
    # the registry down or the login expired, which is when rollbacks tend to happen.
    local img missing=""
    if [ "$mode" = rollback ]; then
        for img in $(images_of compose.yaml.next); do
            docker image inspect "$img" >/dev/null 2>&1 || missing="$missing $img"
        done
    fi
    if [ "$mode" = rollback ] && [ -z "$missing" ]; then
        echo "✓ Every $tag image is already on the NAS: no pull"
    else
        echo "📥 Pulling the $tag images (production is still serving the old ones)..."
        if ! compose -f compose.yaml.next pull; then
            die "" "✗ PULL FAILED — nothing was stopped; production still serves what it served." \
                "  compose.yaml is unchanged. Usual causes: the tag $tag was never pushed (a rollback" \
                "  to a commit no deploy built), the NAS is not logged in to the registry" \
                "  (\`docker login\`), or the registry is not in its insecure-registries."
        fi
        echo "✓ Images pulled"
    fi

    # Seconds and the tag in the name, and never over an existing file: two deploys in the
    # same minute each keep their own backup.
    local backup
    backup="data/zapzap.db.bak-$(date +%F-%H%M%S)-$tag"
    [ -e "$backup" ] && die "✗ REFUSING TO DEPLOY: $backup already exists and is never overwritten." \
        "  Nothing was stopped. Retry in a second."
    echo "💾 Backing up the database to $backup (SQLite online backup)..."
    if ! backup_database "$backup"; then
        rm -f "$backup"
        die "✗ BACKUP FAILED — nothing was stopped. python3's reason is above: usually a database" \
            "  locked or unreadable, or no room left for the copy (df -h $dir/data). Fix it, then retry."
    fi
    echo "✓ Database backed up"

    local previous="" current=compose.yaml
    if [ -f compose.yaml ]; then
        previous=$(images_of compose.yaml | sed -nE 's#.*/zapzap-backend:##p' | head -1)
    else
        current=compose.yaml.next   # the first deploy: nothing of ours runs yet
    fi
    echo ""

    # The downtime starts here and ends when the site answers again. The `down` runs with
    # the compose file that is running, and the new one is swapped in only once it has
    # succeeded: a failed `down` then restarts what ran before, never the unchecked images.
    # --remove-orphans: a container the compose file no longer declares otherwise survives
    # the `down`, which then fails to remove the network (v2); docker-compose v1 only warned.
    echo "🛑 Stopping containers (downtime starts now)..."
    local downtime_start_ms
    downtime_start_ms=$(now_ms)
    if ! compose -f "$current" down --remove-orphans; then
        echo "" >&2
        echo "✗ \`${COMPOSE[*]} down\` FAILED — the stack may be half stopped, so" >&2
        echo "  production may be DOWN." >&2
        if [ "$current" = compose.yaml ]; then
            echo "  Starting what ran before (compose.yaml, unchanged) again immediately..." >&2
            dc up -d >&2 || true
        fi
        die "" "  Check what is running (\`docker ps -a\`) before anything else. A \`down\` that" \
            "  fails on \"network has active endpoints\" usually leaves a container the compose" \
            "  file no longer declares: \`docker rm -f <name>\`, then deploy again."
    fi
    echo "✓ Containers stopped"

    [ -f compose.yaml ] && mv -f compose.yaml compose.yaml.prev
    mv -f compose.yaml.next compose.yaml
    mkdir -p composes
    cp compose.yaml "composes/compose.$tag.yaml"
    touch "composes/compose.$tag.yaml"
    # shellcheck disable=SC2012  # file names are compose.<hex tag>.yaml
    ls -1t composes/compose.*.yaml | grep -vxF "composes/compose.$tag.yaml" \
        | tail -n +"$KEEP_COMPOSES" | while read -r old; do rm -f "$old"; done
    echo "📝 compose.yaml now pins $tag${previous:+ (it pinned $previous: the rollback target)}"

    echo "🚀 Starting containers..."
    # Compose v2 honours the proxy's `depends_on: condition: service_healthy`: `up -d` waits
    # for the backend, and fails when it turns unhealthy, leaving zapzap-proxy in
    # Created. Which container, in which state, and its logs, are then what to act on.
    if ! dc up -d; then
        local failed
        failed=$(not_healthy "$ESSENTIAL_SERVICES")
        if [ -n "$failed" ]; then
            echo "" >&2
            echo "  containers not healthy:$failed" >&2
            log_tails "$failed" >&2
        fi
        die "" "✗ START FAILED — production is DOWN. Act now:" \
            "  - \`docker ps -a\`: if zapzap-proxy sits in Created, \`docker start zapzap-proxy\`" \
            "    restores /api/ and /app/ at once." \
            "  - Otherwise roll back: scripts/deploy_nas.sh --rollback ${previous:-<previous tag>}."
    fi
    echo "✓ Containers started"
    echo ""

    # `up -d` returning 0 means the containers were created, not that anything works: a
    # container crash-looping under `restart: unless-stopped` satisfies it. Poll the real
    # state, and split the verdict: an essential service, or /api/health, is an outage
    # (exit 1); any other service is a degraded deploy (exit 2), never "production is DOWN".
    local proxy_port health_url optional_services unhealthy degraded="" tries entry
    proxy_port=$(dc port "$PROXY_SERVICE" 80 2>/dev/null | sed 's/.*://' || true)
    case "$proxy_port" in ''|*[!0-9]*) proxy_port=80 ;; esac
    health_url="http://localhost:$proxy_port/api/health"
    optional_services=$(dc config --services | while read -r s; do
        is_essential "$s" || printf '%s ' "$s"
    done)

    echo "⏳ Waiting for $ESSENTIAL_SERVICES to be healthy and $health_url to answer..."
    tries=45          # x 2 s = 90 s, more than the start_period of any service
    while :; do
        unhealthy=$(not_healthy "$ESSENTIAL_SERVICES")
        if [ -z "$unhealthy" ] && curl -fsS -m 5 -o /dev/null "$health_url" 2>/dev/null; then
            break
        fi
        tries=$((tries - 1))
        if [ "$tries" -le 0 ]; then
            echo "" >&2
            echo "✗ DEPLOY FAILED — production is DOWN after $(seconds_of \
                "$(( $(now_ms) - downtime_start_ms ))") and is not coming back:" >&2
            if [ -n "$unhealthy" ]; then
                echo "  containers not healthy:$unhealthy" >&2
                log_tails "$unhealthy" >&2
            else
                echo "  every essential container is up, but $health_url does not answer 200" >&2
                log_tails "$ESSENTIAL_SERVICES" >&2
            fi
            die "" "  Roll back: scripts/deploy_nas.sh --rollback ${previous:-<previous tag>}" \
                "  (.claude/skills/deploy/SKILL.md §4). If zapzap-proxy sits in Created," \
                "  \`docker start zapzap-proxy\` restores /api/ and /app/ at once."
        fi
        sleep 2
    done
    echo "✓ Site answering again — downtime was $(seconds_of "$(( $(now_ms) - downtime_start_ms ))")"
    echo ""

    if [ -n "$optional_services" ]; then
        tries=30      # x 2 s = 60 s
        while :; do
            degraded=$(not_healthy "$optional_services")
            [ -z "$degraded" ] && break
            tries=$((tries - 1))
            [ "$tries" -le 0 ] && break
            sleep 2
        done
    fi
    if [ -n "$degraded" ]; then
        echo "⚠  WARNING — the site is up, but a non-essential service is not:$degraded" >&2
        echo "   Serving normally: $ESSENTIAL_SERVICES are healthy and $health_url" >&2
        echo "   answered 200, so \`/app/\` (the PWA), \`/api/\` and \`/suscribeupdate\` are" >&2
        echo "   unaffected." >&2
        for entry in $degraded; do
            echo "   Cost: whatever ${entry%%(*} serves. It is not on the path to \`/app/\` or" >&2
            echo "   \`/api/\`, so those keep working." >&2
        done
        log_tails "$degraded" >&2
        echo "" >&2
        echo "   Rolling back is OPTIONAL here (.claude/skills/deploy/SKILL.md §4): the site is" >&2
        echo "   serving, so fixing it in a new pull request and deploying again is usually" >&2
        echo "   better than a rollback. Do not read this as an outage." >&2
        echo "" >&2
    fi

    echo "📊 Container status:"
    dc ps
    echo ""
    echo "🩺 API health ($health_url):"
    curl -fsS -m 10 "$health_url" | jq . || echo "(could not print the health payload)"
    echo ""
    if [ -n "$degraded" ]; then
        echo "⚠  Deployed $tag, DEGRADED:$degraded"
        return 2
    fi
    echo "✨ Deployed $tag"
    return 0
}

if [ "${1:-}" = --remote ]; then
    remote "${2:?mode}" "${3:?deploy dir}" "${4:-}"
    exit $?
fi

# ================================================================ on the dev machine

usage() { sed -n '/^# Usage:/,/^#$/p' "$SELF" | sed -e '$d' -e 's/^# \{0,1\}//'; }

mode=deploy
rollback=""
case "${1:-}" in
    "") ;;
    --build-only) mode=build-only ;;
    --rollback)
        [ -n "${2:-}" ] || { usage >&2; die "✗ --rollback needs the sha of an earlier deploy."; }
        mode=rollback; rollback="$2" ;;
    -h|--help) usage; exit 0 ;;
    *) usage >&2; die "✗ Unknown argument: $1" ;;
esac

REPO="$(cd "$(dirname "$SELF")/.." && pwd)"
cd "$REPO" || exit 1

CONFIG="$REPO/scripts/deploy.env"
if [ -f "$CONFIG" ]; then
    # The environment wins over the file: remember what is set before sourcing it.
    declare -A preset=()
    for v in REGISTRY NAS_SSH NAS_DEPLOY_DIR PUBLIC_URL VITE_GOOGLE_OAUTH_CLIENT_ID; do
        [ -n "${!v+x}" ] && preset[$v]="${!v}"
    done
    # shellcheck source=/dev/null
    . "$CONFIG"
    for v in "${!preset[@]}"; do printf -v "$v" '%s' "${preset[$v]}"; done
fi

# Fail by name rather than deploy somewhere unintended. --build-only never reaches the NAS.
required="REGISTRY NAS_SSH NAS_DEPLOY_DIR"
[ "$mode" = build-only ] && required=REGISTRY
for v in $required; do
    [ -n "${!v:-}" ] || die "✗ $v is not set: set it in scripts/deploy.env (copy scripts/deploy.env.example)" \
        "  or in the environment. Nothing was built."
done
# They are written into remote commands and sed expressions: plain values only.
[[ "$REGISTRY" =~ ^[A-Za-z0-9.-]+(:[0-9]+)?$ ]] || die "✗ REGISTRY must be host[:port], got: $REGISTRY"
if [ "$mode" != build-only ]; then
    [[ "$NAS_SSH" =~ ^[A-Za-z0-9._@-]+$ ]] || die "✗ NAS_SSH must be user@host or an ssh alias, got: $NAS_SSH"
    [[ "$NAS_DEPLOY_DIR" =~ ^/[A-Za-z0-9._/-]+$ ]] || die "✗ NAS_DEPLOY_DIR must be an absolute path, got: $NAS_DEPLOY_DIR"
fi
PUBLIC_URL="${PUBLIC_URL:-https://zapzap.vemore.fr.eu.org}"

# Runs this file on the NAS: copied whole to a temporary file first, so nothing the remote
# side starts can read the rest of the script from stdin.
on_nas() {  # mode, [tag]
    ssh "$NAS_SSH" "f=\$(mktemp) && cat > \"\$f\" && bash \"\$f\" --remote $1 $NAS_DEPLOY_DIR ${2:-}; rc=\$?; rm -f \"\$f\"; exit \$rc" < "$SELF"
}

# docker-compose.prod.yml (on stdin) with the registry and the tag written in.
render() {  # tag
    sed -e "s#\${ZAPZAP_REGISTRY:-192.168.1.25:5050}#$REGISTRY#g" -e "s#\${ZAPZAP_TAG:-latest}#$1#g"
}

finish() {  # exit status of the remote deploy
    case "$1" in
        0|2) echo ""
             echo "Checks: .claude/skills/deploy/SKILL.md §3, against $PUBLIC_URL" ;;
        255) echo "✗ ssh to $NAS_SSH failed mid-deploy: what production runs is unknown." >&2
             echo "  Look before anything else: ssh $NAS_SSH 'docker ps -a'" >&2
             exit 1 ;;
    esac
    exit "$1"
}

# A tag is the first 12 characters of the commit sha, whatever git's --short would say.
if [ "$mode" = rollback ]; then
    [[ "$rollback" =~ ^[0-9a-f]{7,40}$ ]] || die "✗ --rollback wants a commit sha or an image tag (hex), got: $rollback"
    if full=$(git rev-parse --verify -q "$rollback^{commit}" 2>/dev/null); then
        tag=${full:0:12}
        # The fallback for a tag the NAS no longer keeps a compose file for: that commit's
        # own docker-compose.prod.yml. The NAS prefers the file it stored.
        if prod=$(git show "$full:docker-compose.prod.yml" 2>/dev/null); then
            printf '%s\n' "$prod" | render "$tag" | ssh "$NAS_SSH" "cat > $NAS_DEPLOY_DIR/compose.yaml.rendered" \
                || die "✗ Could not reach the NAS — production was not touched."
        fi
    elif [ "${#rollback}" -eq 12 ]; then
        tag=$rollback      # an image tag this checkout does not know: only a stored compose will do
    else
        die "✗ $rollback is no commit of this repository. \`git fetch origin\`, or give the" \
            "  12-character tag: \`ssh $NAS_SSH ls $NAS_DEPLOY_DIR/composes\` lists the deploys it keeps."
    fi
    echo "⏪ Rolling production back to $tag (images $REGISTRY/zapzap-*:$tag)"
    on_nas rollback "$tag"
    finish $?
fi

# A deploy is of HEAD, exactly: a modified tracked file anywhere, or an untracked one in a
# build context, would ship code that no commit holds.
dirty=$(git status --porcelain --untracked-files=no)
dirty="$dirty$(git status --porcelain -- zapzap-rust frontend-flutter nginx docker-compose.prod.yml | grep '^??')"
if [ -n "$dirty" ]; then
    printf '%s\n' "✗ REFUSING TO DEPLOY: the working tree is not clean, so the images would not be HEAD's:" >&2
    printf '%s\n' "$dirty" | sed 's/^/    /' >&2
    die "  Nothing was built. Deploy from a clean checkout of the merged commit" \
        "  (git switch master && git pull --ff-only)."
fi

if [ -z "${VITE_GOOGLE_OAUTH_CLIENT_ID:-}" ] && [ -f "$REPO/.env" ]; then
    VITE_GOOGLE_OAUTH_CLIENT_ID=$(sed -nE 's/^VITE_GOOGLE_OAUTH_CLIENT_ID=["'\'']?([^"'\'']*)["'\'']?[[:space:]]*$/\1/p' "$REPO/.env" | tail -1)
fi
[ -n "${VITE_GOOGLE_OAUTH_CLIENT_ID:-}" ] || die "✗ VITE_GOOGLE_OAUTH_CLIENT_ID is not set: the Flutter PWA image would" \
    "  have no Google sign-in. Set it in scripts/deploy.env or the repository's .env. Nothing was built."

revision=$(git rev-parse HEAD) || die "✗ cannot read HEAD."
tag=${revision:0:12}
echo "======================================"
if [ "$mode" = build-only ]; then
    echo "🃏 ZapZap build of $tag, pushed to $REGISTRY (the NAS is not touched)"
else
    echo "🃏 ZapZap deploy of $tag to $NAS_SSH:$NAS_DEPLOY_DIR"
fi
echo "======================================"

if [ "$mode" = deploy ]; then
    echo "🔎 Checking the NAS before building..."
    on_nas check || die "✗ The NAS is not ready (above). Nothing was built."
fi

for entry in $IMAGES; do
    image="${entry#*:}"; context="${image#*:}"; image="${image%%:*}"
    args=()
    case "$image" in
        zapzap-backend) args=(--build-arg CARGO_FEATURES=bedrock) ;;
        zapzap-frontend-flutter) args=(--build-arg "GOOGLE_CLIENT_ID=$VITE_GOOGLE_OAUTH_CLIENT_ID") ;;
    esac
    echo "🔨 Building $REGISTRY/$image:$tag from $context/"
    docker build "${args[@]}" \
        --label "org.opencontainers.image.revision=$revision" \
        -t "$REGISTRY/$image:$tag" -t "$REGISTRY/$image:latest" "$context" \
        || die "✗ BUILD FAILED ($image) — nothing was pushed and production was not touched."
done

# docker-compose.prod.yml checks the backend with wget, which only the Alpine image carries
# (#106): an image without it would be marked unhealthy forever and fail the deploy after
# the `down`. Refused here, before anything leaves this machine.
docker run --rm --entrypoint sh "$REGISTRY/zapzap-backend:$tag" -c 'command -v wget' >/dev/null 2>&1 \
    || die "✗ REFUSING TO PUSH: the backend image has no wget, which the health check of" \
           "  docker-compose.prod.yml runs — it would never be healthy. Build from a commit whose" \
           "  zapzap-rust/Dockerfile is the Alpine image (#106). Nothing was pushed."

for entry in $IMAGES; do
    image="${entry#*:}"; image="${image%%:*}"
    for t in "$tag" latest; do
        docker push "$REGISTRY/$image:$t" \
            || die "✗ PUSH FAILED ($REGISTRY/$image:$t) — production was not touched." \
                   "  Logged in? \`docker login $REGISTRY\`. Then run this script again."
    done
done
echo "✓ Images pushed"

if [ "$mode" = build-only ]; then
    echo "✓ Built and pushed $tag; the NAS was not touched."
    exit 0
fi

echo "📤 Writing $NAS_DEPLOY_DIR/compose.yaml.next on the NAS"
render "$tag" < docker-compose.prod.yml | ssh "$NAS_SSH" "cat > $NAS_DEPLOY_DIR/compose.yaml.next" \
    || die "✗ Could not write compose.yaml.next on the NAS — production was not touched."

on_nas deploy "$tag"
finish $?
