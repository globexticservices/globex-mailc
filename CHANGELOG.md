# Novedades de Globex MailC

También en la aplicación: **Ayuda → Novedades**, que se abre sola una vez después de cada actualización.
Se mantiene en sintonía con `ui/changelog.js`.

## 2.0.31 — 22/12/2026

- **Cuentas de Gmail**:
  - Pestaña «Gmail» en Agregar cuenta (cuenta IMAP con imap.gmail.com:993 y smtp.gmail.com:465 ya puestos) con la guía para crear la contraseña de aplicación.
  - Inicio de sesión con Google (OAuth 2.0 + PKCE con redirección a 127.0.0.1, `backends/google.rs`) y SASL XOAUTH2 en IMAP (`AUTHENTICATE XOAUTH2`) y SMTP (`AUTH XOAUTH2`). Las cuentas así llevan `auth_type = "google"` y guardan el token de actualización cifrado, sin contraseña.
  - Se activa con `registrar-google.ps1`: crea `src-tauri/google-oauth.txt` (fuera del repositorio) y el secreto de GitHub `MAILC_GOOGLE_OAUTH`; `build.rs` lo pasa al programa en la compilación. Sin él, la pestaña solo ofrece la contraseña de aplicación.
  - El bucle de redirección de `oauth.rs` pasa a `wait_code` y `pkce`, compartidos con Microsoft 365.
- **Vínculos al escribir** (deseo de los usuarios): `ui/links.js`. Autovínculo de http(s)://, www. y direcciones de correo al pulsar espacio, Intro o puntuación y al pegar (sin tocar lo que ya es vínculo); diálogo «Insertar / Modificar vínculo» (botón de la cinta, Ctrl+Alt+K y menú contextual, con «Abrir» y «Quitar vínculo»); Ctrl + clic abre el vínculo.

## 2.0.30 — 22/12/2026

- **Cuentas IMAP y POP3** (deseo de los usuarios):
  - Backends nuevos `backends/imap.rs` (async-imap), `backends/pop3.rs` (cliente propio) y `backends/smtp.rs` (cliente propio con STARTTLS/TLS y AUTH PLAIN o LOGIN), sobre `backends/net.rs` (rustls con ring; raíces del sistema más las de Mozilla; «Verificar el certificado SSL» desactivable).
  - MIME con mail-parser (lectura; las imágenes `cid:` se guardan como `data:` dentro del HTML) y mail-builder (envío; In-Reply-To/References en las respuestas, cita del original y adjuntos al reenviar).
  - IMAP: ids «UIDVALIDITY.UID.carpeta»; carpetas especiales por RFC 6154 o por nombre; MOVE o COPY+EXPUNGE; copia en Enviados por APPEND salvo en Gmail/Microsoft 365/Outlook.com; \Answered y $Forwarded. Dos conexiones (usuario y fondo) con NOOP y reconexión.
  - POP3: solo Bandeja de entrada; leído y marcado en `pop3.json` de la cuenta; la primera vez, el correo de hace más de una semana entra como leído; eliminar = DELE.
  - Sin reglas, calendario, contactos ni tareas (macro `internet_account!`). Probado de punta a punta contra GreenMail (`tests::greenmail_imap_pop3_smtp`, `--ignored`).
- **Envío programado** (deseo de los usuarios): `OutgoingMessage.send_at`. EWS y Graph ponen `PidTagDeferredSendTime` (0x3FEF) y el servidor lo retiene; en EWS las respuestas y reenvíos van por borrador + `UpdateItem` porque `ReplyToItem` no admite propiedades extendidas. IMAP/POP3: cola local `programados/` (`outbox.rs`) que se revisa cada 30 s; comandos `list_scheduled` y `cancel_scheduled`.
- **Ordenar buzones arrastrando** (deseo de los usuarios): cabeceras de cuenta arrastrables en el panel; comando `reorder_accounts`.
- **Enlaces en macOS y Linux** (fallo comunicado por un usuario): WebKit no ejecuta el manejador de clics de la página dentro del iframe aislado sin `allow-scripts`. El iframe lleva ahora `allow-popups`, todos los enlaces `target=_blank`, y la ventana principal se crea en código (`create_main_window`, `"create": false`) con `on_new_window`, que abre la URL en el navegador y deniega la ventana. Igual en las ventanas de redactar y de mensaje.

