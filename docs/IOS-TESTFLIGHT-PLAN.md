# Nocturne native iOS — paid TestFlight plan

Prepared 30 Dec 2026. Prices/rules checked Dec 2026; re-verify at purchase time.
This is a plan, not legal advice (especially §9 export compliance).

## 0. Decision summary

- **Route:** Apple Developer Program (paid) → native shell around the existing
  Rust Leptos/WASM UI → TestFlight internal first, external later.
- **Why paid:** no 7-day sideload expiry, real APNs push, TestFlight sharing
  (100 internal / 10,000 external testers), App Store path later.
- **What it fixes:** the iOS keyboard accessory pill (^ v ✓) — a native app
  controls its keyboard accessory view; a PWA cannot. Also: service-worker
  update stuckness, proper notifications, Keychain-backed identity storage.
- **Cost year 1: ₹8,700** (membership) + ₹0 CI at our volume (see §5).
  No Mac purchase required if we build in cloud CI.

## 1. Apple Developer Program — India

- **Price: ₹8,700/year** in India (US$99 elsewhere), auto-renewing
  subscription. Confirm the price shown in-app on the day of purchase;
  taxes may apply.
- **Enrolment in India is only through the Apple Developer app** on
  iPhone/iPad/Mac — not the website.
- Enrol as **Individual** (no company/D-U-N-S needed). Trade-off: your legal
  name appears as seller on the App Store later. Organisation enrolment
  needs a registered entity + D-U-N-S (up to 5 business days to issue +
  2 for Apple to receive it) — not needed now; can revisit before public
  launch.
