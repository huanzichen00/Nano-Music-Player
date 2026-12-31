# NetEase playback history investigation

Initial review on 2026-12-29 used Nano revision `27a2d77` on macOS.

## Inspect the latest upload

With **Sync playback history** enabled, play a NetEase song while signed in. Return to the NetEase menu and look directly below the switch. The read-only row appears after the first outcome and shows the latest phase, result, failure category if applicable, and numeric code when supplied. It clears on sign-out, account change, disabling sync or quitting the app.

For example, `start · accepted · 200` means the upload endpoint accepted the start event. On macOS this also requires a matching file receipt. A missing receipt can produce `start · failed · receipt · 200` even with a successful service code.

Open **Recently Played** and return to the menu to check **History pending** or **History matched**. A match requires a fresh server timestamp for the same song and play. Pending means no match has been observed yet. The row adds no network requests and cannot confirm ranking or listening-minute changes.

## Verified on macOS on 2026-12-30

The installed Release build at `eaaf3d6` resumed one queued song after restoring the account. The desktop upload returned a matching file receipt for the start event. About eight seconds after playback began, a fresh Recently Played response placed the song first, up from position 14 in the pre-play account read. The server's `playTime` for the same song ID was at least as recent as the session start. Nano recorded `matched=1` and `pending=0`.

Playback paused on that song. This verifies one cloud history update on resume. The test did not cover the end event, listening minutes, weekly counts or the official player's UI.

## What we could reproduce

Nano received successful start and end responses for a resumed song and the following full 204-second song. A fresh Recently Played request after each natural transition still showed the previous head of the list. Earlier tests of the Musicfox Web reporting method also produced successful responses without a visible update. The time at which Nano last successfully updated the account is unknown. Available logs do not establish a regression date or a service policy change.

The [controller](../src/app/controller/netease_reports.rs) records `accepted` when the [helper](../tools/netease/report.go) receives code 200 and parses code 200 from the response body. This confirms a reply from the upload endpoint. The service does not return a verified history entry in that acknowledgement. At `27a2d77` the [recent songs reader](../tools/netease/personal.go) dropped the server's `playTime`. Checking only the song ID could mistake an older entry for a fresh play.

## Comparison with the web player