## 2.0.29 — 18/12/2026

- **Calendario** (`ui/calplus.js`):
  - Arrastrar para mover o estirar (rejilla de 15 min; Mes y «Todo el día»: por días). Comando `move_event`, que solo cambia Start/End/IsAllDayEvent (EWS `UpdateItem` con `SendMeetingInvitationsOrCancellations` según se confirme; Graph `PATCH`). Las reuniones de otro organizador no se mueven.
  - Crear arrastrando sobre un hueco, y menú contextual en huecos, días y citas.
  - Duplicar y «Responder a todos» (`open_compose` acepta `subject`).
- **Formulario de cita**:
  - «Repetir» al crear (`RecurrenceInput` → EWS `Recurrence` / Graph `patternedRecurrence`; diaria, laborable, semanal, mensual, anual; hasta fecha).
  - «Privado» (`Sensitivity` / `sensitivity`; `CalEvent.private`).
  - «Reunión de Teams» solo en Graph (`isOnlineMeeting` + `teamsForBusiness`).
  - «Ver disponibilidad»: comando `free_busy`, EWS `GetUserAvailability` en UTC y Graph `getSchedule`.
- **Vistas**: zoom de la escala de tiempo (`calHourPx`), horario laboral sombreado (`calWorkStart`/`calWorkEnd` en Configuración), número de semana ISO, ir a fecha y «Unirse» en la cita desde 15 min antes.
- **WhatsApp/Teams** (`webapps.rs`):
  - Menú propio al hacer clic derecho sobre un mensaje → `{ag}` por el título → evento `webapp-agenda` → `chatToAgenda`, que deduce la fecha y la hora del texto (`guessWhen`).
  - Pegar archivos: si el `paste` no trae archivos, Rust lee los archivos copiados (CF_HDROP en Windows; NSPasteboard vía JXA en macOS; wl-paste/xclip en Linux) y los entrega con un `paste` sintético (o un `drop` sobre `#main`); hasta 64 MB.
  - `disable_drag_drop_handler()` en las vistas, para que se puedan arrastrar archivos.
- **Redactar**: Tab en «Para» → Asunto; las etiquetas Para/CC/CCO salen del orden de tabulación.
- **Deseos en Mac/Linux**: búsqueda de «TECNICO DPTO» en `/Volumes`, `/mnt`, `/media` y gvfs; botón «Conectar a la carpeta de red» (`smb://globex.local/dfs/GLOBEX`, comandos `wish_connect`/`wish_needs_connect`); usuario y equipo con `USER` y hostname/`scutil`.

## 2.0.28 — 17/12/2026

- **«Ver cabecera» compacta**: tarjetas SPF/DKIM/DMARC en una línea (`<details>`, se despliegan con el porqué y las fuentes); motivos del spam, datos secundarios del mensaje y ruta plegados; acciones del spam en una fila. La parte de arriba (`.hd-info`) tiene su propio scroll y un máximo del 55 %; la cabecera completa ocupa el resto.
- **Ventana redimensionable** (`headersResizable`): `resize: both`, colocada en posición fija para que la esquina siga al ratón; guarda el tamaño en `localStorage.hdSize`. No en el móvil.
- **Corregido**: la «IP de origen» podía ser la hora de un `Received` (`10:23:45` casaba con el patrón IPv6). Ahora IPv6 solo con 8 grupos o `::`, IPv4 con octetos ≤ 255, y se busca en el «from» de cada `Received` sin la fecha (`receivedIp`).

## 2.0.27 — 17/12/2026

