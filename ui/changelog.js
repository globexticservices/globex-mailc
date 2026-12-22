// Novedades de cada versión (Ayuda → Novedades). Se muestran solas una vez tras cada actualización.
// Mantener en sintonía con CHANGELOG.md.

const CHANGELOG = [
  {
    version: '2.0.31', date: '22/12/2026',
    items: [
      ['Cuentas de Gmail', 'Agregar cuenta → pestaña «Gmail»: basta con la dirección. Los servidores van ya puestos y una guía paso a paso explica cómo crear la contraseña de aplicación de Google (la contraseña normal no sirve). Cuando el inicio de sesión con Google esté activado, se entrará directamente con la cuenta de Google en el navegador, sin contraseña de aplicación.'],
      ['Vínculos al escribir', 'Las direcciones web (https://…, www.…) y de correo que se escriben o se pegan en un mensaje se convierten solas en vínculos. Botón «Vínculo» en la cinta, Ctrl+Alt+K o botón derecho → «Insertar vínculo…» para poner un vínculo a mano sobre un texto, cambiarlo o quitarlo. Ctrl + clic abre el vínculo en el navegador.'],
    ],
  },
  {
    version: '2.0.30', date: '22/12/2026',
    items: [
      ['Cuentas IMAP y POP3', 'Gmail, Outlook.com, Yahoo, iCloud o el correo de cualquier proveedor: Agregar cuenta → «IMAP / POP3». Con los proveedores conocidos los servidores se rellenan solos. IMAP sincroniza carpetas, leídos y marcas con el servidor; POP3 trae solo la Bandeja de entrada y guarda en el equipo lo leído y lo marcado. El correo se envía por SMTP. Estas cuentas no tienen calendario, contactos, tareas ni reglas en el servidor. Para Gmail, iCloud o Yahoo hace falta una contraseña de aplicación.'],
      ['Programar el envío', 'Botón «Programar envío» al escribir un correo: elija «Mañana a las 8:00», «El lunes a las 8:00» o cualquier día y hora. En Exchange y Microsoft 365 el servidor guarda el mensaje en la Bandeja de salida y lo envía a su hora aunque Globex MailC esté cerrado. En IMAP y POP3 lo envía el programa, y se puede cancelar con el botón derecho en la cuenta → «Envíos programados».'],
      ['Ordenar los buzones arrastrando', 'Arrastre el nombre de una cuenta o de un buzón compartido en el panel de carpetas para ponerlo más arriba o más abajo. El orden se recuerda.'],
      ['Enlaces en el Mac', 'En macOS los enlaces del cuerpo de los correos no hacían nada al pulsarlos. Ahora se abren en el navegador, igual que en Windows. También en Linux.'],
    ],
  },
  {
    version: '2.0.29', date: '18/12/2026',
    items: [
      ['Mover citas arrastrando', 'En el calendario, arrastre una cita a otra hora u otro día, o estírela por su borde de abajo para cambiar la duración. En la vista Mes se arrastra a otro día. Si es una reunión con invitados, pregunta antes de enviarles la nueva hora.'],
      ['Botón derecho en el calendario', 'Sobre un hueco o un día: evento nuevo a esa hora, de todo el día o reunión de Teams. Sobre una cita: abrir, editar, duplicar, unirse, responder a todos con un correo, aceptar o rechazar y eliminar. También se crea una cita arrastrando sobre un hueco libre.'],
      ['Calendario más completo', 'Citas que se repiten (cada día, día laborable, semana, mes o año), citas privadas, reuniones de Teams en cuentas de Microsoft 365 y «Ver disponibilidad», con las horas ocupadas de cada invitado y «Siguiente hueco libre». Además: zoom de la escala de tiempo (− y +), número de semana, ir a cualquier fecha pulsando el título, horario laboral sombreado (Configuración → Ventanas y lectura) y botón «Unirse» en la propia cita.'],
      ['Cita o tarea desde WhatsApp y Teams', 'Botón derecho sobre un mensaje de una conversación → «Crear cita en el calendario» o «Crear tarea». Si el mensaje dice un día o una hora («el jueves a las 5», «mañana a las 10»), ya va puesta.'],
      ['Pegar archivos en WhatsApp y Teams', 'Un PDF, un Word o varias fotos copiados en el Explorador con Ctrl+C se pegan en la conversación con Ctrl+V, y también se pueden arrastrar.'],
      ['Tab al Asunto', 'Al escribir un correo, Tab en «Para» salta directamente al Asunto. Mayús+Tab vuelve.'],
      ['Lista de deseos en el Mac', 'Encuentra la carpeta de red si está conectada en el Finder y, si no, ofrece «Conectar a la carpeta de red». Los deseos llevan también el usuario y el equipo del Mac.'],
    ],
  },
  {
    version: '2.0.28', date: '17/12/2026',
    items: [
      ['«Ver cabecera» más compacta', 'Arriba queda lo esencial: la IP de origen, la nota de spam, el remitente, el asunto, la fecha y SPF, DKIM y DMARC en una sola línea. Los motivos de la nota, el resto de datos del mensaje, la ruta y el detalle de cada comprobación se despliegan con un clic. La cabecera completa aprovecha el resto de la ventana.'],
      ['Ventana de cabecera redimensionable', 'Arrastre la esquina inferior derecha para hacerla más grande o más pequeña; la cabecera completa crece con ella. Recuerda el último tamaño.'],
      ['Corregida la IP de origen', 'En algunos correos aparecía la hora de envío (por ejemplo 10:23:45) en lugar de la IP: el programa la tomaba por una dirección IPv6. Ahora solo reconoce direcciones IP reales y no mira la fecha de cada salto.'],
    ],
  },
  {
    version: '2.0.27', date: '17/12/2026',
    items: [
      ['SPF, DKIM y DMARC de verdad en «Ver cabecera»', 'Con Exchange Server y ESET Mail Security la cabecera no trae el resultado, y las tarjetas salían «Sin dato». Ahora Globex MailC lo comprueba: consulta en el DNS el registro SPF, la clave DKIM y la política DMARC del remitente, con la IP que anota ESET, y verifica la firma con el mensaje original. Cada tarjeta dice de dónde sale («Según el servidor» o «Comprobado por Globex MailC») y lista sus fuentes. Si la firma DKIM no cuadra porque Exchange reescribió el mensaje al guardarlo, sale «No verificable» y no penaliza.'],
      ['Cuentan en la puntuación de spam', 'SPF, DKIM y DMARC suman si fallan y restan si son correctos, igual que en las tarjetas. También cuenta el veredicto de ESET Mail Security: si lo marca como spam o detecta una amenaza, la nota sube mucho.'],
      ['Se puede desactivar', 'Configuración → Ventanas y lectura → «Comprobar SPF, DKIM y DMARC desde el equipo». Desactivado, solo se usa lo que diga la cabecera.'],
      ['Actualizar desde «Acerca de»', 'La ventana Acerca de (rueda dentada → Acerca de Globex MailC) dice si hay una versión nueva y tiene el botón «Buscar actualizaciones» para instalarla en el momento.'],
    ],
  },
  {
    version: '2.0.26', date: '17/12/2026',
    items: [
      ['SPF, DKIM y DMARC en «Ver cabecera»', 'Arriba aparecen tres tarjetas: SPF, DKIM y DMARC, cada una con ✓ Cumple, ✗ No cumple, ? Dudoso o «Sin dato», el dominio comprobado y qué significa. Es lo que comprobó el servidor al recibir el correo (Authentication-Results, ARC y Received-SPF); se ve aunque no haya datos.'],
      ['Botón «Buscar en el servidor»', 'A la izquierda de «Carpeta actual / Todo el buzón». La búsqueda normal mira solo el correo guardado en el equipo; este botón busca lo escrito directamente en Exchange, en la carpeta o en todo el buzón.'],
      ['Arch Linux y CachyOS', 'Nuevo paquete para pacman en cada versión de GitHub (Globex.MailC_arch.pkg.tar.zst): sudo pacman -U Globex.MailC_arch.pkg.tar.zst. Avisa cuando hay versión nueva. En Linux se evita la ventana en blanco de algunas tarjetas NVIDIA y Wayland.'],
      ['Microsoft 365 sin registrar nada', 'Preparado para que las cuentas de Exchange Online se conecten solo con el correo, cuando Globex MailC tenga su registro en Microsoft: el Id. de aplicación pasa a «Opciones avanzadas».'],
    ],
  },
  {
    version: '2.0.25', date: '17/12/2026',
    items: [
      ['Globex MailC para Android', 'Ya hay versión para móviles Android, que se descarga de la página de versiones de GitHub (Globex.MailC_android.apk). En un móvil normal y en la pantalla exterior de un plegable se ve en una columna: carpetas en un panel lateral, la lista de correos y el correo a pantalla completa con «atrás». En la pantalla interior de un plegable abierto, la lista y el correo van lado a lado. Al plegar o desplegar se recoloca sin perder lo que esté haciendo. Avisa cuando hay versión nueva.'],
      ['Menciones con @', 'Al escribir un correo, ponga @ y unas letras del nombre: aparece una lista de contactos. El elegido queda resaltado en el texto y, si no estaba, se añade a «Para».'],
      ['Crear cita o tarea desde un correo', 'Botón «Crear cita / tarea» en Inicio (y con el botón derecho sobre el correo): crea una cita en el calendario el día y a la hora que elija, o una tarea con fecha de vencimiento, con el asunto, el remitente y el texto del correo ya puestos.'],
    ],
  },
  {
    version: '2.0.23', date: '17/12/2026',
    items: [
      ['Actualizaciones desde GitHub', 'Globex MailC se publica ahora también en GitHub, y al abrirse busca allí si hay una versión nueva. Cada versión va firmada por el proyecto y solo se instala si la firma es correcta. Sin Internet, se sigue actualizando desde la carpeta de red.'],
      ['Windows, macOS y Linux', 'En la página de descargas de GitHub (Configuración → Acerca de → «Ver las versiones publicadas») están los instaladores para Windows, macOS (Apple Silicon e Intel) y Linux.'],
    ],
  },
  {
    version: '2.0.22', date: '16/12/2026',
    items: [
      ['Eugenviar', 'En la ventana de mensaje nuevo, junto a «Enviar», el botón «Eugenviar» añade al final de su texto (antes de la firma) un chiste de Eugenio al azar y envía el mensaje. ¿Saben aquel que diu…? Los chistes van dentro de la aplicación, así que funciona sin conexión. Se puede ocultar en Configuración → Escritura.'],
      ['SpamCleaner aprende de usted', 'Lo que elimine o mueva a No deseado desde SpamCleaner cuenta como spam, y con el nuevo botón «No es spam» le enseña qué correo es bueno (también aprende solo de los mensajes que ha respondido). Con eso sube o baja la nota de los mensajes parecidos y de los mismos remitentes. Todo se calcula y se guarda en este equipo; se puede olvidar lo aprendido desde la propia ventana.'],
    ],
  },
  {
    version: '2.0.21', date: '16/12/2026',
    items: [
      ['Lista de deseos', 'En la rueda dentada (y en Ayuda): escriba qué le gustaría que tuviera Globex MailC, una idea o un fallo, y llega al departamento técnico. Si no hay red, se guarda y se envía solo más tarde.'],
      ['Reglas mucho más rápidas', 'Al ejecutar una regla, el servidor busca él mismo los correos que la cumplen (por remitente, asunto o adjuntos) en vez de revisarlos todos uno a uno, y se van moviendo por tandas según se encuentran. El correo del equipo se mueve al instante. También más rápido al agregar remitentes no deseados.'],
      ['Actualizaciones sin la unidad Z:', 'Las actualizaciones se buscan por la ruta de red completa además de por Z:, así que también se actualizan los equipos que no tienen la unidad Z: conectada.'],
    ],
  },
  {
    version: '2.0.20', date: '16/12/2026',
    items: [
      ['Remitente no deseado: el correo se va al momento', 'Con el botón derecho → «Agregar remitente a remitentes no deseados», el correo (y los que tenga seleccionados) pasa en el momento a Correo no deseado. La regla del servidor y el repaso del resto de la Bandeja de entrada se hacen después, sin esperar.'],
      ['Crear regla: se aplica al momento al correo', 'Al crear una regla con el botón derecho sobre un correo, ese correo (y los seleccionados que la cumplan) se mueve en el momento a la carpeta de la regla, o se marca como leído o se elimina, según la regla. Con varios correos seleccionados, la regla incluye a todos sus remitentes.'],
      ['Una sorpresa', 'Hay algo escondido en Ayuda → Acerca de…'],
    ],
  },
  {
    version: '2.0.19', date: '16/12/2026',
    items: [
      ['Conversaciones habituales', 'Nuevo botón de personas en la barra de la izquierda (Ctrl+8): las personas con las que más se escribe, detectadas solas, con sus conversaciones recientes y, en rojo, lo que se le ha quedado sin contestar (también con un número en la barra). Con la IA, un resumen de lo hablado y de lo que queda pendiente por cada parte. Se pueden agregar, quitar e ignorar personas en Configuración → Conversaciones habituales.'],
      ['Autoagendar', 'Cuando un cliente pregunta cuándo se puede hacer algo o cuándo puede ir usted, se prepara una respuesta con fechas libres de su calendario, siempre dentro del horario que configure (Configuración → Autoagendar). Se revisa en Respuestas propuestas, donde puede cambiar las fechas. Al escribir un correo, el botón «Proponer fechas» las inserta a mano.'],
      ['Tamaño de las imágenes', 'Las imágenes del correo que escribe (pegadas o arrastradas) se pueden redimensionar arrastrando sus esquinas, o con el botón derecho: 25 %, 50 %, 75 %, original o ajustar al ancho. Las muy grandes se ajustan solas al pegarlas.'],
      ['Corregido: Configuración no se abría', 'En la 2.0.18, Configuración no se abría. Ya funciona, y cada versión se comprueba antes de publicarse para que no vuelva a pasar.'],
      ['Corregido: Enviados y otras carpetas', 'Al enviar, mover o borrar, o al llegar cambios a Enviados y otras carpetas, el indicador de sincronización se quedaba girando mucho tiempo. Ahora todas las carpetas se actualizan al instante como la Bandeja de entrada, sin revisarlas enteras.'],
      ['Ayuda', 'El índice de la ayuda tiene barra de desplazamiento: se ven todas las secciones.'],
    ],
  },
  {
    version: '2.0.18', date: '15/12/2026',
    items: [
      ['Correo al instante', 'Con Exchange de la empresa, el servidor avisa en el momento en que llega un correo o cambia algo (también desde Outlook o el móvil) y solo se actualiza la carpeta afectada. Ya no se pregunta al servidor cada minuto: muchas menos peticiones a Exchange. Si los avisos no están disponibles, se sigue revisando como antes.'],
      ['Ayuda', 'Nueva ventana de ayuda con lo que hace cada función y un buscador: Ayuda → Ayuda, la rueda dentada o F1.'],
      ['Actualizar desde la rueda dentada', 'La rueda dentada (arriba a la derecha y en la barra de la izquierda) tiene «Buscar actualizaciones e instalar», además de la ayuda y las novedades. También en Ayuda → Buscar actualizaciones.'],
    ],
  },  {
    version: '2.0.17', date: '15/12/2026',
    items: [
      ['GIF favoritos y recientes', 'En la ventana de GIF, la estrella de cada GIF lo guarda en «Favoritos» (y otra pulsación lo quita). Los últimos GIF insertados aparecen en «Recientes».'],
      ['Corrector ortográfico', 'Al escribir un correo, las palabras mal escritas se subrayan en rojo. Botón derecho sobre una: sugerencias para cambiarla, «Ignorar todo» o «Agregar al diccionario». Usa el corrector de Windows en español; el texto no sale del equipo.'],
      ['Emoticonos', 'Al escribir :) ;) :D :( :P :O :* <3 (y) xD… y pulsar espacio o Intro, se cambian por su emoji (🙂 😉 😃 🙁 😛 😮 😘 ❤️ 👍 😆). Ctrl+Z lo deshace.'],
      ['Configuración → Escritura', 'Activa o desactiva el corrector y los emoticonos (también desde el botón derecho en el texto).'],
    ],
  },  {
    version: '2.0.16', date: '15/12/2026',
    items: [
      ['SpamCleaner', 'Nuevo botón en Inicio: analiza la carpeta seleccionada y ordena sus mensajes de más a menos probable spam (0 a 100), con colores y los motivos de cada uno. Se marcan los que se quieran y se eliminan con un botón (o se mueven a Correo no deseado). Todo se calcula en este equipo.'],
      ['Responder y Responder a todos', 'Arreglado: ya no se rechazan como «no válidas» las direcciones de las personas cuyo nombre lleva coma («Apellido, Nombre»), ni las de compañeros que Exchange da con su dirección interna («/O=…»), que ahora se cambian por su dirección de correo.'],
    ],
  },
  {
    version: '2.0.15', date: '15/12/2026',
    items: [
      ['GIF animados', 'Al escribir un correo, botón derecho en el texto → «Insertar GIF animado…» (o el botón «GIF» de la cinta): busca en GIPHY y, al pulsar un GIF, lo inserta donde estaba el cursor. Necesita una clave gratuita de GIPHY (Configuración → GIF animados). El corrector ortográfico de Windows sigue disponible con Ctrl + clic derecho.'],
      ['Imágenes incrustadas', 'Los GIF y las imágenes pegadas en el cuerpo se envían como imágenes incrustadas del mensaje, que se ven en Outlook, Gmail y el móvil (antes muchos programas las bloqueaban).'],
    ],
  },
  {
    version: '2.0.14', date: '15/12/2026',
    items: [
      ['Crear carpetas y subcarpetas', 'Botón derecho en una carpeta → «Nueva subcarpeta…», botón derecho en la cuenta o el buzón → «Nueva carpeta…», y también desde «Mover elementos». Se crean en el servidor, así que aparecen también en Outlook y en el móvil.'],
      ['Carpetas desde las reglas', 'Al crear o modificar una regla, «Nueva carpeta…» junto a la carpeta de destino la crea y la deja elegida. También en el administrador de reglas.'],
      ['Exportar reglas', 'Nueva sección en Configuración: copia de las reglas de todas las cuentas y buzones en «Globex MailC - reglas.json». Se guarda sola en la carpeta del programa cada vez que se crea, modifica o elimina una regla, y se puede exportar a otra carpeta.'],
    ],
  },
  {
    version: '2.0.13', date: '15/12/2026',
    items: [
      ['Icono de Configuración', 'Ahora es un engranaje; antes se confundía con el sol del panel «Hoy».'],
    ],
  },
  {
    version: '2.0.12', date: '15/12/2026',
    items: [
      ['IP de origen', 'En «Ver cabecera» aparece arriba, resaltada, la IP del servidor que entregó el correo y, si el mensaje la trae, la del equipo desde el que se escribió. Pulsando la IP se copia, y en la ruta del mensaje se marca el salto correspondiente.'],
    ],
  },
  {
    version: '2.0.11', date: '15/12/2026',
    items: [
      ['Sincronización mucho más ligera', 'Cada minuto, y al abrir una carpeta, solo se revisa el correo de los últimos 3 días: en buzones grandes se pasa de decenas de peticiones a una o dos. Cada 10 minutos se comprueba que la caché cuadra con los contadores del servidor y solo se repasa la carpeta entera si no cuadra (se ha borrado, leído o movido correo antiguo) o una vez por hora. «Enviar y recibir» (F9) sigue revisándolo todo.'],
      ['Sin reinicios', 'La primera descarga de un buzón grande ya no se corta a los 15 minutos para volver a empezar una y otra vez.'],
      ['Más buzones a la vez', 'El trabajo de fondo puede atender a cuatro buzones a la vez (antes dos), para que un buzón grande no retrase a los demás.'],
      ['Respondidos', 'La revisión inicial del icono de respondido se limita a los 500 correos más recientes de cada Bandeja de entrada.'],
    ],
  },
  {
    version: '2.0.10', date: '15/12/2026',
    items: [
      ['Lista de mensajes', 'El icono de respondido / reenviado aparece en la lista sin tener que abrir el correo. Ya no se pierde al sincronizar: si el servidor no lo informa al listar, se pide aparte para los mensajes que cambian (también si responde desde Outlook o el móvil) y, una vez, para todo lo que ya había en la Bandeja de entrada.'],
      ['Novedades', 'Esta ventana: Ayuda → Novedades, también en Configuración → Acerca de. Se abre sola una vez después de cada actualización.'],
    ],
  },
  {
    version: '2.0.9', date: '15/12/2026',
    items: [
      ['Notificaciones por cuenta', 'Configuración → Notificaciones: casilla para cada cuenta y buzón, y una casilla aparte para activar o desactivar a la vez los avisos de todos los buzones compartidos y delegados.'],
      ['Sincronización más rápida', 'Dos conexiones con Exchange: abrir, enviar o ver la cabecera de un correo ya no espera a que termine la sincronización.'],
      ['Sin atascos', 'Cada cuenta se sincroniza por su lado, las peticiones tienen un tiempo máximo y una sincronización que se queda colgada se abandona y se reintenta al minuto.'],
      ['Menos trabajo', 'La sincronización automática se salta las carpetas que no han cambiado (todas se revisan al menos una vez por hora; «Enviar y recibir» lo revisa todo), y guardar el correo descargado ya no congela la ventana.'],
    ],
  },
  {
    version: '2.0.8', date: '15/12/2026',
    items: [
      ['Puntuación de spam', 'Botón derecho → «Ver cabecera y puntuación de spam»: nota de 0 a 10 con sus motivos (filtro de Exchange / Microsoft 365, SPF, DKIM y DMARC, remitente que imita otra dirección, respuestas a otro dominio, asunto típico de fraude…).'],
      ['Qué hacer con el correo', 'En la misma ventana, con la recomendación ya marcada: dejarlo, moverlo a Correo no deseado o eliminarlo, y agregar el remitente o su dominio a remitentes no deseados.'],
      ['Remitentes no deseados', 'Nueva sección en Configuración: lista de direcciones y dominios cuyo correo va directamente a Correo no deseado. Es una regla del servidor, así que funciona con la aplicación cerrada y también en Outlook y el móvil. También desde el botón derecho de la lista.'],
    ],
  },
];

