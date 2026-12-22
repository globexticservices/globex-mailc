# Activa UNA SOLA VEZ el «Iniciar sesión con Google» de las cuentas de Gmail en Globex MailC.
#
#   .\registrar-google.ps1
#
# Google no deja crear por programa el cliente OAuth de una aplicación de correo: hay que hacerlo en la
# consola de Google Cloud (unos 5 minutos, con cualquier cuenta de Google). El script abre cada página,
# explica qué pulsar y al final pide el Id. de cliente y el secreto:
#   - los guarda en src-tauri\google-oauth.txt (fuera del repositorio, en .gitignore);
#   - los sube como secreto MAILC_GOOGLE_OAUTH de GitHub, para las compilaciones de macOS, Linux y Android.
# Desde la siguiente versión que se publique, la pestaña «Gmail» inicia sesión con Google. Sin esto, Gmail
# funciona igual con una contraseña de aplicación.
#
# El «secreto» de un cliente de escritorio no es secreto de verdad (viaja dentro del programa, como en
# Thunderbird), pero no se sube al repositorio público para que Google no lo dé por filtrado y lo anule.
$ErrorActionPreference = 'Stop'
$raiz = $PSScriptRoot
$archivo = Join-Path $raiz 'src-tauri\google-oauth.txt'

function Paso($texto, $url) {
  Write-Host ''
  Write-Host $texto -ForegroundColor Cyan
  if ($url) { Start-Process $url }
  [void](Read-Host 'Pulse Intro cuando lo haya hecho')
}

Write-Host 'Activación del inicio de sesión con Google para Gmail en Globex MailC' -ForegroundColor Green
Paso @'
1. Proyecto: en la página que se abre, cree un proyecto llamado «Globex MailC» (o elija uno existente).
'@ 'https://console.cloud.google.com/projectcreate'
Paso @'
2. Active la «Gmail API» en ese proyecto (botón «Habilitar»).
'@ 'https://console.cloud.google.com/apis/library/gmail.googleapis.com'
Paso @'
3. Pantalla de consentimiento (Google Auth Platform → Branding / Audiencia):
   - Nombre de la aplicación: Globex MailC; correo de asistencia: el suyo.
   - Audiencia: «Externo».
   - En «Acceso a datos» añada el permiso https://mail.google.com/
   - En «Audiencia» pulse «Publicar la aplicación» (estado «En producción»). Si se queda «En pruebas»,
     Google cierra la sesión de cada cuenta a los 7 días y solo entran los usuarios de prueba.
   Sin la verificación de Google caben hasta 100 cuentas, y al iniciar sesión Google avisa de que la
   aplicación no está verificada: hay que pulsar «Configuración avanzada» → «Ir a Globex MailC».
'@ 'https://console.cloud.google.com/auth/branding'
Paso @'
4. Cliente OAuth: «Crear cliente» → Tipo de aplicación «Aplicación de escritorio» → Nombre «Globex MailC»
   → Crear. Deje abierta la ventana con el Id. de cliente y el secreto.
'@ 'https://console.cloud.google.com/auth/clients'

$id = (Read-Host 'Id. de cliente (termina en .apps.googleusercontent.com)').Trim()
$secreto = (Read-Host 'Secreto del cliente (empieza por GOCSPX-)').Trim()
if ($id -notmatch '\.apps\.googleusercontent\.com$') { throw 'El Id. de cliente no parece válido.' }
if (-not $secreto) { throw 'Falta el secreto del cliente.' }

$valor = "$id $secreto"
[IO.File]::WriteAllText($archivo, $valor + "`n", (New-Object Text.UTF8Encoding $false))
Write-Host "Guardado en $archivo" -ForegroundColor Green

if (Get-Command gh -ErrorAction SilentlyContinue) {
  $valor | gh secret set MAILC_GOOGLE_OAUTH --repo globexticservices/globex-mailc
  if ($LASTEXITCODE -eq 0) { Write-Host 'Secreto MAILC_GOOGLE_OAUTH guardado en GitHub.' -ForegroundColor Green }
  else { Write-Host 'No se pudo guardar el secreto en GitHub: macOS, Linux y Android saldrán sin el inicio de sesión con Google.' -ForegroundColor Yellow }
} else {
  Write-Host 'No está instalado gh: cree a mano el secreto MAILC_GOOGLE_OAUTH en GitHub con el valor «id secreto».' -ForegroundColor Yellow
}
Write-Host ''
Write-Host 'Listo. La próxima versión que se publique ya inicia sesión con Google en la pestaña «Gmail».' -ForegroundColor Green