- **SPF, DKIM y DMARC comprobados por el programa** (`src-tauri/src/authcheck.rs`, comando `auth_check`, crate `mail-auth` con `rust-crypto` + `dns-hickory`, sin aws-lc). Motivo: Exchange Server con ESET Mail Security no deja `Authentication-Results`.
  - **SPF**: la IP de entrada sale de `IPC=` en `X-ESET-AS` o, si no, del primer `Received` con IP pública; con el HELO de ese salto y el `Return-Path`.
  - **DKIM**: con el MIME del mensaje (`Backend::mime`: EWS `IncludeMimeContent`, Graph `$value`). Si no verifica (Neutral o Fail), sale `unverifiable`, porque Exchange regenera el MIME. Clave ausente: `permerror`.
  - **DMARC**: tree walk de `_dmarc` y alineación; si falla solo por un DKIM no verificable y el SPF no está alineado, sale `unverifiable`.
  - DNS del sistema, o Cloudflare si no se puede leer su configuración. Caché en memoria por mensaje y límite de 25 s.
- `ui/common.js`:
  - `authCheck` lee también `X-MS-Exchange-Organization-SenderIdResult`;
  - `authMerge` da prioridad a la cabecera;
  - `authHtml` muestra el estado «Comprobando…», quién lo dice y la lista de fuentes;
  - `showHeaders` pinta al momento y completa al llegar `auth_check`.
- `ui/spam.js`:
  - `spamScore(list, auth)` usa el mismo resultado que las tarjetas;
  - nuevo veredicto de ESET (`X-EsetResult`, `X-ESET-Antispam`, `R=` de `X-ESET-AS`);
  - `spamPanelUpdate` actualiza la nota sin pisar la acción si el usuario ya la eligió.
- Ajuste `authLocal` (localStorage) en Configuración → Ventanas y lectura.
- «Acerca de» (rueda dentada): botón «Buscar actualizaciones» (`checkForUpdates(true)`) y aviso de la versión publicada (`gh_check_update`).

## 2.0.26 — 17/12/2026

- **SPF, DKIM y DMARC** en «Ver cabecera»: `authCheck` / `authHtml` en `ui/common.js`. Lee `Authentication-Results`, luego `ARC-Authentication-Results` y, para SPF, `Received-SPF`. Tarjetas Cumple / No cumple / Dudoso / Sin dato con dominio (`smtp.mailfrom`, `header.d`, `header.from`) y explicación. Sustituye a las etiquetas en bruto.
- **Botón «Buscar en el servidor»** (`#searchServer`) a la izquierda del ámbito: `runSearch(true)` → `search_server`. Solo en Correo; en pantallas estrechas y en el móvil, solo el icono.
- **Arch / CachyOS**: paquete `Globex.MailC_arch.pkg.tar.zst` (`packaging/arch/PKGBUILD`), compilado en un contenedor `archlinux` con `MAILC_PAQUETE=arch` y probado en otro limpio (pacman instala las dependencias; la app arranca en Xvfb). Esa compilación no usa el actualizador de Tauri: avisa con enlace de descarga (`GhInfo.download`, `manual_download()` en `updater.rs`, compartido con Android).
- Linux: `WEBKIT_DISABLE_DMABUF_RENDERER=1` si el usuario no lo ha puesto (ventana en blanco con NVIDIA / Wayland).
- **Microsoft 365 sin registro por cuenta**: `oauth::builtin_client_id()` lee `src-tauri/microsoft365-client-id.txt` (lo escribe una vez `registrar-microsoft365.ps1`, con una cuenta de administrador). Si la cuenta no tiene Id. propio se usa ese; en «Agregar cuenta» el Id. pasa a «Opciones avanzadas» (`graph_builtin_client`). Mientras el archivo esté vacío, todo sigue como antes.

## 2.0.25 — 17/12/2026

