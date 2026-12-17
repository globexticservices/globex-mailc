# Compila Globex MailC para Windows y genera los instaladores MSI y NSIS.
#
#   .\build-windows.ps1              → sube la versión (2.0.4 → 2.0.5) y compila
#   .\build-windows.ps1 -Publicar    → además copia el instalador a Z:\TECNICO DPTO y Z:\administracion (y quita los anteriores)
#                                      y sube el código a GitHub con la etiqueta v<versión>: GitHub compila Windows, macOS y Linux
#                                      y publica la versión. Los equipos se actualizan solos al abrir la aplicación (GitHub; Z: sin Internet)
#   .\build-windows.ps1 -MismaVersion → compila sin cambiar la versión (pruebas)
#
# Sin ErrorActionPreference=Stop: en PowerShell 5.1 convertiría la salida normal de cargo (stderr) en errores.
# Los fallos se detectan con $LASTEXITCODE.
param(
    [switch]$Publicar,
    [string[]]$Carpeta = @('Z:\TECNICO DPTO', 'Z:\administracion'),
    [switch]$MismaVersion
)
$env:Path = [Environment]::GetEnvironmentVariable('Path', 'User') + ';' + [Environment]::GetEnvironmentVariable('Path', 'Machine')

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw 'No se encuentra Rust. Instálelo desde https://rustup.rs (toolchain MSVC).'
}
cargo tauri --version *> $null
if ($LASTEXITCODE -ne 0) {
    Write-Host 'Instalando tauri-cli 2...'
    cargo install tauri-cli --version '^2' --locked
}

# Clave de firma de las actualizaciones (fuera del proyecto; nunca se sube a GitHub)
$signKey = Join-Path $env:USERPROFILE '.tauri\globex-mailc.key'
if (-not (Test-Path $signKey)) { throw "Falta la clave de firma de las actualizaciones: $signKey" }
$env:TAURI_SIGNING_PRIVATE_KEY = [IO.File]::ReadAllText($signKey).Trim()
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ''

$src = Join-Path $PSScriptRoot 'src-tauri'
$conf = Join-Path $src 'tauri.conf.json'
$cargoToml = Join-Path $src 'Cargo.toml'
$utf8 = New-Object System.Text.UTF8Encoding $false

# Versión: cada compilación lleva un número nuevo, para que la actualización automática la detecte
$confText = [IO.File]::ReadAllText($conf)
$m = [regex]::Match($confText, '"version":\s*"(\d+)\.(\d+)\.(\d+)"')
if (-not $m.Success) { throw 'No se encuentra la versión en tauri.conf.json.' }
$version = "$($m.Groups[1].Value).$($m.Groups[2].Value).$($m.Groups[3].Value)"
$previous = $version
if (-not $MismaVersion) {
    $version = "$($m.Groups[1].Value).$($m.Groups[2].Value).$([int]$m.Groups[3].Value + 1)"
    [IO.File]::WriteAllText($conf, $confText.Remove($m.Index, $m.Length).Insert($m.Index, "`"version`": `"$version`""), $utf8)
    $toml = [IO.File]::ReadAllText($cargoToml)
    $toml = ([regex]'(?m)^version = "[^"]*"').Replace($toml, "version = `"$version`"", 1)
    [IO.File]::WriteAllText($cargoToml, $toml, $utf8)
}
Write-Host "Versión: $version" -ForegroundColor Cyan

Push-Location $src
$ok = $false
try {
    & (Join-Path $PSScriptRoot 'check-ui.ps1')
    if ($LASTEXITCODE -ne 0) { throw 'La interfaz tiene errores de sintaxis.' }
    # En release: comparte lo compilado con la versión final y no llena el disco con target\debug (17 GB)
    cargo test --release
    if ($LASTEXITCODE -ne 0) { throw 'Las pruebas han fallado.' }
    cargo tauri build
    if ($LASTEXITCODE -ne 0) { throw 'La compilación ha fallado.' }
    $ok = $true
    Write-Host "`nInstaladores generados:" -ForegroundColor Green
    Get-ChildItem -Recurse 'target\release\bundle' -Include *.msi, *.exe | Where-Object { $_.Name -like "*_$($version)_*" } | ForEach-Object { "  $($_.FullName)" }
} finally {
    Pop-Location
    # Si falla, la versión vuelve a la anterior (no se «gastan» números)
    if (-not $ok -and $version -ne $previous) {
        [IO.File]::WriteAllText($conf, $confText, $utf8)
        $toml = [IO.File]::ReadAllText($cargoToml)
        [IO.File]::WriteAllText($cargoToml, ([regex]'(?m)^version = "[^"]*"').Replace($toml, "version = `"$previous`"", 1), $utf8)
    }
}

if ($Publicar) {
    # Nunca se publica (ni se borra nada) si la compilación no ha terminado bien o falta el instalador
    if (-not $ok) { Write-Host "`nNo se publica: la compilación no ha terminado bien." -ForegroundColor Red; exit 1 }
    $setup = Join-Path $src "target\release\bundle\nsis\Globex MailC_$($version)_x64-setup.exe"
    if (-not (Test-Path $setup)) { Write-Host "`nNo se publica: no existe $setup." -ForegroundColor Red; exit 1 }
    $hash = (Get-FileHash $setup).Hash
    foreach ($c in $Carpeta) {
        if (-not (Test-Path $c)) { throw "No se puede acceder a $c." }
        Copy-Item $setup $c -Force -ErrorAction Stop
        $copia = Join-Path $c (Split-Path $setup -Leaf)
        if (-not $hash -or -not (Test-Path $copia) -or (Get-FileHash $copia).Hash -ne $hash) { Write-Host "`nLa copia en $c no coincide con el instalador: no se borran los anteriores." -ForegroundColor Red; exit 1 }
        # Los instaladores anteriores se quitan: así en la carpeta solo queda la versión vigente
        Get-ChildItem $c -Filter 'Globex MailC_*_x64-setup.exe' | Where-Object { $_.Name -ne (Split-Path $setup -Leaf) } | Remove-Item -Force
        Write-Host "`nPublicado en $c. Los equipos se actualizarán a la $version al abrir la aplicación." -ForegroundColor Green
    }

    # GitHub: se sube el código con la etiqueta v<versión>; GitHub compila Windows, macOS y Linux y
    # publica la versión (Release), de la que se actualizan solos los clientes
    Push-Location $PSScriptRoot
    try {
        git add -A
        git commit -q -m "Globex MailC $version"
        if ($LASTEXITCODE -ne 0) { Write-Host 'Sin cambios que confirmar en git.' -ForegroundColor Yellow }
        git tag -a "v$version" -m "Globex MailC $version"
        git push -q origin HEAD
        if ($LASTEXITCODE -ne 0) { throw 'No se pudo subir el código a GitHub.' }
        git push -q origin "v$version"
        if ($LASTEXITCODE -ne 0) { throw 'No se pudo subir la etiqueta a GitHub.' }
        Write-Host "`nSubido a GitHub (v$version). Los instaladores de Windows, macOS y Linux estarán en Releases en unos 20 minutos." -ForegroundColor Green
    } finally { Pop-Location }
}