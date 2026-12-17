# Registra UNA SOLA VEZ la aplicación «Globex MailC» en Microsoft Entra ID, para que cualquier cuenta de
# Microsoft 365 (Exchange Online) se conecte solo con su correo, sin que nadie tenga que crear nada.
#
#   .\registrar-microsoft365.ps1
#
# Pide iniciar sesión con una cuenta de administrador de Microsoft 365 (de Globex). Crea la aplicación
# multiinquilino y de cliente público, con los permisos delegados que usa el programa, y guarda su Id. en
# src-tauri\microsoft365-client-id.txt. Desde la siguiente versión que se publique, el programa lo lleva
# dentro. Si la aplicación ya existe, solo vuelve a escribir su Id. (se puede ejecutar más de una vez).
#
# El Id. de aplicación no es secreto: viaja en el programa y en el inicio de sesión, como en cualquier
# programa de correo. No hay ninguna contraseña ni certificado de la aplicación.
$ErrorActionPreference = 'Stop'
$nombre = 'Globex MailC'
$graph = '00000003-0000-0000-c000-000000000000'   # Microsoft Graph
# Los mismos permisos que pide src-tauri\src\backends\oauth.rs (SCOPES_FULL)
$permisos = 'offline_access', 'User.Read', 'Mail.ReadWrite', 'Mail.Send', 'Calendars.ReadWrite', 'Contacts.ReadWrite',
  'Tasks.ReadWrite', 'MailboxSettings.ReadWrite', 'Mail.ReadWrite.Shared', 'Mail.Send.Shared',
  'Calendars.ReadWrite.Shared', 'Contacts.ReadWrite.Shared'

if (-not (Get-Module -ListAvailable Microsoft.Graph.Applications)) {
  Write-Host 'Instalando el módulo oficial de Microsoft Graph para PowerShell (solo la primera vez)…' -ForegroundColor Cyan
  Install-Module Microsoft.Graph.Applications -Scope CurrentUser -Force -AllowClobber
}
Import-Module Microsoft.Graph.Applications
Write-Host 'Inicie sesión con una cuenta de administrador de Microsoft 365 en la ventana que se abre…' -ForegroundColor Cyan
Connect-MgGraph -Scopes 'Application.ReadWrite.All' -NoWelcome

# Identificadores de los permisos, leídos del propio Microsoft Graph
$sp = Get-MgServicePrincipal -Filter "appId eq '$graph'"
$acceso = foreach ($p in $permisos) {
  $s = $sp.Oauth2PermissionScopes | Where-Object Value -eq $p
  if (-not $s) { throw "No se encuentra el permiso $p" }
  @{ Id = $s.Id; Type = 'Scope' }
}

$app = Get-MgApplication -Filter "displayName eq '$nombre'" | Select-Object -First 1
$datos = @{
  SignInAudience         = 'AzureADMultipleOrgs'        # cuentas de cualquier empresa con Microsoft 365
  IsFallbackPublicClient = $true                         # programa de escritorio: sin secreto
  PublicClient           = @{ RedirectUris = @('http://localhost') }
  RequiredResourceAccess = @(@{ ResourceAppId = $graph; ResourceAccess = @($acceso) })
}
if ($app) {
  Update-MgApplication -ApplicationId $app.Id @datos
  Write-Host "La aplicación «$nombre» ya existía: actualizada." -ForegroundColor Green
} else {
  $app = New-MgApplication -DisplayName $nombre @datos
  Write-Host "Aplicación «$nombre» creada." -ForegroundColor Green
}
# Para que se pueda aprobar en la propia empresa
if (-not (Get-MgServicePrincipal -Filter "appId eq '$($app.AppId)'")) { New-MgServicePrincipal -AppId $app.AppId | Out-Null }

$file = Join-Path $PSScriptRoot 'src-tauri\microsoft365-client-id.txt'
[IO.File]::WriteAllText($file, $app.AppId, (New-Object Text.UTF8Encoding $false))
Write-Host ''
Write-Host "Id. de aplicación: $($app.AppId)  (guardado en $file)" -ForegroundColor Green
Write-Host ''
Write-Host 'Para aprobarla para toda la empresa de una vez (así nadie ve la pantalla de permisos), abra como administrador:'
Write-Host "  https://login.microsoftonline.com/organizations/adminconsent?client_id=$($app.AppId)" -ForegroundColor Yellow
Disconnect-MgGraph | Out-Null
