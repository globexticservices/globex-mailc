// Android: una sola ventana con diseÃ±o tÃ¡ctil que se adapta al ancho disponible, tambiÃ©n en vivo al
// plegar o desplegar un mÃ³vil plegable (p. ej. Galaxy Z Fold).
//  - Estrecha (< 700 px: mÃ³vil normal, pantalla exterior del Fold): una columna. Carpetas en un panel
//    que se desliza (botÃ³n â˜°), la lista de correos y, al tocar uno, el correo a pantalla completa con
//    Â«atrÃ¡sÂ». Los mÃ³dulos (Hoy, Correo, Calendarioâ€¦) van en una barra abajo.
//  - Ancha (pantalla interior del Fold abierto): lista y correo lado a lado; carpetas en el panel.
// El botÃ³n Â«atrÃ¡sÂ» de Android cierra lo Ãºltimo que se abriÃ³ (correo, panel de carpetas) gracias al
// historial del navegador (pushState / popstate).
const MOBILE_NARROW = 700;

function mobileSize() {
  const narrow = innerWidth < MOBILE_NARROW;
  const root = document.documentElement;
  const was = root.classList.contains('narrow');
  root.classList.toggle('narrow', narrow);
  root.classList.toggle('wide', !narrow);
  // Al desplegar con un correo abierto, pasa al panel derecho; al plegar, sigue a pantalla completa
  if (was !== narrow && !narrow) document.body.classList.remove('m-drawer');
  mobileCalendarView();
}

/** Calendario en pantalla estrecha: vista Día (la semana no cabe). Al desplegar, la que tenía. */
function mobileCalendarView() {
  if (typeof PM === 'undefined' || !PM.cal) return;
  const narrow = document.documentElement.classList.contains('narrow');
  const before = PM.cal.view;
  if (narrow && ['week', 'workweek'].includes(PM.cal.view)) { PM.cal.mobileWas = PM.cal.view; PM.cal.view = 'day'; }
  else if (!narrow && PM.cal.mobileWas && PM.cal.view === 'day') { PM.cal.view = PM.cal.mobileWas; PM.cal.mobileWas = null; }
  if (PM.cal.view !== before && PM.mod === 'calendar') loadEvents();
}

function mobilePush(state) {
  history.pushState({ m: state }, '');
}
function mobileCloseTop() {
  if (document.body.classList.contains('m-drawer')) document.body.classList.remove('m-drawer');
  else if (document.body.classList.contains('m-read')) document.body.classList.remove('m-read');
}

function setupMobileMain() {
  // Ajustes que en el ordenador elige el usuario: en el mÃ³vil, panel de lectura a la derecha (si cabe)
  // y carpetas en el panel deslizante
  prefs.readingPane = 'right';
  prefs.folderPane = true;
  applyView();

  // BotÃ³n â˜° (carpetas) en la cabecera
  const menu = document.createElement('button');
  menu.className = 'hbtn m-only';
  menu.id = 'mMenu';
  menu.title = 'Carpetas';
  menu.innerHTML = icon('folderpane');
  $('#header').prepend(menu);
  menu.addEventListener('click', () => {
    if (document.body.classList.toggle('m-drawer')) mobilePush('drawer'); else history.back();
  });
  const scrim = document.createElement('div');
  scrim.id = 'mScrim';
  document.body.appendChild(scrim);
  scrim.addEventListener('click', () => history.back());

  // Elegir una carpeta cierra el panel
  $('#folders').addEventListener('click', (e) => {
    const f = e.target.closest('.f-item');
    if (f && !e.target.closest('.caret') && document.body.classList.contains('m-drawer')) setTimeout(() => history.back(), 60);
  });

  // Barra superior del correo abierto (solo en pantalla estrecha): volver a la lista
  const bar = document.createElement('div');
  bar.className = 'm-readbar m-only';
  bar.innerHTML = `<button class="hbtn" id="mBack" title="Volver a la lista">${icon('chevleft')}</button><span>Volver a la lista</span>`;
  $('#reading').before(bar);
  bar.addEventListener('click', () => history.back());

  // Tocar un correo de la lista lo abre (en pantalla estrecha, a pantalla completa)
  $('#messages').addEventListener('click', (e) => {
    const row = e.target.closest('.msg');
    if (!row || e.target.closest('[data-ha]') || e.ctrlKey || e.shiftKey) return;
    if (!document.documentElement.classList.contains('narrow')) return;
    if (!document.body.classList.contains('m-read')) { document.body.classList.add('m-read'); mobilePush('read'); }
  });
  // Al cambiar de mÃ³dulo o de carpeta, se vuelve a la lista
  $$('#rail .railbtn[data-mod]').forEach((b) => b.addEventListener('click', () => {
    if (document.body.classList.contains('m-read')) history.back();
    setTimeout(mobileCalendarView, 0);
  }));

  addEventListener('popstate', mobileCloseTop);
  addEventListener('resize', mobileSize);
  mobileSize();
}

if (IS_MOBILE) {
  // Teclado en pantalla: la altura Ãºtil es la de la parte visible (que el texto no quede debajo)
  const vh = () => document.documentElement.style.setProperty('--app-h', `${(window.visualViewport?.height || innerHeight)}px`);
  window.visualViewport?.addEventListener('resize', vh);
  addEventListener('resize', vh);
  vh();
  if ($('#rail')) setupMobileMain();
  else { addEventListener('resize', mobileSize); mobileSize(); }
}
