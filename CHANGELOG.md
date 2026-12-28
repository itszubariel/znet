# Changelog

All notable changes to znet will be documented in this file.

## [1.1.0] - 2026-12-28

### Added

- `--interface` for `scan` and `serve`, `--host` for `serve`, and `--json` for `scan`
- Dashboard shows scan errors, reconnects by itself, loads past events, and fits small screens
- Devices using a randomized MAC address are labelled as such

### Changed

- The dashboard listens on `127.0.0.1` by default; use `--host 0.0.0.0` to expose it
- The dashboard is embedded in the binary, so `znet serve` works from any folder
- A device must miss three scans in a row before it counts as gone
- The interface with the default route is scanned instead of the first one found
- Logs go to stderr
- WebSocket messages are now `snapshot`, `devices`, `event`, and `error`

### Fixed

- Installers did not produce a working dashboard
- Windows never found a network interface
- Slow hostname lookups made scans miss devices
- Returning devices were not saved to the event history
- The timeline only showed the latest event, and showed times in UTC
- The dashboard crashed in very small windows and did not follow window resizing
- `last_seen` was set to the time a device was declared gone
- A failed hostname lookup overwrote a known hostname
- Vendor names containing quotes were cut short
- Devices were sorted by IP as text
- Other websites could read the live device feed through the browser

## [1.0.0] - 2026-08-22

### Added

- ARP-based network scanning using raw datalink sockets via `pnet`
- IEEE OUI vendor database with 39,987 entries, parsed from the official IEEE CSV
- Reverse DNS hostname resolution for discovered devices via `dns-lookup`
- SQLite database for persistent device history using `rusqlite` with bundled SQLite
- Automatic database creation in the platform-appropriate data directory via `dirs` crate
- `znet scan` command for one-shot network scans with formatted table output (`comfy-table`)
- `znet serve` command for continuous scanning with a live web dashboard
- Axum web server with REST API endpoints: `GET /api/devices`, `GET /api/events`
- WebSocket at `/ws` with real-time join/leave events
- Rejoin events when a previously-left device comes back online
- Force-directed network graph rendered on HTML5 Canvas (Yew + WASM frontend)
- Shared type definitions between backend and frontend via `znet-types` crate
- Device list sidebar and event timeline panel
- Dark theme dashboard UI
- Cross-platform support for Linux, macOS, and Windows (Npcap required on Windows)
- Platform-specific privilege escalation hints in error messages
- 65 tests covering scanner, database, CLI, and vendor lookup