- Requirements: Apple Account with two-factor authentication, legal name
  exactly as on ID (nicknames delay approval), same device throughout
  enrolment, possible government photo-ID check (passport accepted in most
  regions; Apple says it doesn't keep the image).
- **Timing:** Apple publishes no SLA; individuals typically get confirmation
  within 24 hours of payment — contact Developer Support with the
  Enrollment ID if not. Budget **1–3 days** worst case.
- Payment: through Apple Account (UPI listed in India; account balance
  accepted in India, uniquely). Use your own payment method.
- If membership lapses: apps stop being downloadable, TestFlight builds
  stop, Xcode Cloud free hours go. Set a renewal reminder.

## 2. TestFlight limits (what paid buys)

| | Internal | External |
|---|---|---|
| Testers | up to 100 (App Store Connect team users) | up to 10,000 per app (email or public link) |
| Review | none — available after processing | Beta App Review on first build of each version; later builds may skip |
| Build lifetime | 90 days from upload, then expires | same |
| Devices/tester | 30 | 30 |

- Max 6 builds submitted to Beta App Review per 24h; one build per version
  in review at a time.
- External needs: beta app description, feedback email, review contact info.
- Practical cadence: upload a fresh build at least every ~80 days or the
  installed beta stops opening. Automate a reminder/build.
- Review turnaround: typically <24h, no SLA. Messaging apps get scrutiny
  (see §10 risks) — internal testing first avoids this entirely.

## 3. Architecture options for our stack

Current: `nocturne-core` (Rust crypto/identity), `nocturne-ui`
(Leptos/WASM), `nocturne-relay` (Axum, Render). Relay unchanged in all
options; the app talks to https://nocturne-hv4p.onrender.com.

| Option | What it is | Effort | Verdict |
|---|---|---|---|
| **A. Hand-rolled WKWebView shell (Swift)** | Small Swift app: WKWebView loading bundled UI assets, native bridges for push/Keychain/haptics/file pickers | Low–medium; full control, no framework churn | **Phase 1 pick** |
| B. Tauri 2 iOS | Rust shell + WKWebView, generated Xcode project, plugins | Low–medium; mobile support younger, plugin gaps (keychain/push need work), CocoaPods in chain | Viable alternative; more moving parts than A for same result |
| C. Capacitor | JS/TS shell + WKWebView, mature plugin ecosystem | Medium; adds a JS toolchain we don't otherwise need; UI is Rust/WASM, bridge is JS-centric | Skip — wrong centre of gravity |
| D. SwiftUI + UniFFI over `nocturne-core` | Fully native UI, Rust crypto core via UniFFI bindings | High (rewrite entire UI in Swift) | Phase 3, only if Nocturne goes public/serious |

**Recommended phased route:**

1. **Phase 1 — WKWebView shell (Swift, ~few hundred lines).** Bundle the
   Trunk-built UI in the app (no remote code loading — App Review
   Guideline 2.5.2 / 4.7 risk if we load the live site). Native bridges:
   APNs registration → relay, Keychain storage, share sheet, photo/mic
   permissions, haptics, safe-area/keyboard handling. Accessory pill:
   native side sets `inputAccessoryView = nil` behaviour for the web view's
   input — verify on device; this is the headline fix.
   - Guideline 4.2 (minimum functionality / "just a website") risk is the
     main review risk for any shell. Mitigations: bundled assets, native
     push, native settings/share, offline shell, no browser chrome. Internal
     TestFlight has no review, so this only bites at external/App Store.
2. **Phase 2 — native hardening.** Notification Service Extension for
   decrypted-preview pushes (decrypt on device, relay stays blind),
   background refresh for prekey top-up, app-group shared Keychain,
   widgets/share extension if wanted.
3. **Phase 3 (optional) — SwiftUI + UniFFI** if/when public launch
   justifies it. `nocturne-core` is already UI-free Rust, so this door
   stays open.

## 4. Build requirements

- Uploads since 28 Apr 2026 must be built with **Xcode 26+ / iOS 26 SDK**;
  deployment target iOS 13+ (Xcode 26 practical floor iOS 15). From
  Apr 2027: iOS 27 SDK. CI images must track this annually.
- Muse's VM is Linux — **no local Xcode**. All iOS builds happen in cloud
  CI (§5) or on a Mac Popeye provides. Debugging native-shell issues
  without a Mac is slower (CI logs + TestFlight builds only); budget for
  that, or a used Mac mini later if iteration pain grows.
- Bundle ID: pick once, e.g. `app.nocturne.ios` (must be unique; changing
  later = new app record). App name "Nocturne" availability on App Store
  to check at record creation (TestFlight-only doesn't need public name
  uniqueness the same way, but the record name must be unique).
- Assets: 1024×1024 icon (have moon artwork; needs opaque, no alpha),
  launch screen, privacy policy URL (host on GitHub Pages), support URL.

## 5. Cloud CI options & costs

Our volume: a few builds/week, ~10–20 min each. All options ≈ ₹0.

| Option | Free allowance | Paid rate | Notes |
|---|---|---|---|
| **Xcode Cloud** | **25 compute h/month included with membership** | 100h $49.99/mo … | Apple-native signing + TestFlight upload; workflow setup normally done in Xcode (can be driven via App Store Connect API / `ci_scripts`); least signing pain |
| GitHub Actions macOS | Public repo standard runners free; private: $12/mo included compute (Free plan) | $0.062/min standard macOS | Our repo `nomadtonics.github.io` is public → standard macOS minutes free, **but** signing secrets in a public repo's Actions need care (secrets are masked/protected, fork PRs don't get them; still, a private repo for the iOS shell is cleaner) |
| Codemagic | 250 macOS M2 min/month (personal, Dec 2026) | $0.095/min M2 | Mobile-first, good signing UX; another vendor/account |

**Pick: Xcode Cloud primary** (included hours dwarf our needs; Apple handles
certificates/profiles), GitHub Actions as fallback/CI for Rust tests.
Caveat: initial Xcode Cloud workflow creation may need Xcode UI once —
workarounds: App Store Connect API workflow creation, or one session on any
Mac. Flag this as the main setup friction without a Mac; Codemagic/GitHub
Actions avoid it entirely and are fully scriptable from Linux. If Xcode
Cloud setup blocks, switch to GitHub Actions + fastlane — plan supports both.

## 6. Signing automation

- **Xcode Cloud:** automatic signing managed by Apple; nothing to store.
- **GitHub Actions/Codemagic:** App Store Connect API key (.p8 + Key ID +
  Issuer ID) for upload; distribution certificate + provisioning profile
  via **fastlane match** (encrypted certs in a private git repo) or
  Codemagic's managed signing. API key and match password live in CI
  secrets / secure vault — never in chat, never committed.
- Popeye generates the API key in App Store Connect (Users and Access →
  Integrations) and places it in CI secrets himself, same pattern as the
  Giphy key in Render.

## 7. APNs push