- **Android**: APK firmado `Globex.MailC_android.apk` (arm64 y x86_64) en cada versión de GitHub.
  - El arranque pasa a `src-tauri/src/lib.rs` (`run()`, `mobile_entry_point`); `main.rs` solo lo llama. `[lib] globex_mailc_lib` (cdylib + rlib).
  - Solo en el ordenador: instancia única, posición de ventanas, actualizador de Tauri, ventanas nuevas (`new_window`), WhatsApp/Teams incrustados, elegir carpeta. En Android la clave de cifrado va al archivo de la carpeta privada de la app (sin `keyring`) y reqwest usa los certificados raíz incluidos (`rustls-tls-webpki-roots`).
  - Actualización en Android: `gh_check_update` lee `latest.json` y `gh_apply_update` abre la descarga del APK (nombre fijo, `releases/latest/download/Globex.MailC_android.apk`).
  - Interfaz: `ui/mobile.js` y la sección Android de `styles.css`. Por debajo de 700 px de ancho, una columna (panel de carpetas deslizante, correo a pantalla completa, módulos abajo); por encima (plegable abierto), lista y correo lado a lado. Se recalcula al plegar o desplegar. «Atrás» de Android con `pushState`/`popstate`. Redactar y ver mensaje se abren en la misma ventana (`invoke` en `common.js`, `closeWindow()`).
  - CI: trabajo `android` (`cargo tauri android init/build`, `zipalign` + `apksigner` con la clave de `%USERPROFILE%\.tauri\globex-mailc-android.jks`, secretos `ANDROID_KEYSTORE_B64` y `ANDROID_KEYSTORE_PASSWORD`) y `android-test` (emulador con perfil de móvil y de plegable, capturas como artefactos).
- **Menciones** (`ui/mention.js`): @ y el nombre en el texto; la mención se resalta y se añade a «Para».
- **Crear cita / tarea desde un correo** (`ui/agenda.js`): botón en Inicio y en el menú contextual; `editEvent` acepta asunto, texto y cuenta por defecto.
- `build-windows.ps1`: las pruebas se compilan en release (`cargo test --release`), para no llenar el disco con `target\debug`.
- Deseos de los usuarios atendidos: GitHub #1 (menciones) y #2 (cita o tarea desde un correo).

## 2.0.23 — 17/12/2026

- **GitHub**: el proyecto está en https://github.com/globexticservices/globex-mailc (público).
  - `.github/workflows/build.yml` (tauri-action): al subir una etiqueta `v*`, compila Windows (NSIS y MSI), macOS universal (DMG) y Linux (AppImage, deb y rpm) y publica la versión en Releases con `latest.json`.
  - `build-windows.ps1 -Publicar` publica en Z: y además confirma, etiqueta `v<versión>` y sube a GitHub. Ya no publica (ni borra los instaladores anteriores) si la compilación falla.
- **Actualización desde GitHub** con `tauri-plugin-updater`: versiones firmadas (clave privada fuera del repositorio, en `%USERPROFILE%\.tauri\globex-mailc.key` y en el secreto `TAURI_SIGNING_PRIVATE_KEY`). Al arrancar se mira primero GitHub (`gh_check_update` / `gh_apply_update`); si no responde, la carpeta de red como antes.

## 2.0.22 — 16/12/2026

- **Eugenviar**: botón junto a «Enviar» en la ventana de redacción. Añade un chiste de Eugenio al azar al final del texto (antes de la firma) y envía. El editor no se toca: si el envío falla, el mensaje queda como estaba.
  - 40 chistes clásicos de su repertorio, contados a su estilo y aptos para el correo de trabajo, en `ui/eugenio.js` (sin conexión).
  - Se oculta en Configuración → Escritura (`localStorage['eugenviar'] = '0'`).
- **SpamCleaner aprende** (filtro bayesiano local, `spamclean.rs`).
  - Eliminar o mover a No deseado desde SpamCleaner = spam; botón nuevo «No es spam» = bueno; los mensajes respondidos o reenviados se aprenden solos como buenos (hasta 400 por análisis).
  - Rasgos: palabras del asunto y del texto, remitente, dominio, webs de los enlaces y tipos de adjunto. Tablas `spam_tok` y `spam_lbl` en la caché de la cuenta.
  - Puntúa: remitente ya marcado como spam (+25) o como bueno (−25); parecido al spam marcado (+10 a +40) o al correo bueno (−10 a −40), con al menos 5 mensajes de cada lado; mensaje marcado «No es spam» → 0.
  - «Olvidar lo aprendido» en la ventana de SpamCleaner. Comandos `spam_learn` y `spam_forget`.

## 2.0.21 — 16/12/2026