/** Ventana de novedades. `since`: mostrar solo las versiones posteriores a esa. */
function showChangelog(since) {
  const newer = (v) => {
    if (!since) return true;
    const a = v.split('.').map(Number), b = since.split('.').map(Number);
    for (let i = 0; i < 3; i++) if ((a[i] || 0) !== (b[i] || 0)) return (a[i] || 0) > (b[i] || 0);
    return false;
  };
  const list = CHANGELOG.filter((c) => newer(c.version));
  const html = (list.length ? list : CHANGELOG).map((c) => `<div class="cl-ver"><div class="cl-head"><b>Versión ${esc(c.version)}</b><span>${esc(c.date)}</span></div>
    <ul>${c.items.map(([t, d]) => `<li><b>${esc(t)}.</b> ${esc(d)}</li>`).join('')}</ul></div>`).join('');
  return dialog(since ? 'Novedades de esta versión' : 'Novedades', `<div class="cl-wrap">${html}</div>`, [{ label: 'Cerrar', primary: true }], 640);
}

/** Tras una actualización, enseña una vez lo nuevo (no en la primera instalación). */
async function setupChangelog() {
  const v = await invoke('app_version').catch(() => '');
  if (!v) return;
  const seen = localStorage.getItem('seenVersion');
  localStorage.setItem('seenVersion', v);
  if (seen && seen !== v && CHANGELOG.some((c) => c.version === v)) setTimeout(() => showChangelog(seen), 3500);
}
