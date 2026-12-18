# Security

Dispatch V2 accepts unauthenticated SOCKS5 connections on loopback only. Any local process that can reach the configured port can use it. The tray writes startup and settings under HKEY_CURRENT_USER. The release includes two unsigned Windows executables and does not install a network driver.

Compare the ZIP with SHA256SUMS.txt using PowerShell:

```powershell
Get-FileHash .\DispatchV2-2.0.0-windows-x64.zip -Algorithm SHA256
```

The checksum checks file integrity. To audit the build, use the tagged sources and Cargo.lock. To look for known Rust dependency advisories, run [cargo audit](https://github.com/rustsec/rustsec/tree/main/cargo-audit).

Report suspected vulnerabilities privately through the repository's Security tab when private reporting is enabled.
