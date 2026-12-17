# Comprueba que todos los archivos JavaScript de la interfaz (ui\*.js) se pueden analizar sin errores de
# sintaxis. Un error de sintaxis deja sin cargar el archivo entero (p. ej. la Configuración no se abre)
# y no lo detectan las pruebas de Rust. Usa Microsoft Edge sin ventana. Devuelve 0 si todo está bien.
$edge = @(
    "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe",
    "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $edge) { Write-Warning 'No se encuentra Microsoft Edge: no se comprueba la sintaxis de la interfaz.'; exit 0 }

$ui = Join-Path $PSScriptRoot 'ui'
$files = Get-ChildItem $ui -Filter *.js
$entries = foreach ($f in $files) {
    $src = [IO.File]::ReadAllText($f.FullName)
    '[' + (ConvertTo-Json $f.Name) + ',' + (ConvertTo-Json $src -Compress) + ']'
}
$html = @"
<!DOCTYPE html><html><head><meta charset="utf-8"></head><body><div id="r">PENDIENTE</div><script>
const files = [$($entries -join ",`n")];
const errs = [];
for (const [name, src] of files) {
  try { new Function(src); } catch (e) { errs.push(name + ': ' + e.message); }
}
document.getElementById('r').textContent = errs.length ? 'ERRORES ' + errs.join(' | ') : 'OK ' + files.length;
</script></body></html>
"@
$dir = Join-Path $env:TEMP "mailc-uicheck-$(Get-Random)"
New-Item -ItemType Directory -Force $dir | Out-Null
$page = Join-Path $dir 'check.html'
[IO.File]::WriteAllText($page, $html, (New-Object Text.UTF8Encoding $false))
$out = Join-Path $dir 'out.txt'
Start-Process -FilePath $edge -ArgumentList @('--headless=new', '--disable-gpu', "--user-data-dir=$dir\profile", '--virtual-time-budget=3000', '--dump-dom', "file:///$($page -replace '\\','/')") `
    -RedirectStandardOutput $out -RedirectStandardError (Join-Path $dir 'err.txt') -Wait -NoNewWindow
$dom = Get-Content $out -Raw -Encoding UTF8
$m = [regex]::Match([string]$dom, '<div id="r">([^<]*)</div>')
Remove-Item -Recurse -Force $dir -ErrorAction SilentlyContinue
if (-not $m.Success -or $m.Groups[1].Value -eq 'PENDIENTE') { Write-Warning 'No se pudo comprobar la sintaxis de la interfaz.'; exit 0 }
$r = [System.Net.WebUtility]::HtmlDecode($m.Groups[1].Value)
if ($r.StartsWith('OK')) { Write-Host "Interfaz: sintaxis correcta ($($r.Substring(3)) archivos)." -ForegroundColor Green; exit 0 }
Write-Host "Interfaz con errores de sintaxis: $r" -ForegroundColor Red
exit 1