- **Lista de deseos**, en la rueda dentada y en Ayuda.
  - Mejora, idea o fallo en texto libre. Cada deseo se guarda como un `.txt` en `\\globex.local\dfs\GLOBEX\TECNICO DPTO\deseosmailc`, con Z: de reserva.
  - El nombre del fichero lleva fecha, hora, equipo, usuario de Windows y un identificador. Dentro va la fecha, el usuario, el equipo, la versión, el tipo y el texto.
  - Sin red, el deseo queda en `deseos.json` del equipo y se envía solo: al arrancar, cada 30 minutos o con «Enviar los pendientes».
  - «Mis deseos» muestra los propios y su estado. `src-tauri/src/wishes.rs`, `ui/wishes.js`.
- **Reglas mucho más rápidas** (`rules.rs`). Afecta a «Ejecutar ahora», a remitentes no deseados y al PubliDetector.
  - El correo de la caché se procesa primero, al instante.
  - El correo antiguo del servidor ya no se recorre entero: el servidor filtra él mismo con una restricción de FindItem por remitente (dirección, SMTP, nombre y «en nombre de»), «el remitente contiene», asunto, adjuntos y fecha. En Microsoft 365 se usa `$filter` por remitente.
  - Si la regla no se puede filtrar en el servidor (solo cuerpo o destinatarios), o el servidor rechaza el filtro, se recorre la carpeta como antes, pero en páginas de 500 y aplicando cada página según se encuentra.
  - Se actúa en tandas de 200.
  - La revisión final de las carpetas solo se hace si no hay avisos en tiempo real.
- **Actualizaciones por la ruta de red completa.** La carpeta predeterminada pasa a ser `\\globex.local\dfs\GLOBEX\TECNICO DPTO`. Si está configurada con Z:, se prueba primero la misma carpeta por la ruta completa y luego Z:. Así se actualizan los equipos sin la unidad Z: conectada.

## 2.0.20 — 16/12/2026

- **Remitente no deseado: el correo se va al momento.** Con el botón derecho → «Agregar remitente a remitentes no deseados», el correo (y los seleccionados) pasa a Correo no deseado en el momento. Antes se esperaba a guardar la regla del servidor y a repasar toda la Bandeja de entrada, incluido el correo antiguo del servidor. Esa parte sigue haciéndose, pero detrás. Lo mismo con «Moverlo a Correo no deseado» del panel de spam.
- **Crear regla desde un correo la aplica al momento.** El correo desde el que se crea la regla, y los seleccionados que la cumplan, reciben sus acciones nada más guardarla: mover a la carpeta, marcar como leído o eliminar. Después se ejecuta en el resto de la carpeta si está marcado «Ejecutar esta regla ahora». Con varios correos seleccionados, la regla incluye a todos sus remitentes. Nuevo comando `rule_apply_ids`.
- **Juego escondido en Ayuda → Acerca de** (5 pulsaciones en el icono, o escribir «globex» con la ventana abierta): «Defensa hexagonal».
  - Mata-marcianos retro con los colores del logo de Globex: oleadas de hexágonos facetados, escudos con las letras G L O B E X que se rompen y el racimo de hexágonos del logo como premio.
  - Vidas, vida extra, récord guardado y sonido sintetizado (M para silenciarlo). `ui/game.js`.

## 2.0.19 — 16/12/2026

- **Conversaciones habituales** (barra de la izquierda, Ctrl+8).
  - Detecta solas las personas con las que más se escribe: al menos dos correos en cada sentido en los últimos meses, con algo de movimiento reciente.
  - Para cada persona: sus conversaciones agrupadas por asunto, con su estado, y sus últimos correos.
  - Avisos de color. Rojo (y número en la barra): su último correo lleva más de un día sin contestar; no cuenta si usted solo iba en copia ni si ya respondió desde Outlook o el móvil. Azul: correo suyo reciente sin contestar. Ámbar: usted espera su respuesta.
  - Resumen opcional con Claude de lo hablado y lo pendiente por cada parte. Si el último correo no necesita respuesta, se quita el aviso rojo. Solo se resume de nuevo cuando hay correo nuevo.
  - Configuración: agregar, quitar e ignorar personas; cuántas se detectan; cuándo avisar; en qué cuentas se busca. Se calcula en el equipo.
