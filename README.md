# znet

A command-line tool that scans your local network to find every connected device, shows who they are (manufacturer, hostname, IP, MAC), tracks join/leave history, and gives you a real-time visual dashboard with an interactive force-directed graph.

## What It Does

**Network scanning:** Sends ARP requests to every IP on your local subnet. Each responding device is recorded with its IP, MAC, hostname (via reverse DNS), and manufacturer (from an IEEE OUI database of 39,987 entries).

**Device tracking:** `znet serve` stores results in SQLite. New and returning devices trigger join events. A device that misses three scans in a row triggers a leave event. Full history is kept across sessions.

**Live dashboard:** `znet serve` starts a web server with a dark-themed dashboard — a force-directed graph of your network, a device list sidebar, and a real-time event timeline. All powered by WebSocket.

## Install

```bash
git clone https://github.com/zubariel/znet.git
cd znet
```

Then run the install script for your OS:

```bash
# Linux
./builds/install-linux.sh

# macOS
./builds/install-macos.sh

# Windows (PowerShell as Admin)
.\builds\install-windows.ps1
```

## Usage

```bash
znet scan                          # one-shot scan, prints table
znet scan --json                   # print the result as JSON
znet scan --interface eth0         # pick the network interface
znet serve                         # continuous scan + web dashboard
znet serve --port 8080             # custom port
znet serve --interval 10           # wait 10 seconds between scans
znet serve --host 0.0.0.0          # let other devices open the dashboard
```

The dashboard has no login, so it only listens on `127.0.0.1` by default. With `--host 0.0.0.0`, anyone on your network can see your device list and history.

By default znet scans the interface that holds your default route. Networks larger than /16 are not scanned.

## Requirements

ARP scanning requires raw network access (elevated privileges):

| Platform | Requirement |
| -------- | ----------- |
| Linux | `CAP_NET_RAW` capability on the binary (set automatically by install script) |
| macOS | Run with `sudo` |
| Windows | Administrator privileges + [Npcap](https://npcap.com) installed in WinPcap compatibility mode |

## Running Tests

```bash
cargo test
```

80 tests covering ARP scanning, SQLite database operations, vendor lookup, CLI output, hostname resolution, join/leave tracking, the web server, and cross-module integration.

## Where Data Is Stored

The SQLite database lives in your platform's data directory:

| Platform | Path |
| -------- | ---- |
| Linux | `~/.local/share/znet/znet.db` |
| macOS | `~/Library/Application Support/znet/znet.db` |
| Windows | `%APPDATA%\znet\znet.db` |

## Tech Stack

- [pnet](https://docs.rs/pnet/latest/pnet/) v0.35 for raw ARP packet scanning via datalink sockets
- [axum](https://docs.rs/axum/latest/axum/) v0.7 with WebSocket support for the web server
- [tokio](https://docs.rs/tokio/latest/tokio/) v1 for async runtime
- [rusqlite](https://docs.rs/rusqlite/latest/rusqlite/) v0.31 with bundled SQLite for device/event storage
- [yew](https://yew.rs) v0.21 compiled to WebAssembly for the live dashboard frontend
- [web-sys](https://docs.rs/web-sys/latest/web_sys/) v0.3 for Canvas2D rendering and WebSocket in WASM
- [clap](https://docs.rs/clap/latest/clap/) v4 with derive macros for CLI argument parsing
- [comfy-table](https://docs.rs/comfy-table/latest/comfy_table/) v7 for terminal table output
- [dns-lookup](https://docs.rs/dns-lookup/latest/dns_lookup/) v2 for reverse DNS hostname resolution
- [chrono](https://docs.rs/chrono/latest/chrono/) v0.4 for timestamps
- [dirs](https://docs.rs/dirs/latest/dirs/) v5 for platform-appropriate data directories
- IEEE OUI CSV database with 39,987 entries for vendor lookup

## License

MIT
