$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    cargo +1.98.1 build --release --locked --target x86_64-pc-windows-msvc
    if ($LASTEXITCODE -ne 0) { throw 'Rust build failed.' }
    $stage = New-Item -ItemType Directory -Force 'target/release-package'
    $compiler = Join-Path $env:WINDIR 'Microsoft.NET/Framework64/v4.0.30319/csc.exe'
    & $compiler /nologo /target:winexe /platform:x64 /optimize+ "/out:$($stage.FullName)/DispatchV2-Tray.exe" Tray.cs
    if ($LASTEXITCODE -ne 0) { throw 'Tray build failed.' }
    $files = @('target/x86_64-pc-windows-msvc/release/dispatchv2.exe','Installer-DispatchV2.bat','README.md','SECURITY.md','LICENSE-MIT','LICENSE-APACHE')
    Copy-Item -LiteralPath $files -Destination $stage.FullName
    $zip = 'target/DispatchV2-2.0.0-windows-x64.zip'
    Compress-Archive -Path "$($stage.FullName)/*" -DestinationPath $zip -Force
    $hash = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  DispatchV2-2.0.0-windows-x64.zip" | Set-Content -Encoding ascii 'target/SHA256SUMS.txt'
} finally { Pop-Location }