- **Autoagendar.**
  - Si un cliente pide cita o pregunta cuándo se puede hacer algo, se prepara una respuesta con fechas libres del calendario. Se respeta el horario configurado: días, franjas, duración, número de fechas, antelación, horizonte y margen con otras citas.
  - También se respetan las preferencias del cliente, como «la semana que viene» o «por las tardes».
  - Las fechas se calculan al revisar la propuesta en Respuestas propuestas, y ahí se pueden marcar o desmarcar. A la IA no se le envía el calendario.
  - Botón «Proponer fechas» al escribir cualquier correo.
- **Imágenes redimensionables** en el editor:
  - tiradores en las esquinas, manteniendo la proporción;
  - menú del botón derecho: 25/50/75 %, original o ajustar al ancho;
  - las imágenes pegadas muy grandes se ajustan solas al ancho del mensaje.
- **Corregido:** en la 2.0.18 la Configuración no se abría. Un comentario se había tragado una línea de `settings.js`. `build-windows.ps1` ahora comprueba la sintaxis de toda la interfaz (`check-ui.ps1`) antes de compilar.
- **Corregido:** el indicador de sincronización se quedaba girando con Enviados y otras carpetas.
  - Al llegar un aviso, al enviar, mover o borrar, ahora siempre se da por terminado.
  - Con los avisos en tiempo real, abrir una carpeta, enviar, mover o borrar ya no provoca revisiones de carpetas enteras.
  - La revisión completa de seguridad de cada carpeta pasa de cada hora a cada 12 horas.
- La columna de secciones de la Ayuda tiene barra de desplazamiento.

## 2.0.18 — 15/12/2026

- **Correo al instante (Exchange de la empresa).** La aplicación se suscribe a los avisos de Exchange y mantiene abierta una conexión por la que el servidor avisa en el momento de cada cambio: correo nuevo, leído, movido o borrado, también desde Outlook o el móvil.
  - Solo se actualiza la carpeta afectada.
  - Con los avisos activos ya no se pregunta al servidor cada minuto. Quedan unas pocas peticiones cada 10 minutos para renovar la conexión, y una revisión de seguridad cada 30 minutos que solo repasa las carpetas que han cambiado.
  - Si los avisos no están disponibles (Microsoft 365, corte de red o servidor anterior a Exchange 2010 SP1), se revisa como antes: lo reciente cada minuto y todo cada 10 minutos. Los avisos se reintentan con esperas crecientes, hasta 15 minutos.
- **Ayuda.** Ventana con lo que hace cada función, por secciones y con buscador. Se abre desde Ayuda → Ayuda, la rueda dentada o F1.
- **Rueda dentada.** Arriba a la derecha y en la barra de la izquierda. Incluye:
  - «Buscar actualizaciones e instalar»;
  - la ayuda;
  - las novedades.
  - También en Ayuda → Buscar actualizaciones.
## 2.0.17 — 15/12/2026

- **GIF favoritos y recientes.** En la ventana de GIF:
  - la estrella de cada GIF lo guarda en la pestaña «Favoritos», y otra pulsación lo quita;
  - la pestaña «Recientes» muestra los últimos 40 GIF insertados.
- **Corrector ortográfico al escribir.** Las palabras mal escritas se subrayan en rojo. Con el botón derecho sobre una:
  - sugerencias para cambiarla;
  - «Ignorar todo»;
  - «Agregar al diccionario».
  - Usa el corrector de Windows en español, y el texto no sale del equipo. No revisa siglas, direcciones, enlaces ni la firma.
