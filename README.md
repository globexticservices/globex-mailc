# Globex MailC

Cliente de correo de escritorio con aspecto de Outlook para **Microsoft Exchange Server (on-premise, EWS)**
y **Exchange Online / Microsoft 365 (Microsoft Graph)**, para Windows, macOS, Linux y Android.

Tecnología: **Rust + Tauri 2 + SQLite + Tantivy**.

## Descargas

En **[Releases](https://github.com/globexticservices/globex-mailc/releases/latest)**:

| Sistema | Archivo |
|---|---|
| Windows 10/11 | `Globex.MailC_<versión>_x64-setup.exe` |
| macOS (Apple Silicon e Intel) | `Globex.MailC_<versión>_universal.dmg` |
| Linux | `.AppImage` (se actualiza sola), `.deb` (Debian/Ubuntu) o `.rpm` (Fedora) |
| Arch Linux / CachyOS | `Globex.MailC_arch.pkg.tar.zst`: `sudo pacman -U Globex.MailC_arch.pkg.tar.zst` |
| Android (móviles y plegables) | `Globex.MailC_android.apk` |

La aplicación se actualiza sola al abrirse: busca la última versión en GitHub (firmada por el proyecto; no se instala nada sin esa firma) y, si no hay Internet, en la carpeta de red configurada (Windows).

**macOS**: la aplicación no está firmada por Apple. Si al abrirla dice que está dañada o que no se puede abrir, en Terminal:
`xattr -cr "/Applications/Globex MailC.app"`

**Publicar una versión**: `.\build-windows.ps1 -Publicar` (compila, publica en la carpeta de red y sube a GitHub con la etiqueta `v<versión>`; GitHub compila Windows, macOS, Linux y Android y publica la versión).

## Características

- Interfaz de tres paneles al estilo de Outlook: árbol de carpetas, lista de mensajes agrupada por fecha y panel de lectura.
- Varias cuentas a la vez, de Exchange on-premise y de Exchange Online.
- **Caché local sin conexión** en SQLite. El periodo de correo que se guarda se elige en meses, como en Outlook:
  1, 3, 6, 12, 24, 36 o 60 meses, o todo el buzón.
- **Búsqueda de texto completo** e instantánea con Tantivy, sin distinguir acentos ni mayúsculas:
  - palabras (por su comienzo), "frases exactas", direcciones completas (`ana.ruiz@globex.es`) y dominios (`@globex.es`)
    en remitente, destinatarios, asunto, cuerpo y nombres de adjuntos;
  - operadores: `de:` `para:` `asunto:` `cuerpo:` `adjunto:` `desde:2026-01-01` `hasta:31/01/2026` `fecha:hoy`
    `tiene:adjunto` `es:noleido` `es:marcado` `es:importante`;
  - **búsqueda avanzada** (botón de filtros del cuadro de búsqueda): remitente y destinatario con autocompletado,
    asunto, texto, adjunto, intervalo de fechas (hoy, últimos 7 días, este mes, mes pasado, este año o intervalo propio),
    con adjuntos, no leídos, marcados, importancia alta, carpeta actual o todo el buzón. Los filtros activos aparecen
    como etiquetas sobre los resultados y se pueden quitar uno a uno;
  - «Buscar en el servidor» repite la misma búsqueda, con sus filtros, en el correo que está fuera de la caché.
  - Si el índice no contiene todos los mensajes de la caché (versión anterior o cierre inesperado), se reconstruye
    solo al arrancar.
- **Libreta de direcciones automática** (`addresses.sqlite`, aparte de la caché de correo; no se borra al reconstruir la
  caché): recoge las direcciones de todo el correo enviado y recibido. Incluye el correo antiguo que queda fuera del
  periodo en caché, que se recorre una vez en el servidor. Al escribir un destinatario sugiere contactos y direcciones
  por cualquier parte del nombre o del correo. Las direcciones a las que usted escribe aparecen primero. Una sugerencia
  se quita con la ✕ o con Mayús+Supr.
- **Reglas** (Inicio → Reglas, o botón derecho sobre un mensaje → «Crear regla…»): se guardan en el servidor de Exchange,
  así que se aplican al correo que llega aunque la aplicación esté cerrada y son las mismas que en Outlook y OWA.
  Condiciones: de, el remitente contiene (p. ej. `@acme.com`), el asunto contiene, el cuerpo contiene, enviado a,
  tiene adjuntos. Acciones: mover a una carpeta, marcar como leído, eliminar, no aplicar más reglas. Al crear la regla
  se puede **ejecutar en ese momento** sobre una carpeta, incluido el correo antiguo que solo está en el servidor.
  El administrador permite activar, desactivar, ordenar, modificar, eliminar y ejecutar reglas. Las reglas con opciones
  que la aplicación no sabe editar (reenviar, excepciones…) se muestran y se pueden activar o eliminar, no modificar.
  En Microsoft 365 hace falta el permiso delegado `MailboxSettings.ReadWrite`: la primera vez se pide iniciar sesión
  de nuevo para concederlo.- **PubliDetector** (Inicio → PubliDetector): lista los remitentes de la Bandeja de entrada a los que nunca se ha
  contestado, ni a ellos ni a nadie que fuera en copia (CC) en sus mensajes. Lo enviado sale de Elementos enviados en
  caché y de la libreta de direcciones, que incluye el correo enviado antiguo del servidor. Por defecto se ocultan los
  contactos y los remitentes del propio dominio. Para cada remitente: **Mover** lleva a Correo no deseado todo su
  correo de la Bandeja de entrada (también el antiguo del servidor), **Borrar** lo elimina (a Elementos eliminados) y **Regla** lo añade a la regla de servidor
  «PubliDetector», que mueve siempre su correo a Correo no deseado. La lista se ordena haciendo clic en las columnas o con
  «Ordenar por» (mensajes, último, remitente, dirección, dominio, asunto, seleccionados primero) y tiene un cuadro de
  búsqueda (Ctrl+F) por nombre, dirección, dominio o asunto, con las coincidencias resaltadas.
- **SpamCleaner** (Inicio → SpamCleaner): puntúa de 0 a 100 cada mensaje en caché de la carpeta seleccionada según
  lo probable que sea spam o fraude (suplantación de marcas, enlaces engañosos, adjuntos peligrosos, palabras típicas,
  dominios raros; resta su dominio, sus contactos y los remitentes a los que ha escrito), lo ordena de mayor a menor con
  colores y los motivos, y elimina (o mueve a Correo no deseado) los marcados. Se calcula en el equipo (`spamclean.rs`).
- **Hoy** (Ctrl+5): el correo recibido hoy con panel de lectura (responder, reenviar, eliminar, archivar, marcar, leído,
  responder a convocatorias), la agenda del día (en curso, próxima, «Unirse», crear eventos) y las tareas vencidas o
  que vencen hoy (alta rápida, completar, importancia, editar). Se actualiza sola y cambia de día a medianoche.- Correo más antiguo que el periodo en caché: se consulta en línea bajo demanda («Hay más elementos en el servidor»).
- Redactar, responder, responder a todos y reenviar, con formato enriquecido, adjuntos, importancia, firma por cuenta
  y autocompletado de direcciones.
- Mover (también arrastrando a una carpeta), archivar, eliminar, marcar como leído o no leído, y marcar mensajes.
- **Correo al instante** en Exchange on-premise: notificaciones en tiempo real de EWS (streaming, push.rs). Solo se actualizan las carpetas afectadas, con una revisión de seguridad cada 30 min. Sin avisos (Graph, cortes), sincronización en segundo plano: cada 60 s la bandeja de entrada y la carpeta abierta, cada 10 min todas las carpetas.
- **Ayuda** integrada (F1), con buscador (ui/help.js).
- **Conversaciones habituales** (Ctrl+8): personas detectadas solas con el correo de la caché, estado de cada conversación, aviso rojo de lo que está sin contestar y resumen opcional con Claude (src-tauri/src/habitual.rs, ui/habitual.js).
- **Autoagendar**: propuestas de fechas libres del calendario dentro del horario configurado, en las respuestas propuestas y con «Proponer fechas» al redactar (src-tauri/src/schedule.rs, ui/schedule.js).
- **Imágenes redimensionables** en el editor (ui/imgresize.js).
- `build-windows.ps1` comprueba antes de compilar la sintaxis de toda la interfaz (`check-ui.ps1`, con Edge sin ventana).
- **Calendario** (Ctrl+2):
  - vistas Día, Semana laboral, Semana y Mes, con minicalendario y varios calendarios por cuenta, cada uno con su color;
  - crear, editar y eliminar eventos y reuniones con asistentes y autocompletado;
  - aceptar, aceptar provisionalmente o rechazar convocatorias, desde el calendario o desde el propio mensaje;
  - avisos con «Posponer» y «Descartar», y botón «Unirse» para reuniones de Teams, Zoom, Meet o Webex;
  - búsqueda en el calendario.
- **Contactos** (Ctrl+3): lista alfabética con búsqueda, ficha, alta, edición y eliminación. Los contactos alimentan el
  autocompletado de direcciones al redactar.
- **Tareas** (Ctrl+4): listas, alta rápida, completar con un clic, importancia, vencimiento, estado y notas
  (en Exchange Online son las listas de Microsoft To Do).
- Calendario, contactos y tareas también se guardan en la caché SQLite y se consultan sin conexión. El calendario se
  guarda desde el inicio del periodo de correo en caché hasta 18 meses en adelante. Fuera de ese intervalo se consulta
  al servidor.

## Autenticación

| Tipo de cuenta | Protocolo | Autenticación |
|---|---|---|
| Exchange Server 2013/2016/2019/SE | EWS (SOAP) | NTLMv2 o Basic. Autodiscover si no se indica el servidor |
| Exchange Online / Microsoft 365 | Microsoft Graph | OAuth 2.0 con PKCE en el navegador del sistema (admite MFA) |

Las contraseñas y los tokens de actualización se guardan cifrados con AES-256-GCM. La clave maestra se guarda en el
almacén de credenciales del sistema: el Administrador de credenciales en Windows, Secret Service (GNOME Keyring o
KWallet) en Linux.

### Registrar la aplicación en Entra ID (solo para Exchange Online)

**Una sola vez para todos**: `.\registrar-microsoft365.ps1`, con una cuenta de administrador de Microsoft 365.
Crea la aplicación «Globex MailC» (multiinquilino, cliente público, con todos los permisos) y guarda su Id. en
`src-tauri/microsoft365-client-id.txt`. A partir de la versión siguiente que se publique, el programa lo lleva
dentro y las cuentas de Microsoft 365 se agregan solo con el correo. En otras empresas, su administrador tiene
que aprobar Globex MailC la primera vez (Microsoft lo exige para aplicaciones de otros).

A mano, o para usar un registro propio (se pone en «Opciones avanzadas» al agregar la cuenta):

1. En <https://entra.microsoft.com>, abra **Aplicaciones → Registros de aplicaciones → Nuevo registro**.
2. Tipos de cuenta: solo su organización, o la opción multiinquilino que corresponda.
3. URI de redirección: plataforma **Aplicación móvil y de escritorio (cliente público)**, valor `http://localhost`.
4. En **Permisos de API → Microsoft Graph → Permisos delegados**, añada `Mail.ReadWrite`, `Mail.Send`, `User.Read`,
   `Calendars.ReadWrite`, `Contacts.ReadWrite`, `Tasks.ReadWrite`, `MailboxSettings.ReadWrite` (reglas) y `offline_access`. Si la directiva del inquilino lo
   exige, conceda el consentimiento de administrador.

   Las cuentas agregadas antes de que existieran el calendario, los contactos y las tareas no tienen esos tres permisos.
   Hay que quitarlas y volver a agregarlas para conceder el consentimiento de nuevo; el correo sigue funcionando
   mientras tanto.
5. En **Autenticación**, active **Permitir flujos de clientes públicos**.
6. Copie el **Id. de aplicación (cliente)** en el cuadro de alta de la cuenta.

## Dónde se guardan los datos

| Sistema | Carpeta |
|---|---|
| Windows | `%APPDATA%\es.globex.mailc\` |
| Linux | `~/.local/share/es.globex.mailc/` |

Contenido de esa carpeta:

```
accounts.json                    configuración de las cuentas (sin contraseñas)
addresses.sqlite                 libreta de direcciones para el autocompletado (todas las cuentas)
accounts/<id>/cache.sqlite       caché (carpetas, mensajes, cuerpos, adjuntos en línea, eventos, contactos, tareas)
accounts/<id>/index/             índice de búsqueda Tantivy
secrets/                         secretos cifrados
```

La variable de entorno `MAILC_DATA_DIR` usa otra carpeta, para un modo portátil o un perfil de pruebas.

Desde **Configuración** se pueden hacer estas operaciones de mantenimiento:
- cambiar los meses en caché; el correo que queda fuera del nuevo periodo se elimina;
- ver el tamaño de la caché;
- reconstruir la caché y el índice.

Al arrancar por primera vez se importan las cuentas de la versión en Python (CorreoExchange). Las contraseñas no se
importan y se pedirán de nuevo.

## Compilar

### Windows

Requisitos:
- Rust (MSVC);
- Visual Studio Build Tools con «Desarrollo para el escritorio con C++»;
- WebView2, que ya viene incluido en Windows 10 y 11.

```powershell
.\build-windows.ps1
```

Genera los instaladores MSI y NSIS en `src-tauri\target\release\bundle\`.

### Linux (Debian/Ubuntu)

```bash
./build-linux.sh
```

El script instala las dependencias del sistema:
- `libwebkit2gtk-4.1-dev`
- `libgtk-3-dev`
- `libayatana-appindicator3-dev`
- `librsvg2-dev`
- `libdbus-1-dev`
- `build-essential`

Después instala `tauri-cli` si falta y genera `.deb` y `.AppImage` en `src-tauri/target/release/bundle/`.
En Fedora, las dependencias equivalentes son `webkit2gtk4.1-devel`, `gtk3-devel`, `librsvg2-devel`, `dbus-devel` y
`libappindicator-gtk3-devel`.

Hay que compilar en cada sistema: Tauri no genera de forma cruzada el paquete de Linux desde Windows ni el de Windows
desde Linux.

### Desarrollo

```bash
cd src-tauri
cargo tauri dev      # ejecutar con recarga
cargo test           # pruebas unitarias y de integración
```

## Pruebas automáticas

`cargo test` ejecuta 28 pruebas:

- NTLMv2, con los vectores oficiales de MS-NLMP 4.2.4.
- Análisis de las respuestas SOAP de EWS: GetItem, FindItem, errores por elemento y SOAP Fault.
- Caché SQLite: periodo en meses, purga y contadores de no leídos.
- Índice Tantivy: acentos, prefijos, filtros por campo, filtro por carpeta, orden por fecha, direcciones, dominios,
  frases exactas e intervalos de fechas. Interpretación de operadores y de la búsqueda en el servidor (AQS/KQL).
- Libreta de direcciones: enviados y recibidos, búsqueda por nombre, apellido, parte de la dirección o dominio, sin
  acentos, y orden de las sugerencias.
- Prueba de extremo a extremo contra un servidor EWS simulado que exige NTLM orientado a conexión, como IIS. Comprueba
  la conexión, las carpetas, la sincronización y el marcado como leído, que se reutiliza un único handshake, y que se
  rechaza una contraseña errónea.
- Calendario, contactos y tareas:
  - análisis de los elementos de EWS y Graph;
  - caché de eventos, que conserva los detalles de los eventos sin cambios;
  - búsqueda sin acentos;
  - zonas horarias de Windows y fechas de solo día;
  - contra el servidor EWS simulado: carpetas (omite las ocultas y las del sistema), vista de calendario y creación de
    una reunión con su zona horaria y el orden de elementos que exige el esquema.

## Estructura

```
ui/                       interfaz (HTML/CSS/JS sin dependencias)
  index.html, app.js      ventana principal (correo)
  pim.js                  calendario, contactos, tareas y avisos
  today.js                vista «Hoy»
  rules.js                reglas (crear, administrar y ejecutar)
  publi.js                PubliDetector
  compose.html/.js        ventana de redacción
  view.html/.js           mensaje en ventana propia
  common.js, styles.css   utilidades y estilo Fluent
src-tauri/src/
  main.rs, commands.rs    arranque y comandos invocables desde la interfaz
  state.rs, sync.rs       estado de las cuentas y sincronización por reconciliación
  cache.rs, cache_pim.rs  caché SQLite (correo; calendario, contactos y tareas)
  pim_sync.rs             sincronización de calendario, contactos y tareas
  pim_commands.rs         comandos de calendario, contactos y tareas
  tz.rs                   zonas horarias (IANA → Windows) y fechas
  index.rs, search.rs     índice Tantivy e interpretación de las búsquedas
  addressbook.rs          libreta de direcciones (autocompletado)
  harvest.rs              recopilación de direcciones (caché y correo antiguo del servidor)
  rules.rs                condiciones de las reglas y ejecución inmediata sobre una carpeta
  publi.rs                PubliDetector: remitentes nunca contestados
  accounts.rs             configuración y secretos cifrados
  backends/ews/           cliente EWS (SOAP, NTLM, Autodiscover)
  backends/graph.rs       cliente Microsoft Graph
  backends/oauth.rs       OAuth 2.0 con PKCE
```

## Eliminar

- **Supr** mueve a *Elementos eliminados* (correo, contactos; las tareas de Microsoft To Do no pasan por esa carpeta).
- **Mayús+Supr** elimina definitivamente, previa confirmación. Dentro de *Elementos eliminados*, Supr también elimina definitivamente.
- Tras mover o eliminar, la carpeta de destino se actualiza aunque haya otra sincronización en curso.

## Buzones compartidos y delegados

- Menú del botón «Agregar» de la barra lateral, o botón derecho sobre la cuenta → *Agregar buzón compartido o delegado…*
- **Exchange Server**: al conectar la cuenta se consultan los buzones que Exchange le asigna automáticamente (Autodiscover, los mismos que Outlook abre solo) y se ofrece agregarlos.
- **Microsoft 365**: Graph no informa de ellos; se agregan escribiendo la dirección. Requiere los permisos `Mail.ReadWrite.Shared`, `Mail.Send.Shared`, `Calendars.ReadWrite.Shared` y `Contacts.ReadWrite.Shared` (se piden al volver a iniciar sesión). Las reglas y Microsoft To Do de un buzón compartido no están disponibles en Graph.
- Cada buzón usa las credenciales de la cuenta principal y tiene su propia caché e índice. Al quitar la cuenta principal se quitan también sus buzones.

## WhatsApp

Botón de la barra lateral (Ctrl+6): WhatsApp Web, el cliente oficial, incrustado en la ventana. Se vincula una vez con el código QR del teléfono y la sesión se conserva. El botón muestra los chats sin leer. Los enlaces de los chats se abren en el navegador. La página de WhatsApp no tiene acceso a la aplicación ni a las cuentas de correo.

## Notificaciones

- **Correo**: notificación de Windows por cada correo sin leer que llega a la Bandeja de entrada (de cualquier cuenta o buzón compartido) mientras la app está abierta. Si llegan más de 3 a la vez, un único aviso. No avisa si ya está viendo esa carpeta.
- **WhatsApp**: los avisos de WhatsApp Web se muestran como notificaciones de Windows (con WhatsApp abierto u oculto en segundo plano).
- Se activan o desactivan en la pestaña *Vista* (y *Avisos de WhatsApp* también en la pestaña WhatsApp).

## Exchange: limitación de peticiones

Con varios buzones abiertos con el mismo usuario, Exchange puede responder «servidor ocupado» (throttling). La app limita a 3 las peticiones simultáneas y, ante ese error, espera lo que indica el servidor y reintenta. Si el servidor no devuelve carpetas, se conserva la caché local en lugar de vaciarla.

## Favoritos

Sección arriba del panel de carpetas. Clic derecho en cualquier carpeta o bandeja (de cualquier cuenta o buzón compartido) → *Agregar a Favoritos*. En Favoritos, clic derecho → *Quitar*, *Subir* o *Bajar*. Se puede arrastrar correo a una carpeta de Favoritos para moverlo (dentro de la misma cuenta).

## Configuración

Botón de engranaje (barra lateral o cabecera). Los cambios se aplican al momento.

- **Cuentas y buzones**: cada cuenta con su estado y su ficha (nombre, meses de caché, firma, datos de la caché, reconstruir, conectar, quitar). Debajo, sus buzones compartidos y delegados: los agregados y los que Exchange ofrece, que se pueden *Agregar* o *Ignorar*. Para los buzones nuevos que detecte Exchange: *Preguntar*, *Agregar solos* o *No agregar*.
- **Ventanas y lectura**: módulo al abrir, panel de lectura, panel de carpetas, vista previa, agrupar por fecha, cuándo marcar como leído, confirmar al eliminar. El tamaño y la posición de las ventanas se recuerdan.
- **Apariencia**: tema claro, oscuro o como Windows; color de acento (12 predefinidos o cualquiera); fuente; tamaño de la interfaz (80–150 %); densidad de la lista. Se aplica también a las ventanas de redactar y de leer.
- **Notificaciones**: correo, buzones compartidos, WhatsApp, y una notificación de prueba.
- **WhatsApp**: mostrar el botón, cargarlo al iniciar, recargar, cerrar.

## Ordenar la lista

Botón a la derecha de «Todos / No leídos / Marcados»: por fecha, de, para, asunto (sin «RE:»/«RV:»), tamaño, importancia, marca, datos adjuntos o leído/no leído, en orden ascendente o descendente, con o sin grupos. Se recuerda por carpeta. Lo ordena la caché local (SQLite), así que funciona igual con miles de mensajes; también se aplica a los resultados de búsqueda.

## Imágenes y remitentes seguros

- Como en Outlook, las imágenes y el contenido de internet de un correo solo se descargan solos si el remitente es de confianza: lista de *remitentes seguros*, contactos o la propia organización (configurable). Si no, el mensaje muestra un aviso con **Descargar contenido**, **Agregar a remitentes seguros** y **Confiar en @dominio**. Las imágenes incrustadas en el mensaje se ven siempre.
- Las imágenes se piden sin cabecera «Referer» (muchos servidores rechazan las que vienen de otra web) y, si aun así alguna no carga, se descarga desde la aplicación y se incrusta. Las hojas de estilo externas de los correos HTML ya se aplican.
- Menú ⋯ del mensaje: *Ver en el navegador* (para diseños que no se muestren bien), *Descargar imágenes y contenido*, *Agregar/Quitar de remitentes seguros*. Botón derecho en la lista: *Agregar remitente a remitentes seguros*.
- Configuración → *Remitentes seguros*: cuándo descargar (preguntar siempre, solo remitentes seguros, siempre), confiar en contactos y en la organización, y la lista de direcciones y dominios (agregar, buscar, quitar, importar, exportar, vaciar).

## WhatsApp: enlaces

Los enlaces de los chats se abren en el navegador predeterminado; los de correo (mailto:) abren un *Correo nuevo* en Globex MailC.

## macOS

Las apps de Mac solo se pueden compilar en macOS (Apple no permite hacerlo desde Windows).

- **En un Mac**: `./build-macos.sh` instala lo necesario (herramientas de Xcode, Rust, Tauri) y genera `Globex MailC.app` y el `.dmg` universal (Apple Silicon e Intel) en `src-tauri/target/universal-apple-darwin/release/bundle/`. Con `--native`, solo para la arquitectura de ese Mac (más rápido).
- **Sin Mac**: suba el proyecto a un repositorio de GitHub y ejecute el flujo *Compilar* (pestaña *Actions* → *Run workflow*, archivo `.github/workflows/build.yml`). Genera el `.dmg` de macOS y los instaladores de Windows, descargables desde la ejecución.
- **Sin firma de Apple**, la primera vez macOS avisa de que la app es de un desarrollador no identificado: clic derecho en la app → *Abrir* → *Abrir*. Para distribuirla sin ese aviso hace falta una cuenta de Apple Developer (firma y notarización: variables `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID`).
- En macOS los atajos usan ⌘ en lugar de Ctrl. Las contraseñas se guardan cifradas en la carpeta de datos de la app, igual que en Windows.

## Teams

Botón **Teams** en la barra lateral (Ctrl+7): Microsoft Teams en su versión web (teams.microsoft.com) integrado en la ventana, igual que WhatsApp.

- La primera vez se inicia sesión con la cuenta de Microsoft 365 (incluido el inicio de sesión de la empresa, si lo tiene); la sesión se conserva.
- Mensajes sin leer en el botón y notificaciones de Windows de los mensajes nuevos (Configuración → Notificaciones, o pestaña Teams). Con «Cargar Teams al iniciar» se reciben sin abrirlo.
- Los enlaces de los chats se abren en el navegador predeterminado; los de correo, en *Correo nuevo*.
- Configuración → *Teams*: mostrar u ocultar el botón, cargar al iniciar, avisos, recargar y cerrar (libera memoria; la sesión se conserva).
- Llamadas y reuniones: cámara, micrófono y compartir pantalla los gestiona el visor (WebView2) como en el navegador; la primera vez pide permiso.

## Respondido y reenviado

Como en Outlook, los mensajes respondidos o reenviados muestran una flecha en la lista (responder, responder a todos o reenviar), y al abrirlos un aviso: «Respondió a este mensaje el …». Es la marca que guarda Exchange en el propio mensaje (propiedad *última acción*), así que también se ven los respondidos desde Outlook, OWA o el móvil. Al responder desde Globex MailC el original se marca al momento; los mensajes ya guardados en la caché se actualizan en la siguiente sincronización.

## Actualización automática

Al abrirse, la aplicación mira el instalador publicado en la carpeta de red (por defecto `Z:\TECNICO DPTO`, configurable en Configuración → Acerca de). Si su versión es distinta de la instalada, lo copia al equipo, lo instala sin preguntas y se vuelve a abrir sola. Si la carpeta no está disponible (sin red), arranca con normalidad.

- La versión se lee del propio instalador. Si en la carpeta hay varios, se usa el de versión más alta.
- `build-windows.ps1` sube la versión en cada compilación (2.0.1 → 2.0.2…). Con `-Publicar` copia además el instalador a la carpeta y retira los anteriores: los equipos se actualizan la próxima vez que abran la aplicación. `-MismaVersion` compila sin cambiarla.
- Si una instalación no llega a completarse, no se reintenta la misma versión hasta pasados 15 minutos.

## Respuestas automáticas a clientes (IA)

Configuración → **Respuestas automáticas**. Con la opción activada, cada correo nuevo de un cliente
que llega a la Bandeja de entrada se envía a Claude (`claude-opus-5-5`, API de Anthropic). Solo se
recibe una propuesta de respuesta cuando contestar es sencillo y seguro: un acuse de recibo, un
agradecimiento o un dato que figura en la «Información de la empresa». Las propuestas aparecen en
**Inicio → Respuestas propuestas**, con un contador. Para cada una se ve el correo original y el
motivo, y se puede **Enviar** (se manda como respuesta real, con la firma de la cuenta, y el correo
queda marcado como respondido), editarla antes o **Descartar**. **Nunca se envía nada sin
validación.**

- **Qué correos se analizan.** Solo los recibidos desde que se activa la opción. Se descartan los
  remitentes del propio dominio y los automáticos (no-reply, notificaciones…), igual que las
  convocatorias de reunión y los correos ya respondidos. Cada correo se analiza una sola vez y como
  mucho 15 por pasada. La lista se guarda en la tabla `autoreply` de la caché de la cuenta.
- **Clave y coste.** La clave de la API se guarda cifrada (`secrets/app.anthropic`). Cada correo
  analizado cuesta unos céntimos. Las instrucciones fijas van en el prompt del sistema con caché
  (`cache_control`).
- **Seguridad de la respuesta.** La respuesta del modelo se fuerza a un esquema JSON
  (`output_config.format`). Se comprueba `stop_reason` (`refusal` y `max_tokens`) y se activa
  `fallbacks: "default"` (cabecera `anthropic-beta: server-side-fallback-2026-07-01`): si los filtros
  de seguridad rechazan un análisis, la API lo repite con el modelo de respaldo.
- **Privacidad.** A Anthropic se envían el remitente, el asunto y el texto del correo, pero no los
  demás destinatarios.
