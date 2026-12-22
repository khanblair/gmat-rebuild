# Mobile (v2)

Not part of v1. This file records the plan so v1 does not block it: `app-core` actions stay free of any transport, and v1 opens no network port.

## What it is and why

A small remote control for the desktop app, not a second mission tool. GMAT itself has no mobile app. Built with Expo (React Native) for iPhone and Android, because it is the owner's usual stack and gives secure storage and notifications.

## Allowed actions (assumed, confirm before building: Q8)

View mission status and results, start and stop runs, message the agent, approve or refuse its requests. No script editing, no file access, no key management, no permission mode changes.

## How it differs from the desktop app

| Area | Desktop | Phone |
| --- | --- | --- |
| Purpose | Build and analyze | Watch, start, stop, approve |
| Script | Full editor | Read only |
| Plots | 3D, ground track, XY | Saved images and key numbers |
| Agent | Full panel | Chat and approvals |

## Connecting and pairing

- Same Wi-Fi only. The app never exposes the Mac to the internet.
- The user turns remote access on in the desktop app, which then shows a QR code.
- The phone scans it, and the user confirms on the Mac.
- The phone finds the Mac again with local network discovery (Bonjour).
- Each phone has its own key, held in secure storage. Keys can be removed on the Mac.
- The transport is encrypted. The method (TLS with a pinned certificate, or the Noise protocol) is chosen in P8-01.

## Offline behavior

| Data | Cached | Writable offline |
| --- | --- | --- |
| Last run status and summary | yes, read only | no |
| Conversation | last messages, read only | draft kept, sent on reconnect after the user taps send |
| Approvals | no | no; they need a live connection |

A typed message is never lost. Actions are not queued for later.

## Native features

| Feature | Library | Permission prompt | If refused |
| --- | --- | --- | --- |
| QR scan | `expo-camera` | When pairing | Type the code |
| Local network | system | First discovery | Enter the address |
| App lock | `expo-local-authentication` | First approval | Device passcode |
| Notifications | `expo-notifications` | After the first run started from the phone | Status shown in the app only |

## Notifications

Triggers: run finished, agent needs approval. Content: mission name and outcome, no script text. Tapping opens the run or approval. The user can turn them off.

Limit: with a same Wi-Fi design, the phone is reached only while the app is connected. Alerts when the app is closed need Apple or Google push services, which sends data outside the network (Q12).

## Screens and gestures

Pairing, missions and runs, run detail, agent chat, approval, settings. Every gesture has a visible button.

## Design rules

Same colors and type scale as [ui-tokens.md](ui-tokens.md), safe areas respected, main actions within thumb reach, touch targets at least 44 pt on iOS and 48 dp on Android.

## Security

Keys only in the keychain or keystore. App lock before approvals. An unpaired or removed device gets nothing. Remote requests follow the desktop permission mode and are audit logged; `external` approvals from a phone show the full detail. Details: [security.md](security.md).

## Budgets (proposed)

Cold start under 2 s, app size under 50 MB, no background polling.

## Code, development and release

Code lives in `mobile/` ([project-structure.md](project-structure.md)) with its own lockfile:

```text
mobile/            (planned)
  app/             screens and routes
  components/      shared interface parts
  lib/transport/   discovery, pairing, encrypted connection
  lib/secure/      keys and app lock
  lib/theme/       tokens from ui-tokens.md
```

Run with the Expo development build. Release through TestFlight and Google Play internal testing first; store release needs a privacy statement. Commands are added to [development.md](development.md) in P8. Tasks: P8-01 and P8-02 in [build-plan.md](build-plan.md).

## Open questions

Q8 and Q12 in [progress-tracker.md](progress-tracker.md).
