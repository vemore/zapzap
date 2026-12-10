# Release

> Scope: the Google Play state of the Android app — package, keys and their fingerprints, how
> a release reaches Play (the scripts, the service account), what is live on which track.
> The procedure is the `release-android` skill (its §3b, the pruning pass of the process, runs
> before each build); testing on the phone is `flutter-device-test`.
> Related: [[FrontendFlutter]] · [[Testing]] · [[Hooks]]
> Updated: 2026-12-10

## Facts

### The app

- Package `com.zapzap.app` (`frontend-flutter/android/app/build.gradle.kts`), label `ZapZap`.
- Version `frontend-flutter/pubspec.yaml` `version: 1.0.3+4`: the part after `+` is the
  `versionCode`, which must rise above every version code on every Play track.
- `targetSdk` is `flutter.targetSdkVersion`, 36 with Flutter 3.47.2 — Play refuses an update
  below 36 since 2026-08-31. `scripts/verify_aab.sh` checks it on every bundle.
- **Play Console** (created 2026-09-25): developer account `8477248554887921993`, app id
  `4976271203350646679`; default language fr-FR, game, free, category Cards; IARC content
  rating done (PEGI 3 / Everyone); target audience 13+; Data Safety submitted; store contact
  `scribio.ai@gmail.com` and the site. Google's first review passed on 2026-09-26, a few
  hours after the send for review.
- Reviewer login (App content → Login details): the production account `playreview`, created
  for Google's reviewers; its password is in `~/.config/zapzap/playreview-password`, never in
  the repository.
- Closed track (`alpha`): testers are the Google Group `testers-community@googlegroups.com`
  (Testers Community Packs), feedback to `scribio.ai@gmail.com`, 177 countries.

### Keys

Both recorded 2026-09-25; the app signing key's SHA-1 corrected 2026-09-27.

| Certificate | SHA-1 | SHA-256 | Signs |
|---|---|---|---|
| Upload key (`zapzap-upload`, `~/zapzap-upload-keystore.jks`, `scripts/generate_keystore.sh`, valid until 2054-02-10) | `22:37:47:25:16:52:29:77:CB:2E:35:EE:DB:D8:02:FB:DA:77:D6:16` | `0C:75:B1:44:1B:46:EE:0D:EC:4D:72:69:AF:1D:49:5A:56:B4:6A:17:B7:5D:20:15:81:EC:9F:ED:D4:A5:07:89` | the bundle uploaded to Play |
| Play app signing key (held by Google) | `B8:40:C7:9D:D8:21:D2:AF:64:14:46:0F:B5:08:EB:57:B2:93:76:A3` | `46:7E:22:08:87:9A:CC:B5:E3:C2:C5:2B:D7:3A:2A:9D:BC:5B:AD:FE:E0:62:2F:8C:0D:A3:A6:A2:1C:67:2E:F0` | every APK Play serves; what Android verifies |

