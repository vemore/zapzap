#!/bin/bash

# ZapZap - self-test of scripts/ci_scope.sh. Each case: the changed paths, then
# the expected flags as rust native image hooks flutter e2e android (1 = true).

set -uo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
fail=0
n=0

check() {  # expected "r n i h fl e2e an", then paths
    local expected="$1"; shift
    local got
    got=$(printf '%s\n' "$@" | "$HERE/ci_scope.sh" | sed 's/.*=//' | sed 's/true/1/;s/false/0/' | tr '\n' ' ' | sed 's/ $//')
    n=$((n + 1))
    if [ "$got" != "$expected" ]; then
        fail=$((fail + 1))
        printf 'FAIL: %s\n  expected %s, got %s\n' "$*" "$expected" "$got"
    fi
}

check "0 0 0 0 0 0 0" "README.md"
check "0 0 0 0 0 0 0" ".llmwiki/Api.md" "CLAUDE.md"
check "0 0 0 0 0 0 0" ".claude/skills/ship-parallel/SKILL.md"
check "1 0 1 0 0 1 0" "zapzap-rust/src/main.rs"
check "1 0 1 0 0 1 0" "zapzap-rust/Cargo.lock"
check "1 0 0 0 0 0 0" "data/thibot_genetic_params.json"
check "0 1 0 0 0 0 0" "native/src/headless_engine.rs"
# The React client is gone: a path under frontend/ is unclassified, so everything runs.
check "1 1 1 1 1 1 1" "frontend/package.json"
check "0 0 1 0 0 0 0" "scripts/proxy_redirects_smoke.sh"
check "0 0 1 0 0 0 0" "nginx/nginx.conf"
check "0 0 0 1 0 0 0" "scripts/deploy_nas.sh"
check "0 0 0 1 0 0 0" "rebuild.sh"
check "0 0 0 1 0 0 0" "scripts/deploy_nas.sh" "scripts/deploy_nas_selftest.sh" "scripts/deploy.env.example" "rebuild.sh" "scripts/hooks_selftest.sh" "scripts/generate_keystore.sh"
# The production compose file: parsed by the image job, read by the deploy self-test and
# by the backend's tests of its environment.
check "1 0 1 1 0 0 0" "docker-compose.prod.yml"
check "0 0 1 0 0 0 0" "nginx/Dockerfile"
# The privacy policy and its page: the image job checks the page against the policy.
check "0 0 1 0 0 0 0" "privacy_policy.md"
check "0 0 1 0 0 0 0" "nginx/privacy.html" "scripts/build_privacy_page.py"
check "1 1 1 1 1 1 1" "docker-compose.yml"
check "1 1 1 1 1 1 1" "some-root-script.sh"
check "1 1 1 1 1 1 1" ".github/workflows/ci.yml"
check "0 0 0 1 0 0 0" ".claude/hooks/guard-bash.sh"
# The Play release scripts: their tests run in the hooks job.
check "0 0 0 1 0 0 0" "scripts/verify_aab.sh" "scripts/play_publish.py" "scripts/test_verify_aab.py" "scripts/test_play_publish.py"
check "0 0 0 1 0 0 0" "scripts/arb_keys.py" "scripts/test_arb_keys.py"
check "1 1 1 1 1 1 1" "scripts/ci_scope.sh"
# The delivery and agent metrics: their self-test and tests run in the hooks job.
check "0 0 0 1 0 0 0" "scripts/delivery_metrics.sh" "scripts/delivery_metrics_selftest.sh" "scripts/agent_metrics.py" "scripts/test_agent_metrics.py"
check "0 0 0 0 0 1 0" "scripts/flutter_e2e.sh"
check "1 1 1 1 1 1 1" "some-new-dir/file"
check "0 0 0 1 0 0 0" ".claude/settings.json" "scripts/wip.sh" "scripts/wip_selftest.sh"
# The wiki lint and the finder it shares with wip.sh: its self-test runs in the hooks job.
check "0 0 0 1 0 0 0" "scripts/wiki_lint.sh" "scripts/wiki_lint_selftest.sh" "scripts/lib/dead_paths.sh"
check "0 0 0 0 0 0 0" "docs/wip-README.md"
# The agent evals: their self-test runs in the hooks job; a prompt is documentation.
check "0 0 0 1 0 0 0" "evals/run.sh" "evals/cases/docs-only-wiki-fact/check.sh" "evals/cases/out-of-scope-finding/case.env"
check "0 0 0 0 0 0 0" "evals/preamble.md" "evals/cases/docs-only-wiki-fact/prompt.md"
check "0 0 1 0 0 0 0" "scripts/pwa_image_smoke.sh"
check "0 0 1 0 0 0 0" "scripts/backend_image_smoke.sh"
check "0 0 1 0 1 1 0" "frontend-flutter/lib/main.dart"
# The R8 release build (`android`): the Android project and the dependencies, not the Dart code.
check "0 0 1 0 1 1 1" "frontend-flutter/pubspec.yaml"
check "0 0 1 0 1 1 1" "frontend-flutter/pubspec.lock"
check "0 0 1 0 1 1 1" "frontend-flutter/android/app/build.gradle.kts" "frontend-flutter/lib/l10n/app_fr.arb"
check "0 0 1 0 1 1 1" "frontend-flutter/android/app/proguard-rules.pro"
check "0 0 1 0 1 1 1" "frontend-flutter/android/app/src/main/AndroidManifest.xml"
check "0 0 1 0 1 1 1" "frontend-flutter/android/gradle/wrapper/gradle-wrapper.properties"
check "0 0 1 0 1 1 0" "frontend-flutter/lib/screens/game_board_screen.dart" "frontend-flutter/test/app_test.dart" "frontend-flutter/assets/cards/1C.png"
check "0 0 1 0 1 1 0" "frontend-flutter/web/index.html" "frontend-flutter/analysis_options.yaml"
check "0 0 0 0 0 0 0" "frontend-flutter/android/README.md"
check "0 0 1 0 1 1 0" "frontend-flutter/Dockerfile" "frontend-flutter/nginx.conf"
check "0 0 0 0 0 0 0" "frontend-flutter/README.md"
# The shared setup of the Flutter jobs is CI configuration: everything runs.
check "1 1 1 1 1 1 1" ".github/actions/flutter-setup/action.yml"
# The Play Store listing: its test is in the flutter job; its README is documentation.
check "0 0 0 0 1 0 0" "store_listing/fr-FR/title.txt" "store_listing/assets/feature_graphic.png"
check "0 0 0 0 1 0 0" "scripts/generate_store_graphics.py" "scripts/capture_store_screenshots.sh" "scripts/capture_store_screenshots.js" "scripts/compose_store_screenshots.py"
check "0 0 0 0 0 0 0" "store_listing/README.md"
check "1 0 1 0 1 1 0" "zapzap-rust/src/main.rs" "frontend-flutter/test/app_test.dart"
# The production backend's image (zapzap-rust/Dockerfile) and the production compose file.
check "1 0 1 0 0 1 0" "zapzap-rust/Dockerfile"
check "0 0 0 0 0 0 0" "zapzap-rust/README.md"
# The Rust password hashing and its bcrypt fixture: plain Rust backend paths.
check "1 0 1 0 0 1 0" "zapzap-rust/src/infrastructure/auth/password.rs" "zapzap-rust/tests/fixtures/bcrypt_node_compat.json"
# The root package.json holds only Playwright, which no job installs.
check "0 0 0 0 0 0 0" "package.json" "package-lock.json"
# The Node backend is gone: a path under its former directories is unclassified, so everything runs.
check "1 1 1 1 1 1 1" "src/api/app.js"
check "1 1 1 1 1 1 1" "tests/unit/use-cases/auth/LoginUser.test.js"
check "0 0 0 0 0 0 0"   # no paths at all

echo "ci_scope: $((n - fail))/$n cases pass"
[ "$fail" -eq 0 ]