- Needs: Push Notifications capability + App ID with push enabled, APNs
  auth key (.p8, one key works sandbox+production), relay sends to APNs
  HTTP/2 with JWT. Replace/augment current Web Push path in relay:
  store APNs device tokens alongside web-push subscriptions.
- Payload stays generic ("New message") — relay learns nothing new.
  Phase 2 Notification Service Extension can decrypt on-device for rich
  previews.
- TestFlight builds use production APNs environment — test on real device.
- Entitlements: `aps-environment`, app groups (Phase 2), keychain sharing.

## 8. Privacy: manifest, labels, permissions

- `PrivacyInfo.xcprivacy` required: tracking = false, collected data types,
  required-reason APIs (UserDefaults, file timestamps, disk space, boot
  time, active keyboards — declare only what's used, with approved reason
  codes). Uploads without declarations are refused (since May 2024).
- App Privacy label (App Store Connect): honest minimal set — e.g. User ID
  (identity key hash / account identifier) for app functionality, not
  linked to real identity, no tracking, no ads/analytics SDKs. Message
  content is end-to-end encrypted; declare per Apple's definitions
  carefully (content the relay can't read still needs correct categorisation).
- Privacy policy URL required + accessible in-app; account deletion path
  required if accounts exist (Guideline 5.1.1(v)) — Nocturne needs an
  in-app "delete account/identity" flow before external/App Store.
- Usage strings: microphone (voice messages), photo library/camera
  (attach + profile), notifications. No location/contacts — don't request.
- Age rating questionnaire; messaging/UGC considerations (block/report
  already partly present — external review may probe Guideline 1.2:
  filtering, reporting, blocking, contact info).

## 9. Export compliance (encryption) — read carefully

Nocturne ships its own end-to-end + post-quantum (ML-KEM) cryptography, so
this is **not** the "only HTTPS" exempt-by-default case. Honest position:

- Every build answers export compliance in App Store Connect; unanswered =
  "Missing Compliance", external testers blocked. `ITSAppUsesNonExemptEncryption`
  in Info.plist answers it in-binary.
- Standard-algorithm E2E messaging typically self-classifies under US EAR
  License Exception ENC (§740.17), ECCN 5D002. That can involve: an
  **ERN** (Encryption Registration Number) via SNAP-R, possible annual
  self-classification report to BIS/ENC coordinator (due 1 Feb; since the
  29 Mar 2021 BIS rule most mass-market products are relieved of it, with
  exceptions), and a **French encryption declaration** if distributed in
  France. Apple reviews uploaded encryption documentation in ~2 business
  days and issues an `ITSEncryptionExportComplianceCode`.
- Internal TestFlight: compliance answer still required per build, but no
  Beta App Review. Getting the answer right matters from build #1 — a
  false "exempt" declaration is regulatory exposure, not a formality.
- **Action:** before external testing/App Store, get a one-off review by an
  export-compliance adviser/lawyer familiar with EAR §740.17 (budget
  separately; not in the ₹8,700). Muse prepares the technical description
  (algorithms, key lengths, open-source status); Popeye owns the filing.
- Also consider: India distribution, and countries with import restrictions
  on encryption — App Store territory selection can exclude problem regions.

## 10. Data migration: PWA → native

- Today identity/keys/history live in browser localStorage (plaintext —
  known deferred hardening). Native app is a **different storage container**:
  the PWA account does not carry over automatically.
- Migration paths, in order of preference:
  1. **Recovery phrase log-in** (already built: 24 words) — user logs into
     native app with phrase, history restore from encrypted backup. Zero
     new code; test this path hard before TestFlight.
  2. QR/deep-link transfer from PWA (export encrypted bundle, scan in app).
  3. Fresh identity + re-invite (last resort).
- Native storage: identity secrets in **Keychain** (ThisDeviceOnly,
  biometric gate optional), messages/history in app container files with
  iOS Data Protection (complete protection class where feasible).
- Relay: same account/bundles/prekeys — native client is just another
  client; prekey top-up bounds already in place.

## 11. Risks

- **Review (external/App Store):** 4.2 shell-app, 1.2 UGC/messaging,
  5.1.1 account deletion, export compliance (§9). Internal TestFlight
  avoids review — start there, harden before external.
- **No-Mac debugging:** native crashes/keyboard behaviour iterate via CI +
  TestFlight only. Mitigate: small shell, heavy logging (privacy-safe),
  remote config kill-switches. A used Mac mini is the escape hatch.
- **Xcode Cloud setup friction** without Xcode UI (§5) — fallback ready.
- **90-day build expiry** + **annual membership/SDK treadmill** (Apr 2027
  iOS 27 SDK): calendar reminders for both.
- **Name/bundle-ID lock-in**, seller name = legal name (individual).
- **Crypto scrutiny:** post-quantum claims in metadata must match reality
  (prototype, unaudited — keep store copy honest; Guideline 2.3 accurate
  metadata).
- Relay free-tier sleep/OOM history: native push wake-ups make relay
  cold starts user-visible; DB migration (before 27 Jan 2027) and possibly
  a paid relay tier become more valuable once native ships.

## 12. Timeline (from "go")

| When | What |
|---|---|
| Day 0 | Popeye enrols (Apple Developer app, ₹8,700), picks bundle ID |
| Day 0–3 | Membership confirmation; Muse builds WKWebView shell + bridges locally (Linux-verifiable parts), CI pipeline |
| Week 1 | First signed build → internal TestFlight on Popeye's iPhone; accessory-pill verification; APNs end-to-end |
| Week 2 | Keychain storage, recovery-phrase migration test, privacy manifest/labels, export-compliance answer for internal builds |
| Week 3+ | External group prep: beta description, UGC/account-deletion hardening, export advice, Beta App Review submission |

## 13. Costs

| Item | Cost |
|---|---|
| Apple Developer Program | **₹8,700/year** |
| Xcode Cloud (25h/mo incl.) / GitHub Actions / Codemagic free tier | ₹0 at our volume |
| Domain (optional, privacy/support pages can use GitHub Pages) | ₹0–~₹1,000/year |
| Export-compliance advice (before external/App Store) | one-off, quote needed |
| Used Mac mini (optional escape hatch) | only if CI-only debugging hurts |
| **Total to internal TestFlight** | **₹8,700** |

## 14. Checklist

### Popeye
- [ ] Enrol in Apple Developer app (Individual, legal name, 2FA on) — ₹8,700
- [ ] Confirm bundle ID (suggested `app.nocturne.ios`) and app name
- [ ] Create App Store Connect API key; place in CI secrets (never chat)
- [ ] Create APNs auth key (.p8); place in Render env for relay
- [ ] Install TestFlight, accept internal invite, test on iPhone
- [ ] Decide external-tester list / public link when ready
- [ ] Export-compliance adviser before external/App Store (§9)
- [ ] Renewal + 90-day build reminders (Muse sets these)

### Muse
- [ ] WKWebView shell (Swift): bundled UI, bridges (push/Keychain/share/permissions), accessory-view fix, safe areas
- [ ] CI: Xcode Cloud or GitHub Actions + fastlane match; signed archive → TestFlight upload
- [ ] Relay: APNs sending alongside Web Push; token registration endpoint
- [ ] Keychain identity storage; recovery-phrase migration verified two-client
- [ ] PrivacyInfo.xcprivacy, usage strings, icon/launch assets, privacy/support pages
- [ ] Export-compliance technical description draft for adviser
- [ ] Account-deletion + report/block hardening before external review
- [ ] Local-first checks where possible; Popeye's iPhone confirmation closes each fix

## Sources (checked Dec 2026)

- Apple Developer Program price India ₹8,700, app-only enrolment:
  https://www.appwizards.in/blog/apple-developer-account-price-india
- Enrolment timing/ID: https://launchindieapps.com/blog/how-long-apple-developer-enrollment-takes
- TestFlight limits: https://docs.expo.dev/submit/testflight/
- Xcode Cloud included hours/pricing: https://developer.apple.com/xcode-cloud/get-started/
- GitHub Actions macOS pricing: https://macci.dev/blog/github-actions-macos-pricing
- Codemagic pricing: https://appforshare.io/blog/codemagic-pricing-2026
- Xcode/SDK minimums: https://developer.apple.com/support/upcoming-requirements/
- Export compliance: https://appto.store/glossary/export-compliance
- Privacy manifest: https://goingstellar.ro/research/apple-privacy-manifest-and-required-reason-apis-2026/
- Tauri iOS: https://juancrg90.me/posts/building-ios-app-with-tauri/