- **Emoticonos a emojis.** Al escribir un emoticono y pulsar espacio o Intro, se cambia por su emoji: :) 🙂, ;) 😉, :D 😃, :( 🙁, :P 😛, :O 😮, :* 😘, <3 ❤️, (y) 👍, xD 😆… Ctrl+Z lo deshace.
- **Configuración → Escritura.** Activa o desactiva el corrector y los emoticonos. También desde el botón derecho en el texto.
## 2.0.16 — 15/12/2026

- **SpamCleaner** (Inicio → SpamCleaner). Analiza la carpeta seleccionada y ordena sus mensajes de más a menos probable spam.
  - Puntuación de 0 a 100 con colores: muy probable (70 o más, rojo), probable (50, naranja), sospechoso (30, amarillo).
  - Cada mensaje muestra los motivos: remitente que imita una marca o muestra otra dirección, enlaces engañosos o a direcciones IP, adjuntos peligrosos, palabras de fraude o publicidad, dominios raros… Resta puntos lo que da confianza: su dominio, sus contactos, remitentes a los que ha escrito, mensajes respondidos o marcados.
  - Se marcan los mensajes (o «Marcar muy probables») y se eliminan con un botón, a Elementos eliminados. También se pueden mover a Correo no deseado.
  - Analiza el correo guardado en este equipo; no se envía nada a ningún servicio.
- **Responder y Responder a todos: direcciones «no válidas».** Arreglado:
  - los nombres con coma («Apellido, Nombre <dirección>») ya no se parten en dos;
  - las direcciones internas de Exchange («/O=…/CN=…») se cambian por la dirección de correo de la persona, buscándola en el directorio del servidor.

## 2.0.15 — 15/12/2026

- **GIF animados en el correo.** Al escribir un correo, botón derecho en el texto → «Insertar GIF animado…», o el botón «GIF» de la cinta.
  - Busca en GIPHY; sin escribir nada, muestra los más populares del momento.
  - Al pulsar un GIF, se inserta donde estaba el cursor.
  - Necesita una clave gratuita de GIPHY, que se pone en Configuración → GIF animados o la primera vez que se usa. Se guarda cifrada.
  - A GIPHY solo se le envía el texto que se busca.
  - El menú del botón derecho incluye también Cortar, Copiar, Pegar, Pegar solo el texto y Seleccionar todo. El menú de Windows, con el corrector ortográfico, sigue disponible con Ctrl + clic derecho.
- **Imágenes incrustadas.** Los GIF y las imágenes pegadas en el cuerpo se envían como imágenes incrustadas del mensaje (cid:), que se ven en Outlook, Gmail y el móvil. Antes iban como data:, que muchos programas bloquean.

## 2.0.14 — 15/12/2026

- **Crear carpetas y subcarpetas.** Se crean en el servidor, así que aparecen también en Outlook, Outlook en la Web y el móvil. Se pueden crear desde:
  - botón derecho en una carpeta → «Nueva subcarpeta…»;
  - botón derecho en la cuenta o el buzón → «Nueva carpeta…»;
  - la ventana «Mover elementos», que crea la carpeta y mueve allí los mensajes.
- **Carpetas desde las reglas.**
  - Al crear o modificar una regla, «Nueva carpeta…» junto a la carpeta de destino la crea y la deja elegida.
  - En el administrador de reglas, el botón «Nueva carpeta…».
- **Exportar reglas.** Nueva sección en Configuración que guarda una copia de las reglas de todas las cuentas y buzones, incluida la lista de remitentes no deseados, en Globex MailC - reglas.json.
  - Se guarda sola en la carpeta del programa cada vez que se crea, modifica, activa, desactiva o elimina una regla.
  - Si una cuenta no responde al exportar, se conservan sus reglas de la copia anterior.
  - Se puede exportar a mano a otra carpeta, y mostrar el archivo en el Explorador.

## 2.0.13 — 15/12/2026

- **Icono de Configuración.** Ahora es un engranaje; antes se confundía con el sol del panel «Hoy».

## 2.0.12 — 15/12/2026

- **IP de origen en «Ver cabecera».** Aparece arriba y resaltada.
  - La IP del servidor que entregó el correo, tomada de lo que registró Exchange o Microsoft 365 (Authentication-Results, Received-SPF) o, si no consta, del primer salto con IP pública.
  - Si el mensaje la trae (X-Originating-IP, típico de los webmails), también la IP del equipo desde el que se escribió.
  - Pulsando la IP se copia, y en la ruta del mensaje se resalta el salto correspondiente.

## 2.0.11 — 15/12/2026

- **Sincronización mucho más ligera.**
  - Cada minuto, y al abrir una carpeta, solo se revisa el correo recibido en los últimos 3 días. En buzones grandes se pasa de decenas de peticiones a una o dos.
  - Cada 10 minutos se comprueba que la caché cuadra con los contadores del servidor (total y no leídos). Solo se repasa la carpeta entera si no cuadra, es decir, si se ha borrado, leído o movido correo antiguo, o una vez por hora.
  - «Enviar y recibir» (F9) y el arranque siguen revisándolo todo.
- **Sin reinicios.** El límite de seguridad de una sincronización pasa de 15 a 90 minutos: la primera descarga de un buzón grande ya no se corta para volver a empezar una y otra vez.
- **Más buzones a la vez.** El trabajo de fondo atiende hasta cuatro peticiones simultáneas (antes dos), para que un buzón grande no retrase a los demás.
- **Respondidos.** La revisión inicial del icono de respondido se limita a los 500 correos más recientes de cada Bandeja de entrada (antes, la bandeja entera).

## 2.0.10 — 15/12/2026

- **Lista de mensajes.** El icono de respondido o reenviado aparece en la lista sin tener que abrir el correo.
  - Ya no se pierde al sincronizar.
  - Si el servidor no lo informa al listar, se pide aparte para los mensajes que cambian, también cuando se responde desde Outlook o el móvil.
  - Una vez, se pide para todo lo que ya había en la Bandeja de entrada.
  - Se tiene en cuenta también el icono que guarda Outlook (`PR_ICON_INDEX`).
- **Novedades.** Ventana con los cambios de cada versión, en Ayuda → Novedades y también en Configuración → Acerca de.

## 2.0.9 — 15/12/2026

- **Notificaciones por cuenta.** En Configuración → Notificaciones:
  - Una casilla para cada cuenta y cada buzón.
  - Una casilla aparte que activa o desactiva a la vez los avisos de todos los buzones compartidos y delegados.
- **Sincronización más rápida.** Cada cuenta usa dos conexiones con Exchange, una para el trabajo de fondo y otra para lo que pide el usuario. Abrir, enviar o ver la cabecera de un correo ya no espera a que termine la sincronización.
- **Sin atascos.**
  - Cada cuenta se sincroniza por su lado, en lugar de una detrás de otra.
  - Las peticiones tienen tiempo máximo: 20 s para conectar y 2 min por petición.
  - Una sincronización que pasa de 15 min se abandona y se reintenta al minuto.
- **Menos trabajo.**
  - La sincronización automática se salta las carpetas cuyos contadores no han cambiado. Todas se revisan al menos una vez por hora, y «Enviar y recibir» (F9) lo revisa todo.
  - Guardar el correo descargado (base de datos e índice de búsqueda) se hace fuera de los hilos de la interfaz.

## 2.0.8 — 15/12/2026

- **Puntuación de spam.** Botón derecho → «Ver cabecera y puntuación de spam» muestra una nota de 0 a 10 con sus motivos:
  - el filtro de Exchange o Microsoft 365 (SCL, BCL) y SpamAssassin;
  - SPF, DKIM y DMARC;
  - un remitente que imita otra dirección;
  - respuestas que irían a otro dominio;
  - un asunto típico de fraude.
- **Qué hacer con el correo.** En la misma ventana, con la recomendación ya marcada:
  - dejarlo, moverlo a Correo no deseado o eliminarlo;
  - agregar el remitente o su dominio a remitentes no deseados.
- **Remitentes no deseados.** Nueva sección en Configuración con la lista de direcciones y dominios cuyo correo va directamente a Correo no deseado.
  - Es una regla del servidor, «Remitentes no deseados», así que funciona con la aplicación cerrada y también en Outlook y el móvil.
  - También se pueden agregar desde el botón derecho de la lista.
  - Al agregar un remitente, lo que ya hay suyo en la Bandeja de entrada se mueve a Correo no deseado.
