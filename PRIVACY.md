# Privacy Policy

This policy covers every edition of **Radiocove**: the desktop app for Windows, macOS and Linux, the Android app (from GitHub and from Google Play) and the iOS app.

> **In short:** Radiocove has no accounts, no ads, no analytics and no crash reporting, and there is no Radiocove server. The developer does not collect, receive or sell any data about you. Your stations, favorites, settings and song history stay on your device. To work, the app talks directly to the services listed below, and only when you use the feature that needs them.

## 1. Data stored on your device

Radiocove keeps the following only on your device, in the app's own storage:

- your station library, favorites and custom stations,
- settings (theme, language, equalizer, layout),
- the history of identified songs,
- cached station images.

None of it is uploaded anywhere. It is removed when you uninstall the app, clear its data, or use **Settings → Reset**.

## 2. Services the app connects to

Like any internet app, each connection below reveals your IP address and basic technical details (such as the app name) to that service. Radiocove sends no name, e-mail, contact, location or device identifier.

| Service | What it is used for | What is sent | Desktop | Android (GitHub) | Android (Google Play) | iOS |
|---|---|---|:-:|:-:|:-:|:-:|
| [radio-browser.info](https://www.radio-browser.info/) | Searching and browsing stations | Your search text and filters | ✓ | ✓ | ✓ | ✓ |
| Radio stations | Playing a station and showing its logo | A normal request to the station's stream and logo address | ✓ | ✓ | ✓ | ✓ |
| Shazam | Identifying the song on the radio | An audio fingerprint of a few seconds of the station you are listening to | ✓ | ✓ | — | — |
| Apple ShazamKit | Identifying the song on the radio | An audio fingerprint of a few seconds of the station you are listening to | — | — | — | ✓ |
| Apple Music / iTunes Search | Cover art and song details | The artist and title currently playing | ✓ | ✓ | ✓ | ✓ |
| Google Images | Finding a logo for a station you edit | The station name you search for | ✓ | ✓ | ✓ | ✓ |
| GitHub | Update checks and release notes | A request for the latest release | ✓ | ✓ | — | — |
| Discord | "Now playing" status, if you turn it on | The station and song, through the Discord app on your computer | ✓ | — | — | — |

Notes:

- **Song recognition never uses the microphone.** The fingerprint is made from the radio stream the app is already playing. Radiocove does not ask for microphone access on any platform.
- **The Google Play edition** has no song recognition and no update check; Google Play handles its updates. Its image search opens Google Images in a visible page inside the app; on that page Google's own privacy policy and cookies apply.
- **The iOS edition** identifies songs with Apple's ShazamKit, provided by Apple under [Apple's privacy policy](https://www.apple.com/legal/privacy/).
- **The Microsoft Store edition** of the desktop app is updated by Microsoft Store.
- Station streams and logos come from servers run by the stations themselves. Some stations only offer unencrypted (HTTP) streams.

Each service handles requests under its own privacy policy: [radio-browser.info](https://www.radio-browser.info/), [Shazam](https://www.shazam.com/privacy), [Apple](https://www.apple.com/legal/privacy/), [Google](https://policies.google.com/privacy), [GitHub](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement) and [Discord](https://discord.com/privacy).

## 3. Permissions on Android

| Permission | Why |
|---|---|
| Internet and network state | To play stations and reach the services above |
| Notifications, foreground service, wake lock | To keep playing in the background and show playback controls on the lock screen and in the notification |
| Install apps (GitHub edition only) | To install an update you download from the app; not present in the Google Play edition |

The iOS app only uses background audio, to keep playing when the screen is off.

## 4. Backups and diagnostics

- **Backups** are files you create and save yourself. They contain your library, settings and song history. Radiocove never uploads them; where they go is up to you.
- **Diagnostics** (app and system version, recent errors) are shown in the app. They leave your device only if you copy or share them yourself, for example in a bug report.

## 5. Children

Radiocove is a general audience app. It does not knowingly collect data from anyone, including children under 13.

## 6. Changes to this policy

When the app's behavior changes, this page is updated and the date below changes with it. The full history of this file is public in the [Radiocove repository](https://github.com/xacnio/radiocove/commits/master/PRIVACY.md).

## 7. Contact

For any question about this policy or your privacy, open an issue on [GitHub](https://github.com/xacnio/radiocove/issues).

---
*Last Updated: December 24, 2026*