The [official Web Player](https://music.163.com/st/webplayer) shipped [app.4c9df986.js](https://s5.music.126.net/static_public/68aea63daca57500bb3fb4b6_68aea63daca57500bb3fb4b7/hybrid/app.4c9df986.js) and [vendors~app.31d15e2d.js](https://s5.music.126.net/static_public/68aea63daca57500bb3fb4b6_68aea63daca57500bb3fb4b7/hybrid/vendors~app.31d15e2d.js) at review time. These are static implementation observations. They do not establish which fields the server requires.

| Observation | Web player bundle | Nano at review |
| --- | --- | --- |
| Start event | Web branch maps `_plv` to `startPlay` | `startplay` |
| End event | Web branch maps `_pld` to `play`, with seconds rounded | `play`, with whole seconds truncated |
| Site fields | `mainSite` and `mainSiteWeb` set to string `2` | `mainsite` and `mainsiteWeb` set to string `1` |
| Context | Web mapper supplies empty `content` | Source, source ID when available, timestamps and optional `id=…` content |
| Destination | Vendor middleware can route weblog to `clientlogusf.music.163.com`. Actual route needs a network observation. | EAPI at `interface.music.163.com` since `9e6aabb`. Earlier builds used WEAPI at the log host. |
| Client profile | Web app configuration includes `os=pc` | Desktop user agent with iOS defaults in an isolated SDK test |

To reproduce the profile check offline, use a Go `httptest.Server` with a fresh cookie jar, synthetic account cookies and no OS cookie. Call [Musicfox v1.7.0 CreateRequest](https://github.com/go-musicfox/netease-music/blob/v1.7.0/util/request.go#L118-L154) with Nano's EAPI options, an empty log array and the loopback server as host. The receiver observed a Macintosh user agent and `ios` in both the OS header and cookie. [Nano's restored cookie list](../tools/netease/session.go) omits the OS. Cookies acquired later could change this result in a live session.

## Release retest on 2026-12-29 and 2026-12-30

`d227475` changed the event fields, client profile and destination together. `2c8b225` preserved server playback timestamps and added an in-memory check on subsequent history reads. For a repeat play, the timestamp must exceed the last observed value and be at least as recent as the start of the new session.

The installed macOS build resumed a queued song partway through and played it to its natural end. Both uploads returned success. The in-app reads after start and end found no new timestamp. Fresh helper processes read the same account independently of the UI cache. At about one and five minutes after the end, the song ID from the saved queue still had its old timestamp and position. All 300 returned songs had timestamps. The weekly ranking lacked a pre-play baseline, so its count cannot establish whether the play counted.

The timestamp was still unchanged after 15 minutes. This reproduces the symptom outside the UI cache. The test cannot isolate a particular change, establish a server-side cause or rule out a longer delay. A resumed song also leaves the full-track case open for this build.

## macOS client log test

The user reported that the official player still updated the same account. A separate [community report](https://github.com/NeteaseCloudMusicApiEnhanced/api-enhanced/issues/167) described different results for the client log host. On macOS, `575258d` used the SDK's EAPI transport at `clientlog.music.163.com`, with Nano's own version, the host OS version and a separate cookie jar for each upload.

The resumed track reached its natural end. Both start and end returned `failed`. Fresh account reads showed the same song timestamp, list position and weekly count before and after playback. The original error classification was too broad to distinguish a local failure from a network issue or service rejection. An anonymous request with an empty log list returned code 200 but could not test an authenticated play.

Subsequent builds distinguish invalid input, a missing upload session, transport errors, unreadable responses and service errors. Only the failure category and an optional numeric service code accompany the phase and result. Check these on the next normal play before changing the protocol again.

## What NCBL explains

[MeiloX's account experiment](https://github.com/MeiloX/MeiloX-Netease-Source/commit/184dcbaff2ae80f6eae8a4cca70097f6d0ff151c) reports a case where weblog updated recent songs while daily minutes and weekly count stayed unchanged. Desktop NCBL reporting updated all three for a full play. Its [source documentation](https://github.com/MeiloX/MeiloX-Netease-Source/blob/main/README.md) describes different reporting paths for Web and mobile sessions. This is one project's evidence. It does not establish that NCBL is required for Recently Played or that it would fix this account.

## Next controlled test

1. Establish a positive control with the official Web Player on the same account. Choose a distinct song outside the current recent list, play it normally and check the official client and Nano's cloud reader after completion, then after 1, 5 and 15 minutes. Keep other devices idle. If the official client updates but the reader misses it, investigate the read path first.
2. Compare song ID and server `playTime` against a pre-play snapshot in memory. Separate upload acceptance, recent-list confirmation and ranking changes. Keep account identifiers, cookies and full responses out of diagnostics.
3. If the control works, compare a normal Nano play with the current build, then test one change at a time with distinct tracks. First check client profile consistency, then the Web event mapping and finally the observed destination. Keep the source account, playback conditions and readback windows constant. Do not replay accepted events, synthesize listens or overlay local rows on the remote list.
4. Require a new matching cloud timestamp and confirmation in the official client across repeated natural plays. Assess listening minutes and rankings separately. Consider NCBL only if evidence calls for it and a supported integration is available.

## Desktop upload interoperability

The [MeiloX host format](https://github.com/MeiloX/MeiloX/blob/043ad49b4149ca13d146420642b85e7c1a0bd3da/app/src/main/java/com/ljyh/mei/data/network/netease/NcblCodec.kt) and [test vector](https://github.com/MeiloX/MeiloX/blob/043ad49b4149ca13d146420642b85e7c1a0bd3da/app/src/test/java/com/ljyh/mei/data/network/netease/NcblCodecTest.kt) describe the NCBL v3 envelope. Nano writes a single bounded frame with the existing Go Zstandard and ChaCha20 libraries and a fresh key for each record. HTTPS is required. The offline test compares the full packet digest against the published synthetic fixture, including its non-ASCII metadata. Wire compatibility alone cannot establish server acceptance or a new cloud history entry.

The macOS helper uses [the desktop event format](https://github.com/MeiloX/MeiloX-Netease-Source/blob/3397b037f2fab520e50c632aa7825c95897f756e/src/pc-ncbl.js) for actual starts and ends. It sends the current song's measured metadata and identifies itself as Nano. It omits simulated clicks and unrelated client settings. Each request requires a matching filename in `data.successfiles`. A failed or ambiguous upload is never replayed through a second route. Verify cloud history separately.

The [official OpenAPI](https://developer.music.163.com/st/developer/document?docId=eb0ddaf2efc649e99dffe0677472466a) uses its own app credentials, resource IDs and access tokens. Its [recent songs documentation](https://developer.music.163.com/st/developer/document?docId=1811d8f3db124c65a66edddcef7e70fc) describes data review. The [vendor acceptance process](https://developer.music.163.com/st/developer/document?docId=4edf1dd9ff644031820598306ca51197) does not establish the permissions of an individual CLI app. No OpenAPI credentials are used by this helper.

## Confirmed session loss during lyrics loading

A desktop start failed locally with `reason=session`. An offline regression using Musicfox v1.7.0 and an in-memory HTTP transport reproduced the failure after account restore, song URL resolution and the EAPI lyrics request. The SDK reapplied the outgoing login as a host-only cookie at the root path. The main site still recognized the account while the upload subdomain lost the session. The earlier restore-only test missed this sequence.

The session jar now ignores redundant SDK copies of the current login and CSRF values. It still honors actual server cookies, including scope changes, rotation and deletion. The test uses synthetic data and never sends a report. This confirms a client-side defect independently of any upload endpoint's acceptance policy.
