// Ayuda: qué hace cada función y cómo se usa. Ayuda → «Ayuda», la rueda dentada o F1.
// Mantener al día al añadir o cambiar funciones.

const HELP = [
  { id: 'start', icon: 'mail', title: 'Primeros pasos', html: `
    <p>Globex MailC es un cliente de correo con el aspecto de Outlook para <b>Exchange Server</b> (de la empresa) y <b>Microsoft 365</b>.</p>
    <ul>
      <li><b>Agregar una cuenta:</b> rueda dentada → «Agregar cuenta…», o el botón <b>+</b> de la barra de la izquierda. En Exchange de la empresa basta con el correo y la contraseña; el servidor se busca solo.</li>
      <li><b>Buzones compartidos o delegados:</b> los que Exchange le asigna aparecen solos. Para añadir otro: botón <b>+</b> → «Agregar buzón compartido o delegado…».</li>
      <li><b>Módulos</b> (barra de la izquierda): Correo (Ctrl+1), Calendario (Ctrl+2), Contactos (Ctrl+3), Tareas (Ctrl+4), Hoy (Ctrl+5), WhatsApp (Ctrl+6), Teams (Ctrl+7) y Conversaciones habituales (Ctrl+8).</li>
      <li><b>Cinta:</b> las pestañas de arriba (Inicio, Vista, Enviar y recibir, Ayuda) cambian según el módulo.</li>
    </ul>` },
  { id: 'mail', icon: 'inbox', title: 'Leer y organizar el correo', html: `
    <ul>
      <li><b>Tres paneles:</b> carpetas, lista de mensajes y panel de lectura. En «Vista» se elige dónde va el panel de lectura (derecha, abajo o ninguno), si se agrupa por fecha y si se ve la primera línea del mensaje.</li>
      <li><b>Abrir en ventana:</b> doble clic o Intro.</li>
      <li><b>Ordenar:</b> el botón de orden encima de la lista (fecha, remitente, asunto, tamaño…). Se recuerda para cada carpeta.</li>
      <li><b>Filtros rápidos:</b> Todos, No leídos, Marcados… encima de la lista.</li>
      <li><b>Acciones:</b> eliminar (Supr), archivar, mover (también arrastrando el mensaje a una carpeta, o Ctrl+Mayús+V), leído / no leído (Ctrl+Q / Ctrl+U), marcar para seguimiento (Insert). Botón derecho sobre un mensaje para ver todas.</li>
      <li><b>Carpetas:</b> botón derecho en una carpeta → «Nueva subcarpeta…»; en la cuenta → «Nueva carpeta…». Se crean en el servidor, así que también aparecen en Outlook y el móvil.</li>
      <li><b>Correo antiguo:</b> lo que es más antiguo que el periodo guardado en el equipo se consulta en el servidor con «Hay más elementos en el servidor», al final de la lista.</li>
      <li><b>Icono de respondido / reenviado</b> en la lista, también si respondió desde Outlook o el móvil.</li>
    </ul>` },
  { id: 'compose', icon: 'newmail', title: 'Escribir correos', html: `
    <ul>
      <li><b>Correo nuevo</b> (Ctrl+N), <b>Responder</b> (Ctrl+R), <b>Responder a todos</b> (Ctrl+Mayús+R) y <b>Reenviar</b> (Ctrl+F). Enviar: Ctrl+Intro.</li>
      <li><b>Destinatarios:</b> al escribir se sugieren contactos y direcciones con las que ha tenido correo (las de quien usted escribe, primero). Una sugerencia se quita con la ✕ o Mayús+Supr. Tab en «Para» acepta la sugerencia y salta directamente al Asunto; a CC y CCO se llega con un clic.</li>
      <li><b>Formato:</b> fuente, tamaño, negrita, color, listas, alineación… en la cinta. Ctrl+Mayús+V pega solo el texto.</li>
      <li><b>Adjuntos e importancia alta:</b> botones de la cinta. Las imágenes pegadas en el texto se envían incrustadas.</li>
      <li><b>Tamaño de las imágenes:</b> pulse una imagen del texto y arrastre una de sus esquinas (se mantiene la proporción; abajo se ve el tamaño en píxeles). Con el botón derecho sobre la imagen: 25 %, 50 %, 75 %, tamaño original, ajustar al ancho o quitarla. Las imágenes pegadas muy grandes se ajustan solas al ancho del mensaje.</li>
      <li><b>Menciones</b>: escriba @ y unas letras del nombre en el texto y elija a la persona de la lista. Queda resaltada en el mensaje y, si no estaba, se añade a «Para».</li>
      <li><b>Proponer fechas</b> (cinta): inserta en el texto fechas libres de su calendario, dentro del horario de Autoagendar, para que el destinatario elija.</li>
      <li><b>Firma:</b> una por cuenta, en Configuración → Cuentas y buzones.</li>
      <li><b>Botón derecho en el texto:</b> sugerencias de ortografía, insertar GIF, cortar, copiar, pegar, pegar solo el texto, y activar o desactivar el corrector y los emoticonos. Ctrl + botón derecho abre el menú de Windows.</li>
    </ul>` },
  { id: 'spell', icon: 'edit', title: 'Corrector ortográfico y emoticonos', html: `
    <ul>
      <li><b>Corrector:</b> al escribir, las palabras mal escritas se subrayan en rojo. Botón derecho sobre una: sugerencias en negrita (pulse una para cambiarla), «Ignorar todo» o «Agregar al diccionario».</li>
      <li>Usa el corrector de Windows en español. El texto no sale del equipo. No revisa siglas, direcciones, enlaces, palabras con números ni la firma.</li>
      <li><b>Emoticonos:</b> al escribir un emoticono y pulsar espacio o Intro se cambia por su emoji: :) 🙂 · :D 😃 · ;) 😉 · :( 🙁 · :'( 😢 · :P 😛 · :O 😮 · :* 😘 · &lt;3 ❤️ · (y) 👍 · xD 😆 · B-) 😎 · ^^ 😊. Ctrl+Z lo deshace.</li>
      <li>Ambas cosas se activan o desactivan en <b>Configuración → Escritura</b> o con el botón derecho en el texto.</li>
    </ul>` },
  { id: 'gif', icon: 'sparkle', title: 'GIF animados', html: `
    <ul>
      <li>Al escribir un correo: botón <b>GIF</b> de la cinta, o botón derecho en el texto → «Insertar GIF animado…». Busque (sin escribir nada muestra los más populares) y pulse un GIF para insertarlo donde estaba el cursor.</li>
      <li><b>Favoritos:</b> la estrella de cada GIF lo guarda en la pestaña «Favoritos»; otra pulsación lo quita.</li>
      <li><b>Recientes:</b> los últimos 40 GIF que ha insertado.</li>
      <li>Necesita una clave gratuita de GIPHY (Configuración → GIF animados). A GIPHY solo se le envía el texto que busca.</li>
    </ul>` },
  { id: 'search', icon: 'search', title: 'Buscar', html: `
    <ul>
      <li>Cuadro de búsqueda de arriba (Ctrl+E o F3). Instantánea y sin distinguir mayúsculas ni acentos, en remitente, destinatarios, asunto, texto y nombres de adjuntos.</li>
      <li>Palabras, "frases exactas", direcciones (<b>ana@globex.es</b>) o dominios (<b>@globex.es</b>).</li>
      <li>Operadores: <b>de:</b> <b>para:</b> <b>asunto:</b> <b>cuerpo:</b> <b>adjunto:</b> <b>desde:</b>2026-01-01 <b>hasta:</b>31/01/2026 <b>fecha:</b>hoy <b>tiene:adjunto</b> <b>es:noleido</b> <b>es:marcado</b> <b>es:importante</b>.</li>
      <li><b>Búsqueda avanzada:</b> el botón de filtros a la derecha del cuadro. Los filtros activos se ven como etiquetas y se quitan uno a uno.</li>
      <li><b>Buscar en el servidor:</b> la búsqueda normal mira el correo guardado en el equipo. El botón «Buscar en el servidor», a la izquierda de «Carpeta actual / Todo el buzón», busca lo escrito directamente en Exchange (también el correo antiguo que no está en el equipo), en la carpeta o en todo el buzón según lo elegido.</li>
    </ul>` },
  { id: 'sync', icon: 'sync', title: 'Sincronización y trabajo sin conexión', html: `
    <ul>
      <li><b>Correo al instante:</b> con Exchange de la empresa, la aplicación mantiene abierta una conexión por la que el servidor avisa en el momento en que llega un correo o cambia algo (leído, movido, borrado, desde aquí, Outlook o el móvil). Solo se actualiza la carpeta afectada, sea cual sea: Bandeja de entrada, Enviados, Elementos eliminados o las suyas. Al abrir una carpeta ya está al día y no se vuelve a revisar entera.</li>
      <li>Así se hacen muy pocas peticiones al servidor. Además, cada 30 minutos hay una revisión de seguridad que solo repasa las carpetas que han cambiado.</li>
      <li>Si los avisos no están disponibles (Microsoft 365 o un corte de red), se revisa la Bandeja de entrada y la carpeta abierta cada minuto, y todo cada 10 minutos, hasta que vuelven.</li>
      <li><b>Enviar y recibir</b> (F9 o F5): lo revisa todo en el momento.</li>
      <li><b>Sin conexión:</b> el correo de los últimos meses se guarda en el equipo (por defecto 12; se cambia en Configuración → Cuentas y buzones) y se puede leer y buscar sin red.</li>
    </ul>` },
  { id: 'notify', icon: 'bell', title: 'Notificaciones', html: `
    <ul>
      <li>Aviso de Windows cuando llega correo nuevo a la Bandeja de entrada.</li>
      <li>En <b>Configuración → Notificaciones</b> se activan o desactivan por cuenta y por buzón, y en bloque para todos los buzones compartidos.</li>
      <li>La pestaña <b>Vista</b> tiene accesos rápidos para los avisos de correo, WhatsApp y Teams.</li>
    </ul>` },
  { id: 'rules', icon: 'rules', title: 'Reglas', html: `
    <ul>
      <li><b>Inicio → Reglas</b>, o botón derecho sobre un mensaje → «Crear regla…».</li>
      <li>Se guardan en el servidor de Exchange: funcionan con la aplicación cerrada y son las mismas que en Outlook y el móvil.</li>
      <li>Condiciones: de, el remitente contiene, el asunto contiene, el texto contiene, enviado a, tiene adjuntos. Acciones: mover a una carpeta (o a una nueva), marcar como leído, eliminar, no aplicar más reglas.</li>
      <li>Al crearla se puede <b>ejecutar en ese momento</b> sobre una carpeta, incluido el correo antiguo del servidor.</li>
      <li>El administrador permite activar, desactivar, ordenar, modificar, eliminar y ejecutar reglas.</li>
      <li><b>Copia de las reglas:</b> Configuración → Exportar reglas. Se guarda sola cada vez que cambia una regla.</li>
    </ul>` },
  { id: 'spam', icon: 'shield', title: 'Spam, publicidad y fraude', html: `
    <ul>
      <li><b>Ver cabecera y puntuación de spam</b> (botón derecho sobre un mensaje): nota de 0 a 10 con sus motivos (filtro de Exchange, ESET Mail Security, SPF, DKIM, DMARC, remitente que imita a otro…), la IP de origen y la recomendación: dejarlo, moverlo a Correo no deseado o eliminarlo. Los motivos, la ruta del mensaje y el detalle de cada comprobación se despliegan con un clic. La ventana se agranda arrastrando su esquina inferior derecha y recuerda el tamaño.</li>
      <li><b>SPF, DKIM y DMARC:</b> tres tarjetas con Cumple / No cumple / Dudoso. Si la cabecera trae el resultado del servidor, se usa ese («Según el servidor»). Si no, Globex MailC lo comprueba consultando el DNS del remitente y el mensaje original («Comprobado por Globex MailC»). Cada tarjeta lista sus fuentes. Es el resultado de hoy: si el remitente ha cambiado su configuración desde que llegó el correo, puede no coincidir. Se desactiva en Configuración → Ventanas y lectura.</li>
      <li><b>Remitentes no deseados</b> (Configuración): direcciones y dominios cuyo correo va directo a Correo no deseado. Es una regla del servidor. También desde el botón derecho de la lista.</li>
      <li><b>PubliDetector</b> (Inicio): remitentes de la Bandeja de entrada a los que nunca ha contestado. Para cada uno: mover su correo a No deseado, borrarlo o crear una regla para que vaya siempre a No deseado.</li>
      <li><b>SpamCleaner</b> (Inicio): puntúa de 0 a 100 cada mensaje de la carpeta seleccionada y los ordena de más a menos probable spam, con colores (rojo: muy probable, naranja: probable, amarillo: sospechoso) y los motivos al pasar el ratón por el asunto. Marque los que quiera (o «Marcar muy probables») y pulse <b>Eliminar</b> (van a Elementos eliminados) o <b>Mover a No deseado</b>. Aprende de usted: lo que elimine o mueva cuenta como spam, y lo que marque con <b>No es spam</b>, como correo bueno. Se calcula y se guarda en el equipo.</li>
      <li><b>Eugenviar</b> (ventana de mensaje nuevo): envía el mensaje con un chiste de Eugenio al azar al final, antes de la firma. Se oculta en Configuración → Escritura.</li>
      <li><b>Imágenes y remitentes seguros</b> (Configuración): si se descargan las imágenes de internet siempre, nunca o solo de los remitentes seguros. Descargarlas avisa al remitente de que ha abierto el mensaje.</li>
    </ul>` },
  { id: 'autoreply', icon: 'sparkle', title: 'Respuestas propuestas', html: `
    <ul>
      <li>Opcional (Configuración → Respuestas automáticas). Analiza los correos nuevos de clientes y, cuando la respuesta es sencilla, propone un borrador.</li>
      <li>Las propuestas se revisan en el panel de «Respuestas propuestas» (Inicio): enviar, editar o descartar. <b>Nunca se envía nada sin su validación.</b></li>
    </ul>` },
  { id: 'schedule', icon: 'calendar', title: 'Autoagendar', html: `
    <ul>
      <li>Cuando un cliente pregunta por correo cuándo se puede hacer algo, cuándo puede ir usted o pide una cita, se prepara una respuesta con <b>fechas libres de su calendario</b>.</li>
      <li>Las fechas salen siempre del <b>horario configurado</b> (Configuración → Autoagendar): días de la semana, franjas horarias, duración de la cita, cuántas fechas, antelación mínima, hasta cuántos días por delante y margen con sus otras citas. Si el cliente dice «la semana que viene» o «por las tardes», también se respeta.</li>
      <li>Se revisa en <b>Inicio → Respuestas propuestas</b>: las fechas se calculan en ese momento con su calendario, y puede marcar o desmarcar las que se proponen antes de enviar. Nunca se envía sola.</li>
      <li>Necesita la clave de Claude (Configuración → Respuestas automáticas). A Anthropic no se le envía su calendario: el texto lleva una marca donde el programa pone las fechas.</li>
      <li>Al escribir cualquier correo, el botón <b>Proponer fechas</b> de la cinta inserta fechas libres a mano (no necesita la IA).</li>
    </ul>` },
  { id: 'habitual', icon: 'people', title: 'Conversaciones habituales', html: `
    <ul>
      <li>Botón de personas de la barra de la izquierda (Ctrl+8). Muestra las personas con las que más se escribe, <b>detectadas solas</b>: las que le han escrito y a las que ha escrito al menos dos veces en los últimos meses.</li>
      <li><b>En rojo</b>, con su número en la barra de la izquierda, las personas cuyo último correo se ha quedado <b>sin contestar</b> (a partir de un día, configurable). En azul, el correo suyo reciente aún sin contestar; en ámbar, cuando es usted quien espera su respuesta.</li>
      <li>Para cada persona: sus conversaciones recientes con su estado y los últimos correos (pulse uno para abrirlo), y botones para responder o escribirle.</li>
      <li><b>Resumen con IA</b> (opcional): qué se ha hablado últimamente, qué tiene pendiente usted y qué espera usted de esa persona. Si según el resumen su último correo no necesita respuesta (un «gracias»), se quita el aviso rojo. Solo se vuelve a resumir cuando hay correo nuevo.</li>
      <li>Configuración → Conversaciones habituales: agregar personas a mano, quitarlas, ignorar las que no interesan, cuántas se detectan, cuándo avisar y en qué cuentas se busca. Se calcula con el correo guardado en el equipo, sin preguntar al servidor.</li>
    </ul>` },
  { id: 'calendar', icon: 'calendar', title: 'Calendario, contactos, tareas y Hoy', html: `
    <ul>
      <li><b>Calendario</b> (Ctrl+2): vistas Día, Semana laboral, Semana y Mes; varios calendarios con colores; eventos y reuniones con asistentes; aceptar o rechazar convocatorias (también desde el mensaje); avisos con Posponer; botón «Unirse» para Teams, Zoom, Meet o Webex, que aparece en la propia cita desde 15 minutos antes.</li>
      <li><b>Mover y estirar citas:</b> arrastre una cita a otra hora u otro día (en Mes y en «Todo el día», a otro día). Arrastrando su borde de abajo cambia la duración. Si es una reunión con invitados, pregunta antes de enviarles la nueva hora. Las reuniones de otra persona no se pueden mover.</li>
      <li><b>Crear arrastrando:</b> arrastre sobre un hueco libre para marcar de qué hora a qué hora; al soltar se abre «Evento nuevo». El doble clic también crea una cita.</li>
      <li><b>Botón derecho</b> sobre un hueco o un día: evento nuevo a esa hora, de todo el día o reunión de Teams (en cuentas de Microsoft 365). Sobre una cita: abrir, editar, duplicar, unirse, responder a todos con un correo, aceptar o rechazar, y eliminar.</li>
      <li><b>Al crear una cita:</b> <b>Repetir</b> (cada día, cada día laborable, cada semana, cada mes o cada año, con fecha de fin opcional), <b>Privado</b> (los demás solo ven que está ocupado), <b>Reunión de Teams</b> (Microsoft 365) y <b>Ver disponibilidad</b>: una rejilla con las horas ocupadas de cada invitado; pulse una franja para elegirla o «Siguiente hueco libre».</li>
      <li><b>Escala de tiempo:</b> botones − y + junto a las vistas. El título lleva el número de semana; pulsándolo se va a cualquier fecha. Fuera del horario laboral (Configuración → Ventanas y lectura) las horas se ven sombreadas.</li>
      <li><b>Contactos</b> (Ctrl+3): lista con búsqueda, ficha, alta, edición y eliminación. Alimentan el autocompletado de direcciones.</li>
      <li><b>Tareas</b> (Ctrl+4): listas, alta rápida, completar con un clic, importancia, vencimiento y notas.</li>
      <li><b>Hoy</b> (Ctrl+5): el correo de hoy, la agenda del día y las tareas de hoy y vencidas, todo en una vista.</li>
      <li><b>Crear cita / tarea</b> (Inicio, o botón derecho sobre un correo): convierte el correo en una cita del calendario, el día y a la hora que elija, o en una tarea con fecha de vencimiento. El asunto, el remitente y el texto del correo ya van puestos.</li>
      <li>Todo se guarda en el equipo y se puede consultar sin conexión.</li>
    </ul>` },
  { id: 'webapps', icon: 'whatsapp', title: 'WhatsApp y Teams', html: `
    <ul>
      <li>Botones de la barra de la izquierda: abren WhatsApp Web y Teams dentro de la aplicación, con su propio inicio de sesión.</li>
      <li>Avisos de mensajes nuevos, que se activan o desactivan en Configuración → WhatsApp / Teams.</li>
      <li><b>Crear cita o tarea desde un mensaje:</b> botón derecho sobre un mensaje de la conversación → «Crear cita en el calendario» o «Crear tarea». El texto, quién lo envió y cuándo pasan a la cita o tarea; si el mensaje dice un día o una hora («el jueves a las 5», «mañana a las 10», «15/01 9:30»), ya va puesta. Si selecciona parte del texto antes, se usa solo esa parte.</li>
      <li><b>Pegar archivos:</b> copie un PDF, un Word o varias fotos en el Explorador (Ctrl+C) y péguelos en la conversación (Ctrl+V), como en el navegador. También se pueden arrastrar a la conversación. Hasta 64 MB de una vez; para más, el clip 📎.</li>
    </ul>` },
  { id: 'android', icon: 'mail', title: 'Globex MailC en Android', html: `
    <ul>
      <li><b>Instalar:</b> en el móvil, abra la página de versiones de GitHub (Configuración → Acerca de) y descargue <b>Globex.MailC_android.apk</b>. Al abrirlo, Android pide permitir instalar aplicaciones del navegador la primera vez.</li>
      <li><b>Móvil normal y pantalla exterior de un plegable:</b> una columna. ☰ arriba a la izquierda abre las carpetas; al tocar un correo se abre a pantalla completa y «atrás» vuelve a la lista. Hoy, Correo, Calendario, Contactos y Tareas, en la barra de abajo.</li>
      <li><b>Plegable abierto:</b> la lista y el correo, lado a lado. Al plegar o desplegar, todo se recoloca sin perder lo que esté haciendo.</li>
      <li><b>Actualizaciones:</b> al abrirse, avisa si hay versión nueva; «Descargar» baja el APK y Android pregunta si se instala (se conservan cuentas y correo).</li>
      <li>En el móvil no están WhatsApp ni Teams dentro de la aplicación (use sus apps), ni la lista de deseos, que escribe en la carpeta de red de la oficina. Los avisos de correo nuevo llegan mientras la aplicación está abierta o en segundo plano reciente.</li>
    </ul>` },
  { id: 'settings', icon: 'settings', title: 'Configuración y actualizaciones', html: `
    <ul>
      <li><b>Rueda dentada</b> (arriba a la derecha o en la barra de la izquierda): Configuración, cuentas, apariencia, <b>Buscar actualizaciones e instalar</b>, esta ayuda, novedades, <b>lista de deseos</b> y atajos de teclado.</li>
      <li><b>Lista de deseos</b> (rueda dentada o Ayuda → Lista de deseos): escriba una mejora, una idea o un fallo y elija «Enviar deseo». Le llega al departamento técnico para las próximas versiones. Sin red, se guarda en el equipo y se envía solo después. Debajo se ven los suyos y si ya se han enviado.</li>
      <li><b>Configuración:</b> cuentas y buzones (meses guardados en el equipo, firma), ventanas y lectura, apariencia (tema claro u oscuro, color), remitentes seguros y no deseados, respuestas automáticas, exportar reglas, escritura, GIF, notificaciones, WhatsApp, Teams y Acerca de.</li>
      <li><b>Actualizaciones:</b> al abrir la aplicación se instala sola la versión publicada en la carpeta de red. «Buscar actualizaciones e instalar» lo hace en el momento. La carpeta se cambia en Configuración → Acerca de. Se busca por la ruta de red completa y por la unidad Z:, así que también se actualizan los equipos sin la unidad Z: conectada.</li>
      <li><b>Novedades:</b> Ayuda → Novedades. Se muestran solas una vez después de cada actualización.</li>
    </ul>` },
];

