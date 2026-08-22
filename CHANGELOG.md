# Changelog

All notable changes to znet will be documented in this file.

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