- Read the upload key's with `keytool -list -v -keystore ~/zapzap-upload-keystore.jks -alias
  zapzap-upload`; the app signing key's is in the Console, Test and release → App integrity
  → App signing. Both SHA-1s are registered as Google sign-in Android clients
  ([[FlutterAndroidPwa]] § Android).
- The app signing key's SHA-1 recorded on 2026-09-25 (`68:9B:C2:…:6F:FB`) was wrong, and the
  "ZapZap Android Play" client registered with it (corrected in the console 2026-09-27):
  Google sign-in in 1.0.1 (2) from the alpha track reopened the login screen, silently,
  after the account was picked. Check the
  fingerprint against what Play actually serves: `adb shell pm path com.zapzap.app`, `adb pull`
  the `base.apk`, then `apksigner verify --print-certs base.apk` — its SHA-256 must be the one
  above, and its SHA-1 is the one to register.
- Play App Signing stays on: a lost upload key can then be reset through Play support (days).
- Signing in the build, the keystore's backup and `key.properties`: [[FlutterAndroidPwa]]
  § Android.

### Publishing

- From this machine's terminal only, never CI: no job holds the keystore, `key.properties` or
  a Google key. CI runs the scripts' tests only (the `hooks` job, [[Testing]]).
- `scripts/verify_aab.sh [aab]` — the bundle before it leaves: signed with the upload key
  named by `frontend-flutter/android/key.properties` (debug or any other key refused), the
  bundle manifest declares `INTERNET`, `versionCode` equals the `pubspec.yaml` build number
  (from the merged release manifest, refused if stale), `targetSdk` ≥ 36, every 64-bit `.so`
  aligned for 16 KB pages. Tests: `scripts/test_verify_aab.py`, fake bundles signed by
  throwaway keystores. Checked on a real `flutter build appbundle --release` on 2026-09-25
  (throwaway key): 8 64-bit libraries, all 16 KB-aligned.
- `scripts/play_publish.py` (`uv run --script`, androidpublisher v3, PEP 723 dependencies) —
  `status` (read-only), `publish --track internal|closed|production [--commit] [--promote]
  [--rollout f] [--draft] [--listing] [--graphics] [--aab path]`, `listing [--graphics]
  [--commit]`. Every change goes through one edit, validated by `edits.validate` and deleted
  unless `--commit`. `closed` is the API track `alpha`. Production goes out `inProgress` at
  `userFraction` 0.2 by default, never 1.0. Release notes: `fr-FR` and `en-US`
  (`NOTES_LOCALES`), `store_listing/<locale>/release_notes_v<x.y.z>.txt`, ≤ 500 characters,
  fr-FR falling back to en-US. Listing locales are the `store_listing/*/` directories holding
  a `title.txt`: ten since 2026-09-26, one per language of the app (fr-FR, en-US, es-ES,
  pt-BR, de-DE, ru-RU, ja-JP, hi-IN, id, ar; `store_listing/README.md`). Tests: `scripts/test_play_publish.py`, a fake Google service.
- Credentials: the service account
  `zapzap-play-publisher@partant-pour-un-restau.iam.gserviceaccount.com` (GCP project
  `partant-pour-un-restau`, countscore's; no GCP role), invited in the Console on ZapZap
  only with view app information, release to testing tracks, release to production and
  manage store presence (the Console also forced manage policy declarations and manage
  deep links on). Its JSON key goes to `~/.config/zapzap/play-service-account.json`
  (`chmod 600`), named by `playServiceAccount=` in `frontend-flutter/android/key.properties`
  (commented out in `key.properties.template`); the key exists since 2026-09-26. The root
  `.gitignore` has
  `*service-account*.json`, and the commit hook refuses any added text file holding
  a Google credential `"type"` (`service_account`, `authorized_user`, `external_account`,
  `impersonated_service_account`), whatever its name ([[Hooks]]).

### Versions shipped

| Version | Tracks | Date | Tag |
|---|---|---|---|
| 1.0.0 (1) | internal, closed (`alpha`) | 2026-09-26 | not yet |
| 1.0.1 (2) | closed (`alpha`) | 2026-09-27 | `1.0.1+2` |
| 1.0.2 (3) | closed (`alpha`) | 2026-09-28 | `1.0.2+3` |
| 1.0.3 (4) | closed (`alpha`) | 2026-09-29 | `1.0.3+4` |
| 1.0.3 (4) | production, 100 % (sent for review) | 2026-10-15 | `1.0.3+4` (same) |
| 1.0.4 (5) | internal; production promoted from it, staged 20 % (in review) | 2026-12-10 | `1.0.4+5` |

## Decisions & History

- **2026-09-25: Play publishing ported from countscore** (user decision: the same way as
  countscore, from the developer's machine). countscore's `release-android` skill and its
  `verify_aab.sh`, `play_publish.py` and tests were ported with the package, paths
  (`frontend-flutter/`) and notes locales changed; the scripts live in `scripts/` rather than
  in the skill's directory, like the rest of the repository's tooling. Not ported:
  countscore's database round-trip (ZapZap keeps no local database — its state is on the
  server) and the Console brief script (`stage_handoff.sh`): the skill says what only the
  Console does instead.
- The tests run in the `hooks` job, not a new one: that job is already the home of the
  tooling self-tests, runs on a tooling change only, and adding a step never renames a
  required check.
- **2026-09-26: first release, and what a draft app refuses.** 1.0.0 (1) went `completed` on
  internal, but Google refused a `completed` closed release on the never-reviewed app; it went
  out as a draft (`--draft`) and the 16 pending changes were sent for review from the Console.
  Until that first review passed, every API listing change failed `edits.validate` with 403,
  which first looked like a missing service-account permission. The first Testers Community
  Pack was joined before the review passed: four members reported ZapZap "Not Found" and it
  was removed (50 of 100 moons refunded). Hence the rule in the skill: join a Pack once the
  closed test is live.
- **2026-09-27: a pruning pass before each release** (chore/process-pruning-pass), ported
  from countscore's `release-android` §3b. A release is the checkpoint: every hook refusal
  and `CLAUDE.md` rule without evidence since the last tag is proposed for removal, with the
  wiki lint, the delivery and agent metrics against the baseline, and the evals before and
  after. The proposal is its own pull request, never a reason to hold the release.
- **2026-10-15: first production release, 100 % at once.** Play granted production access;
  the same 1.0.3 (4) held on the closed track was promoted to production from the Console.
  `play_publish.py publish --track production --promote --rollout 0.2` fails
  `edits.validate` with `The first release on a track cannot be staged`: the first release on a
  track goes to everyone, and the script refuses a fraction of 1.0. Done in the Console instead:
  production's countries had to be added first (178, the Console's whole list — "Create release"
  stays greyed out until then), then the draft release got the bundle from the library and the
  fr-FR and en-US notes, and the 3 changes were sent for review. No tag or GitHub release
  was added: `1.0.3+4` already marks the build.