/** Ventana de ayuda. `topic`: sección que se abre primero. */
function showHelp(topic) {
  let cur = HELP.some((h) => h.id === topic) ? topic : HELP[0].id;
  const nav = HELP.map((h) => `<button class="st-nav-b" data-hp="${h.id}">${icon(h.icon)}<span>${esc(h.title)}</span></button>`).join('');
  dialog('Ayuda de Globex MailC', `<div class="st hp"><nav class="st-nav">
      <div class="hp-search">${icon('search')}<input type="search" id="hpQ" placeholder="Buscar en la ayuda…" autocomplete="off"></div>${nav}
      <button class="st-nav-b" data-hpkeys>${icon('help')}<span>Atajos de teclado</span></button></nav>
    <div class="st-body hp-body"></div></div>`, [{ label: 'Cerrar', primary: true }], 980);
  const ov = $$('.overlay').pop();
  ov.querySelector('.dialog').classList.add('st-dialog');
  const body = $('.hp-body', ov);
  const fold = (s) => s.toLowerCase().normalize('NFD').replace(/[̀-ͯ]/g, '');
  const show = () => {
    const q = fold($('#hpQ', ov).value.trim());
    $$('[data-hp]', ov).forEach((b) => b.classList.toggle('active', !q && b.dataset.hp === cur));
    if (q) {
      // Búsqueda: todas las secciones con algún punto que contenga las palabras
      const words = q.split(/\s+/);
      const hits = HELP.map((h) => {
        const tmp = document.createElement('div');
        tmp.innerHTML = h.html;
        const items = [...tmp.querySelectorAll('li, p')].filter((li) => words.every((w) => fold(li.textContent).includes(w)));
        return items.length ? `<div class="st-head"><h3>${esc(h.title)}</h3></div><ul>${items.map((li) => `<li>${li.innerHTML}</li>`).join('')}</ul>` : '';
      }).join('');
      body.innerHTML = hits || '<p class="hint">No hay nada en la ayuda con esas palabras.</p>';
    } else {
      const h = HELP.find((x) => x.id === cur);
      body.innerHTML = `<div class="st-head"><h3>${esc(h.title)}</h3></div>${h.html}`;
    }
    body.scrollTop = 0;
  };
  ov.addEventListener('click', (e) => {
    const b = e.target.closest('[data-hp]');
    if (b) { cur = b.dataset.hp; $('#hpQ', ov).value = ''; show(); }
    if (e.target.closest('[data-hpkeys]')) showShortcuts();
  });
  let t;
  $('#hpQ', ov).addEventListener('input', () => { clearTimeout(t); t = setTimeout(show, 120); });
  $('#hpQ', ov).addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); } });
  show();
}
