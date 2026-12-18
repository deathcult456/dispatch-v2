# Dispatch V2

Dispatch V2 is a local SOCKS5 proxy for Windows. It balances outgoing TCP connections across selected Ethernet adapters. Configure SOCKS5 only in the applications you want to route through Dispatch. A single TCP connection uses one adapter.

## Install from a release

1. Download the Windows x64 ZIP from **Releases** and extract it to a permanent folder.
2. Run `DispatchV2-Tray.exe` to start the proxy, or run `Installer-DispatchV2.bat` to also start it at Windows sign-in.
3. Set your application to **SOCKS5**, host **127.0.0.1**, port **1080**, with no authentication. In Firefox, use Manual proxy configuration and select SOCKS v5.

Click the notification icon to choose physical Ethernet adapters and change the local address or port. Right-click for start, stop and startup settings. Removing the icon and the startup entry requires confirmation.

## Requirements

- Windows 10 or 11, x64, with .NET Framework 4.x available. The runtime baseline was checked on Windows 11 x64. Windows 10 compatibility has not been tested.
- At least one physical Ethernet adapter. Use two or more working Internet paths for aggregation.
- A free local TCP port. Running the proxy and enabling startup for your account require no administrator rights.

## Build from source

Install [Rustup](https://rustup.rs/) and Visual Studio Build Tools with **Desktop development with C++** and a Windows SDK. The build uses Rust 1.98.1 and the Windows .NET Framework C# compiler.

Download the tagged source ZIP or clone this repository. Open PowerShell in the source directory and run

```powershell
rustup toolchain install 1.98.1-x86_64-pc-windows-msvc
.\Build-Release.ps1
```

The Windows ZIP and its SHA-256 checksum are written to `target`. Extract the ZIP before running the tray or installer.

## Changes in V2

- Windows tray with saved adapter selection and proxy settings.
- Physical Ethernet filtering and reconnection handling for new TCP connections.
- Optional per-user startup and a local-only listener.
- SOCKS5 TCP CONNECT support. SOCKS5 UDP and system-wide interception are outside this release.

## Credits and license

Based on [alexkirsz/dispatch](https://github.com/alexkirsz/dispatch), originally by Alexandre Kirszenberg and contributors. V2 adapts its connection balancing and adds the Windows tray and packaging described above.

Dual licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
