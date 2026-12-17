// Módulos WhatsApp y Teams: los clientes web oficiales en vistas incrustadas en la ventana principal.
// Cada vista es nativa y se dibuja por encima de la página: se coloca sobre #waPane (compartido) y se
// oculta mientras hay un diálogo o un menú abierto, para que no los tape.

const WEBAPPS = {
  whatsapp: {
    name: 'WhatsApp', icon: 'whatsapp', rail: '#railWa', key: 6, url: 'https://web.whatsapp.com/',
    enabled: 'waEnabled', preload: 'waPreload', notify: 'notifyWa', used: 'waUsed',
    search: 'Use la búsqueda de WhatsApp, en su panel izquierdo',
  },
  teams: {
    name: 'Teams', icon: 'teams', rail: '#railTeams', key: 7, url: 'https://teams.microsoft.com/v2/',
    enabled: 'teamsEnabled', preload: 'teamsPreload', notify: 'notifyTeams', used: 'teamsUsed',
    search: 'Use la búsqueda de Teams, arriba en su ventana',
  },
};
const WEB = Object.fromEntries(Object.keys(WEBAPPS).map((id) => [id, { open: false, shown: false, unread: 0 }]));
let webRaf = 0;

const isWebMod = (m) => !!WEBAPPS[m];
const webEnabled = (id) => prefs[WEBAPPS[id].enabled] !== false;

function webRect() {
  // Con zoom (Configuración → Apariencia) los píxeles CSS no coinciden con los de la ventana
  const r = $('#waPane').getBoundingClientRect();
  const z = appliedZoom || 1;
  return { x: r.left * z, y: r.top * z, width: r.width * z, height: r.height * z };
}

/** Coloca la vista del módulo actual sobre el panel (o la oculta). */
function webPlace() {
  cancelAnimationFrame(webRaf);
  webRaf = requestAnimationFrame(() => {
    const blocked = !!document.querySelector('.overlay, .menu, #reminders:not(.hidden)');
    for (const id of Object.keys(WEBAPPS)) {
      const st = WEB[id];
      const visible = PM.mod === id && !blocked;
      if (!st.open && !visible) continue;
      if (!visible && !st.shown) continue;
      st.shown = visible;
      st.open = true;
      invoke('webapp_show', { id, ...webRect(), visible }).catch((e) => toast(String(e), true));
    }
    const app = WEBAPPS[PM.mod];
    $('#waPane').classList.toggle('blocked', blocked && !!app);
    if (app) $('#waPane .wa-hold').textContent = `${app.name} queda en pausa mientras haya un diálogo, un menú o un aviso abierto.`;
  });
}

function webEnter(id) {
  localStorage.setItem(WEBAPPS[id].used, '1');
  $('#search').disabled = true;
  webPlace();
}

function webLeave(id) {
  $('#search').disabled = false;
  if (WEB[id].shown) { WEB[id].shown = false; invoke('webapp_hide', { id }).catch(() => {}); }
}

function webBadge(id, n) {
  const app = WEBAPPS[id];
  WEB[id].unread = n;
  const b = $(app.rail);
  b.querySelector('.rail-badge')?.remove();
  if (n > 0) b.insertAdjacentHTML('beforeend', `<span class="rail-badge">${n > 99 ? '99+' : n}</span>`);
  b.title = `${app.name}${n ? ` (${n} sin leer)` : ''} (Ctrl+${app.key})`;
}

function webCommand(id, cmd) {
  const app = WEBAPPS[id];
  switch (cmd) {
    case 'reload': return invoke('webapp_reload', { id }).catch((e) => toast(String(e), true));
    case 'browser': return invoke('open_url', { url: app.url }).catch(() => {});
    case 'close':
      WEB[id].open = false; WEB[id].shown = false;
      invoke('webapp_close', { id }).catch(() => {});
      webBadge(id, 0);
      toast(`${app.name} cerrado. Su sesión se conserva: vuelva a pulsar el botón para abrirlo.`);
      return PM.mod === id ? setModule('mail') : undefined;
  }
}

function setupWebApps() {
  const labels = { reload: ['sync', 'Recargar'], browser: ['external', 'Abrir en el navegador'] };
  $$('[data-wcmd]').forEach((b) => {
    const id = b.dataset.app;
    const [ic, text] = b.dataset.wcmd === 'close' ? ['close', `Cerrar ${WEBAPPS[id].name}`] : labels[b.dataset.wcmd];
    b.innerHTML = icon(ic) + `<span>${text}</span>`;
    b.addEventListener('click', () => webCommand(id, b.dataset.wcmd));
  });
  const replace = () => { if (isWebMod(PM.mod)) webPlace(); };
  new ResizeObserver(replace).observe($('#waPane'));
  window.addEventListener('resize', replace);
  window.addEventListener('appearance-changed', replace);
  // Diálogos y menús: la vista nativa los taparía
  new MutationObserver(replace).observe(document.body, { childList: true });
  new MutationObserver(replace).observe($('#reminders'), { attributes: true, attributeFilter: ['class'] });
  Object.entries(WEBAPPS).forEach(([id, app], i) => {
    $(app.rail).innerHTML = icon(app.icon);
    listen(`${id}-unread`, ({ payload }) => webBadge(id, payload));
    // Si ya se usó, se abre oculta al arrancar para mostrar los mensajes sin leer en el botón
    if (localStorage.getItem(app.used) && prefs[app.preload] !== false && webEnabled(id)) {
      setTimeout(() => {
        if (WEB[id].open) return;
        WEB[id].open = true;
        WEB[id].shown = PM.mod === id;
        invoke('webapp_show', { id, ...webRect(), visible: PM.mod === id }).catch(() => {});
      }, 4000 + i * 3000);
    }
  });
}
