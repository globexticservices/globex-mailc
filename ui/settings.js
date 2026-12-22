// Configuración: cuentas y buzones, ventanas y lectura, apariencia, notificaciones, WhatsApp, Teams.
// Los cambios se aplican al momento (salvo los datos de cada cuenta, que tienen su botón Guardar).

const SET = { section: 'accounts', open: null, discovered: {}, ov: null };

const SET_SECTIONS = [
  ['accounts', 'account', 'Cuentas y buzones'],
  ['general', 'layoutright', 'Ventanas y lectura'],
  ['appearance', 'sun', 'Apariencia'],
  ['content', 'shield', 'Remitentes seguros'],
  ['blocked', 'junk', 'Remitentes no deseados'],
  ['autoreply', 'sparkle', 'Respuestas automáticas'],
  ['schedule', 'calendar', 'Autoagendar'],
  ['habitual', 'people', 'Conversaciones habituales'],
  ['rulesexp', 'rules', 'Exportar reglas'],
  ['writing', 'edit', 'Escritura'],
  ['gifs', 'sparkle', 'GIF animados'],
  ['notify', 'bell', 'Notificaciones'],
  ['whatsapp', 'whatsapp', 'WhatsApp'],
  ['teams', 'teams', 'Teams'],
  ['about', 'help', 'Acerca de'],
];

const ACCENTS = [
  ['#0F6CBD', 'Azul'], ['#0078D4', 'Azul claro'], ['#038387', 'Verde azulado'], ['#107C10', 'Verde'],
  ['#5C2E91', 'Morado'], ['#8764B8', 'Lavanda'], ['#C239B3', 'Fucsia'], ['#C50F1F', 'Rojo'],
  ['#CA5010', 'Naranja'], ['#986F0B', 'Ocre'], ['#4A5459', 'Grafito'], ['#1B1B1B', 'Negro'],
];

/** Abre la configuración. `target`: una sección, o el id de una cuenta (abre su ficha). */
async function showSettings(target) {
  if (!S.accounts.length && !target) return showAddAccount();
  if (target && SET_SECTIONS.some((s) => s[0] === target)) SET.section = target;
  else if (target) { SET.section = 'accounts'; SET.open = target; }
  const nav = SET_SECTIONS.map(([id, ic, label]) => `<button class="st-nav-b" data-st="${id}">${icon(ic)}<span>${label}</span></button>`).join('');
  const p = dialog('Configuración', `<div class="st"><nav class="st-nav">${nav}</nav><div class="st-body"></div></div>`, [{ label: 'Cerrar', value: false }], 980);
  SET.ov = $$('.overlay').pop();
  SET.ov.querySelector('.dialog').classList.add('st-dialog');
  SET.ov.addEventListener('click', (e) => {
    const b = e.target.closest('[data-st]');
    if (b) { SET.section = b.dataset.st; renderSettings(); }
  });
  renderSettings();
  await p;
  SET.ov = null;
}

function renderSettings() {
  const ov = SET.ov;
  if (!ov) return;
  $$('.st-nav-b', ov).forEach((b) => b.classList.toggle('active', b.dataset.st === SET.section));
  const body = $('.st-body', ov);
  const f = { blocked: stBlocked, autoreply: stAutoReply, schedule: stSchedule, habitual: stHabitual, rulesexp: stRulesExport, writing: stWriting, gifs: stGifs, content: stContent, accounts: stAccounts, general: stGeneral, appearance: stAppearance, notify: stNotify, whatsapp: stWhatsapp, teams: stTeams, about: stAbout }[SET.section];
  body.innerHTML = '';
  body.scrollTop = 0;
  f(body);
}

// Controles reutilizables -------------------------------------------------------------
const stSeg = (id, value, opts) => `<div class="seg st-seg" data-seg="${id}">${opts.map(([v, l]) => `<button data-v="${v}" class="${String(v) === String(value) ? 'active' : ''}">${l}</button>`).join('')}</div>`;
const stCheck = (id, on, label, hint = '') => `<label class="st-check"><input type="checkbox" data-chk="${id}" ${on ? 'checked' : ''}><span><b>${label}</b>${hint ? `<small>${hint}</small>` : ''}</span></label>`;
const stRow = (label, control, hint = '') => `<div class="st-row"><div class="st-lbl">${label}${hint ? `<small>${hint}</small>` : ''}</div><div class="st-ctl">${control}</div></div>`;

/** Conecta segmentos y casillas de una sección con su función de cambio. */
function stWire(body, onChange) {
  body.addEventListener('click', (e) => {
    const b = e.target.closest('.st-seg button');
    if (!b) return;
    const seg = b.closest('[data-seg]');
    $$('button', seg).forEach((x) => x.classList.toggle('active', x === b));
    onChange(seg.dataset.seg, b.dataset.v);
  });
  body.addEventListener('change', (e) => {
    const c = e.target.closest('[data-chk]');
    if (c) onChange(c.dataset.chk, c.checked);
  });
}

// ===================================================================== Cuentas y buzones
function stAccounts(body) {
  const mains = S.accounts.filter((a) => !a.owner);
  body.innerHTML = `
    <div class="st-head"><h3>Cuentas y buzones</h3>
      <button class="btn" id="stAddAcc">${icon('addaccount')} Agregar cuenta</button></div>
    ${stRow('Buzones nuevos que detecte Exchange', stSeg('mbxAuto', prefs.mbxAuto || 'ask', [['ask', 'Preguntar'], ['auto', 'Agregar solos'], ['never', 'No agregar']]),
      'Al arrancar y al agregar una cuenta de Exchange Server se consultan los buzones a los que tiene acceso. Los marcados como «Ignorado» no se agregan nunca.')}
    <div class="st-accs">${mains.map(stAccountCard).join('') || '<div class="mb-note">No hay cuentas.</div>'}</div>`;
  $('#stAddAcc', body).addEventListener('click', () => { SET.ov?._close(false); showAddAccount(); });
  stWire(body, (k, v) => { prefs[k] = v; savePrefs(); });
  body.addEventListener('click', stAccountsClick);
  mains.filter((a) => a.kind === 'ews').forEach((a) => stLoadDiscovered(a.id));
  if (SET.open) stOpenDetail(SET.open);
}

function stStatus(a) {
  const m = { connected: ['ok', 'Conectada'], connecting: ['', 'Conectando…'], needs_password: ['warn', 'Falta la contraseña'], error: ['err', 'Error'], disconnected: ['', 'Sin conexión'] }[a.status] || ['', a.status || ''];
  return `<span class="st-chip ${m[0]}" title="${esc(a.message || '')}">${m[1]}</span>`;
}

function stAccountCard(a) {
  const extras = S.accounts.filter((x) => x.owner === a.id);
  return `<div class="st-acc" data-accid="${a.id}">
    <div class="st-acc-head">
      ${avatarHtml({ name: a.label, email: a.email })}
      <div class="st-acc-main"><b>${esc(a.label)}</b><span>${esc(a.email)} · ${({ ews: 'Exchange Server', graph: 'Microsoft 365', imap: 'IMAP', pop3: 'POP3' })[a.kind] || a.kind}</span></div>
      ${stStatus(a)}
      <button class="btn sm" data-detail="${a.id}">Configurar</button>
    </div>
    <div class="st-detail" data-detail-of="${a.id}"></div>
    <div class="st-mbx ${a.kind === 'imap' || a.kind === 'pop3' ? 'hidden' : ''}">
      <div class="st-mbx-title">Buzones compartidos y delegados</div>
      <div class="st-mbx-list" data-mbx-of="${a.id}">${stMailboxRows(a, extras)}</div>
      <button class="link" data-addmbx="${a.id}">+ Agregar otro buzón por su dirección…</button>
    </div>
  </div>`;
}

/** Buzones agregados más los que ofrece Exchange (disponibles o ignorados). */
function stMailboxRows(a, extras) {
  const found = SET.discovered[a.id];
  const dismissed = mbxDismissed();
  const rows = extras.map((x) => `<div class="st-mrow">${icon('people')}
      <div class="st-acc-main"><b>${esc(x.label)}</b><span>${esc(x.email)}</span></div>
      ${stStatus(x)}<span class="st-chip ok">Agregado</span>
      <button class="btn sm" data-detail="${x.id}">Configurar</button>
      <button class="btn sm" data-rmmbx="${x.id}">Quitar</button></div>
      <div class="st-detail" data-detail-of="${x.id}"></div>`);
  if (found === undefined && a.kind === 'ews') rows.push('<div class="mb-note">Consultando a Exchange los buzones a los que tiene acceso…</div>');
  else if (found?.error) rows.push(`<div class="mb-note err">${esc(found.error)}</div>`);
  for (const m of (Array.isArray(found) ? found : [])) {
    if (extras.some((x) => x.email.toLowerCase() === m.email.toLowerCase())) continue;
    const ign = dismissed.has(m.email.toLowerCase());
    rows.push(`<div class="st-mrow ${ign ? 'ignored' : ''}">${icon('people')}
      <div class="st-acc-main"><b>${esc(m.name || m.email)}</b><span>${esc(m.email)}</span></div>
      <span class="st-chip ${ign ? '' : 'warn'}">${ign ? 'Ignorado' : 'Disponible'}</span>
      <button class="btn sm" data-addfound="${esc(m.email)}" data-name="${esc(m.name)}" data-owner="${a.id}">Agregar</button>
      <button class="btn sm" data-ignore="${esc(m.email)}" data-on="${ign ? '0' : '1'}">${ign ? 'No ignorar' : 'Ignorar'}</button></div>`);
  }
  if (a.kind === 'graph' && !extras.length) rows.push('<div class="mb-note">Microsoft 365 no informa de los buzones compartidos: agréguelos por su dirección.</div>');
  else if (Array.isArray(found) && !found.length && !extras.length) rows.push('<div class="mb-note">Exchange no ha asignado ningún buzón adicional a esta cuenta.</div>');
  return rows.join('');
}

async function stLoadDiscovered(accId) {
  if (SET.discovered[accId] !== undefined) return;
  const a = S.accounts.find((x) => x.id === accId);
  if (a?.status !== 'connected') { SET.discovered[accId] = { error: 'Conecte la cuenta para consultar sus buzones.' }; return stRefreshMbx(accId); }
  try { SET.discovered[accId] = await invoke('discover_mailboxes', { account: accId }); }
  catch (e) { SET.discovered[accId] = { error: String(e) }; }
  stRefreshMbx(accId);
}

function stRefreshMbx(accId) {
  const box = SET.ov && $(`[data-mbx-of="${accId}"]`, SET.ov);
  const a = S.accounts.find((x) => x.id === accId);
  if (box && a) box.innerHTML = stMailboxRows(a, S.accounts.filter((x) => x.owner === accId));
}

async function stAccountsClick(e) {
  const t = e.target.closest('button');
  if (!t) return;
  const d = t.dataset;
  if (d.detail) return stOpenDetail(d.detail, true);
  if (d.addmbx) { SET.ov?._close(false); return showAddMailbox(d.addmbx); }
  if (d.ignore) {
    const s = mbxDismissed();
    if (d.on === '1') s.add(d.ignore.toLowerCase()); else s.delete(d.ignore.toLowerCase());
    localStorage.setItem(MBX_DISMISSED, JSON.stringify([...s]));
    return stRefreshMbx(t.closest('[data-accid]').dataset.accid);
  }
  if (d.addfound) {
    t.disabled = true; t.textContent = 'Agregando…';
    try {
      await mbxAdd(d.owner, d.addfound, d.name);
      const s = mbxDismissed(); s.delete(d.addfound.toLowerCase()); localStorage.setItem(MBX_DISMISSED, JSON.stringify([...s]));
      toast(`Buzón ${d.name || d.addfound} agregado.`);
    } catch (err) { toast(String(err), true); }
    return stRefreshMbx(d.owner);
  }
  if (d.rmmbx) {
    const a = S.accounts.find((x) => x.id === d.rmmbx);
    const owner = a?.owner;
    if (a) await removeMailbox(a);
    return owner && stRefreshMbx(owner);
  }
}

/** Ficha de una cuenta o buzón: nombre, caché sin conexión, firma, datos de la caché y acciones. */
async function stOpenDetail(id, toggle = false) {
  const box = SET.ov && $(`[data-detail-of="${id}"]`, SET.ov);
  if (!box) return;
  if (toggle && box.innerHTML) { box.innerHTML = ''; SET.open = null; return; }
  $$('.st-detail', SET.ov).forEach((x) => (x.innerHTML = ''));
  SET.open = id;
  const a = S.accounts.find((x) => x.id === id);
  const info = await invoke('cache_info', { id }).catch(() => null);
  const step = Math.max(0, CACHE_STEPS.indexOf(a.cache_months));
  box.innerHTML = `<div class="st-card">
    <div class="field"><label>Nombre para mostrar</label><input type="text" class="dName" value="${esc(a.label)}"></div>
    <div class="field"><label>Correo para mantener sin conexión</label>
      <div class="slider-row"><input type="range" class="dMonths" min="0" max="${CACHE_STEPS.length - 1}" step="1" value="${step}">
      <span class="val dMonthsVal">${monthsLabel(a.cache_months)}</span></div>
      <span class="hint">El correo de este periodo se descarga a la caché local y se indexa para buscar sin conexión. El más antiguo se consulta en el servidor.</span></div>
    <div class="field"><label>Firma (texto)</label><textarea class="dSig">${esc(localStorage.getItem('sig:' + id) || '')}</textarea></div>
    ${info ? `<div class="kv">
      <div>Archivo de caché</div><div>${esc(info.path)}</div>
      <div>Tamaño en disco</div><div>${humanSize(info.size_bytes)}</div>
      <div>Mensajes en caché</div><div>${info.messages.toLocaleString('es-ES')}</div>
      <div>Indexados</div><div>${info.indexed.toLocaleString('es-ES')}</div>
      <div>Más antiguo</div><div>${info.oldest ? longDate(info.oldest) : '—'}</div>
      ${a.owner ? `<div>Se abre con</div><div>${esc(S.accounts.find((x) => x.id === a.owner)?.email || '')}</div>` : ''}
    </div>` : ''}
    <div class="st-actions">
      <button class="btn primary dSave">Guardar</button>
      <button class="btn dRebuild">Reconstruir caché</button>
      ${a.status === 'error' || a.status === 'needs_password' || a.status === 'disconnected' ? '<button class="btn dConnect">Conectar</button>' : ''}
      <span class="spacer"></span>
      <button class="btn dRemove">${a.owner ? 'Quitar buzón' : 'Quitar cuenta'}</button>
    </div></div>`;
  $('.dMonths', box).addEventListener('input', (e) => ($('.dMonthsVal', box).textContent = monthsLabel(CACHE_STEPS[+e.target.value])));
  $('.dSave', box).addEventListener('click', async (e) => {
    e.target.disabled = true;
    try {
      const view = await invoke('update_account', { id, settings: { display_name: $('.dName', box).value, cache_months: CACHE_STEPS[+$('.dMonths', box).value] } });
      localStorage.setItem('sig:' + id, $('.dSig', box).value);
      Object.assign(acc(id), view);
      renderTree();
      toast('Cuenta guardada.');
      renderSettings();
    } catch (err) { e.target.disabled = false; toast(String(err), true); }
  });
  $('.dRebuild', box).addEventListener('click', async () => {
    if (!(await confirmDialog('Reconstruir caché', 'Se vaciará la caché local y se volverá a descargar el correo. ¿Continuar?'))) return;
    await invoke('rebuild_cache', { id });
    toast('Reconstruyendo la caché…');
  });
  $('.dConnect', box)?.addEventListener('click', () => { SET.ov?._close(false); a.status === 'needs_password' ? askPassword(id) : reconnect(id); });
  $('.dRemove', box).addEventListener('click', async () => {
    if (a.owner) { await removeMailbox(a); return renderSettings(); }
    if (!(await confirmDialog('Quitar cuenta', `¿Quitar ${a.email} de este equipo? Se eliminará su caché local (no se borra nada del servidor)${S.accounts.some((x) => x.owner === id) ? ', y también sus buzones compartidos' : ''}.`, 'Quitar'))) return;
    await invoke('remove_account', { id });
    S.accounts.filter((x) => x.owner === id).forEach((x) => delete S.folders[x.id]);
    S.accounts = S.accounts.filter((x) => x.id !== id && x.owner !== id);
    delete S.folders[id];
    if (S.cur && !S.accounts.some((x) => x.id === S.cur.acc)) { S.cur = null; S.items = []; renderList(); renderEmptyReading(); }
    renderTree();
    if (!S.cur && S.accounts.length) loadFolders(S.accounts[0].id);
    SET.open = null;
    renderSettings();
  });
  box.scrollIntoView({ block: 'nearest' });
}

// ===================================================================== Ventanas y lectura
function stGeneral(body) {
  body.innerHTML = `<div class="st-head"><h3>Ventanas y lectura</h3></div>
    ${stRow('Al abrir Globex MailC, mostrar', `<select data-sel="startModule">${[['last', 'Lo último que usé'], ['today', 'Hoy'], ['mail', 'Correo'], ['calendar', 'Calendario'], ['contacts', 'Contactos'], ['tasks', 'Tareas'], ['whatsapp', 'WhatsApp'], ['teams', 'Teams']]
      .map(([v, l]) => `<option value="${v}" ${(prefs.startModule || 'last') === v ? 'selected' : ''}>${l}</option>`).join('')}</select>`)}
    ${stRow('Panel de lectura', stSeg('readingPane', prefs.readingPane, [['right', 'A la derecha'], ['bottom', 'Abajo'], ['off', 'Desactivado']]))}
    ${stRow('Marcar como leído', `<select data-sel="markReadDelay">${[[0, 'Al mostrarlo en el panel de lectura'], [1, 'Después de 1 segundo'], [5, 'Después de 5 segundos'], [-1, 'Nunca (a mano)']]
      .map(([v, l]) => `<option value="${v}" ${prefs.markReadDelay === v ? 'selected' : ''}>${l}</option>`).join('')}</select>`)}
    ${(() => {
      const [ws, we] = calWorkHours();
      const opts = (sel, from, to) => Array.from({ length: to - from + 1 }, (_, i) => from + i).map((h) => `<option value="${h}" ${h === sel ? 'selected' : ''}>${h}:00</option>`).join('');
      return stRow('Horario laboral del calendario', `<div class="slider-row"><select data-sel="calWorkStart">${opts(ws, 0, 12)}</select><span>a</span><select data-sel="calWorkEnd">${opts(we, 12, 24)}</select></div>`,
        'Fuera de este horario las horas se ven sombreadas; el calendario se abre en la hora de inicio y «Siguiente hueco libre» busca dentro de él.');
    })()}
    <div class="st-group">
      ${stCheck('folderPane', prefs.folderPane, 'Mostrar el panel de carpetas')}
      ${stCheck('preview', prefs.preview, 'Vista previa del mensaje en la lista', 'Primera línea del texto bajo el asunto.')}
      ${stCheck('grouping', prefs.grouping, 'Agrupar la lista por fecha', 'Hoy, Ayer, Esta semana…')}
      ${stCheck('confirmDelete', !!prefs.confirmDelete, 'Pedir confirmación al eliminar (Supr)', 'Mayús+Supr y Supr en Elementos eliminados siempre la piden.')}
      ${stCheck('authLocal', authLocalOn(), 'Comprobar SPF, DKIM y DMARC desde el equipo', 'En «Ver cabecera», si el servidor no dejó el resultado en la cabecera, Globex MailC lo comprueba consultando el DNS (registros SPF, claves DKIM y políticas DMARC del remitente) y descargando el mensaje original del servidor para verificar su firma. Cuenta también en la puntuación de spam. Desactivado, solo se usa lo que diga la cabecera.')}
    </div>
    <p class="hint">El tamaño y la posición de las ventanas, y si están maximizadas, se recuerdan al cerrarlas. Intro o doble clic abren un mensaje en su propia ventana.</p>`;
  const apply = (k, v) => {
    // Se guarda aparte: también la usan las ventanas de mensaje, que no tienen prefs
    if (k === 'authLocal') return localStorage.setItem('authLocal', v ? '1' : '0');
    if (k === 'calWorkStart' || k === 'calWorkEnd') {
      localStorage.setItem(k, v);
      if (PM.mod === 'calendar') renderCalendar();
      return;
    }
    prefs[k] = k === 'markReadDelay' ? +v : v;
    savePrefs();
    applyView();
    if (k === 'grouping' || k === 'preview') renderList();
  };
  stWire(body, apply);
  body.addEventListener('change', (e) => { const s = e.target.closest('[data-sel]'); if (s) apply(s.dataset.sel, s.value); });
}

// ===================================================================== Apariencia
function stAppearance(body) {
  const a = appearance();
  const custom = !ACCENTS.some(([c]) => c.toLowerCase() === a.accent.toLowerCase());
  body.innerHTML = `<div class="st-head"><h3>Apariencia</h3><button class="btn" id="stReset">Restablecer</button></div>
    ${stRow('Tema', stSeg('theme', a.theme, [['light', `${icon('sun')} Claro`], ['dark', '🌙 Oscuro'], ['system', 'Como Windows']]),
      'El cuerpo de los mensajes se muestra siempre sobre fondo blanco, como los envió el remitente.')}
    ${stRow('Color de acento', `<div class="st-swatches">${ACCENTS.map(([c, n]) => `<button class="st-sw ${c.toLowerCase() === a.accent.toLowerCase() ? 'on' : ''}" data-accent="${c}" title="${n}" style="--c:${c}"></button>`).join('')}
      <label class="st-sw custom ${custom ? 'on' : ''}" title="Otro color" style="--c:${custom ? a.accent : '#ffffff'}"><input type="color" id="stColor" value="${a.accent}">+</label></div>`)}
    ${stRow('Fuente', `<select id="stFont">${Object.entries(FONTS).map(([k, [n, css]]) => `<option value="${k}" ${a.font === k ? 'selected' : ''} style='font-family:${css}'>${n}</option>`).join('')}</select>`)}
    ${stRow('Tamaño', `<div class="slider-row"><input type="range" id="stZoom" min="0.8" max="1.5" step="0.05" value="${a.zoom}"><span class="val" id="stZoomVal">${Math.round(a.zoom * 100)} %</span></div>`,
      'Amplía o reduce toda la interfaz: texto, iconos y paneles.')}
    ${stRow('Densidad de la lista', stSeg('density', a.density, [['compact', 'Compacta'], ['normal', 'Normal'], ['roomy', 'Amplia']]))}
    <div class="st-preview">
      <div class="st-pv-head">Vista previa</div>
      <div class="msg unread">${avatarHtml({ name: 'Ana Ruiz', email: 'ana@ejemplo.es' })}<div class="m-body">
        <div class="m-line"><span class="m-from">Ana Ruiz</span><span class="m-icons">${icon('attach')}</span></div>
        <div class="m-line"><span class="m-subj">Presupuesto del proyecto</span><span class="m-date">12:39</span></div>
        <div class="m-prev">Te adjunto el presupuesto revisado con los cambios que comentamos…</div></div></div>
      <div class="msg selected">${avatarHtml({ name: 'Luis Gómez', email: 'luis@ejemplo.es' })}<div class="m-body">
        <div class="m-line"><span class="m-from">Luis Gómez</span><span class="m-icons"></span></div>
        <div class="m-line"><span class="m-subj">Reunión del lunes</span><span class="m-date">11:05</span></div>
        <div class="m-prev">¿Te viene bien a las diez?</div></div></div>
      <div style="display:flex;gap:8px;padding:10px 14px"><button class="btn primary">Botón principal</button><button class="btn">Botón</button></div>
    </div>`;
  stWire(body, (k, v) => saveAppearance({ [k]: v }));
  body.addEventListener('click', (e) => {
    const sw = e.target.closest('[data-accent]');
    if (!sw) return;
    saveAppearance({ accent: sw.dataset.accent });
    $$('.st-sw', body).forEach((x) => x.classList.toggle('on', x === sw));
  });
  $('#stColor', body).addEventListener('input', (e) => {
    saveAppearance({ accent: e.target.value });
    const c = e.target.closest('.st-sw'); c.style.setProperty('--c', e.target.value);
    $$('.st-sw', body).forEach((x) => x.classList.toggle('on', x === c));
  });
  $('#stFont', body).addEventListener('change', (e) => saveAppearance({ font: e.target.value }));
  const z = $('#stZoom', body);
  z.addEventListener('input', () => ($('#stZoomVal', body).textContent = Math.round(z.value * 100) + ' %'));
  z.addEventListener('change', () => saveAppearance({ zoom: +z.value }));
  $('#stReset', body).addEventListener('click', () => { localStorage.removeItem('appearance'); applyAppearance(); renderSettings(); });
}

// ===================================================================== Remitentes seguros
function stContent(body) {
  const p = contentPrefs();
  body.innerHTML = `<div class="st-head"><h3>Imágenes y remitentes seguros</h3></div>
    ${stRow('Descargar imágenes y contenido de internet', stSeg('mode', p.mode, [['ask', 'Preguntar siempre'], ['safe', 'Solo remitentes seguros'], ['always', 'Siempre']]),
      'Como en Outlook: descargar las imágenes avisa al remitente de que ha abierto el mensaje. Si no se descargan, el mensaje muestra el botón «Descargar contenido». Las imágenes incluidas en el propio mensaje se ven siempre.')}
    <div class="st-group">
      ${stCheck('contacts', p.contacts, 'Confiar en los remitentes de mis contactos')}
      ${stCheck('ownDomain', p.ownDomain, 'Confiar en los remitentes de mi organización', 'Mismo dominio que la cuenta o el buzón (por ejemplo, @globex.es).')}
    </div>
    <div class="st-safe-head"><b>Remitentes y dominios seguros</b><span class="st-safe-n"></span></div>
    <div class="st-safe-add">
      <input type="text" id="ssNew" placeholder="ana@ejemplo.com o @ejemplo.com (todo el dominio)" autocomplete="off">
      <button class="btn primary" id="ssAdd">Agregar</button>
    </div>
    <div class="st-safe-tools"><div class="pd-search">${icon('search')}<input type="text" id="ssFilter" placeholder="Buscar en la lista"></div>
      <button class="btn sm" id="ssImport">Importar…</button><button class="btn sm" id="ssExport">Exportar</button><button class="btn sm" id="ssClear">Vaciar la lista</button></div>
    <div class="st-safe-list"></div>
    <p class="hint">También puede agregarlos desde un mensaje: aviso «Agregar a remitentes seguros», o menú ⋯ del mensaje. La lista se guarda en este equipo.</p>`;
  stWire(body, (k, v) => saveContentPrefs({ [k]: v }));
  const list = $('.st-safe-list', body);
  const draw = () => {
    const f = $('#ssFilter', body).value.trim().toLowerCase();
    const all = safeSenders();
    const shown = all.filter((x) => !f || x.includes(f));
    $('.st-safe-n', body).textContent = all.length ? `${all.length} ${all.length === 1 ? 'entrada' : 'entradas'}` : '';
    list.innerHTML = shown.length
      ? shown.map((x) => `<div class="st-safe-row">${icon(x.startsWith('@') ? 'globe' : 'account')}<span>${esc(x)}</span>
          <small>${x.startsWith('@') ? 'Todo el dominio' : 'Remitente'}</small><button class="btn sm" data-ssdel="${esc(x)}">Quitar</button></div>`).join('')
      : `<div class="mb-note">${all.length ? 'Ninguna entrada coincide con la búsqueda.' : 'La lista está vacía.'}</div>`;
  };
  const add = () => {
    const raw = $('#ssNew', body).value;
    const parts = raw.split(/[;,\s]+/).filter(Boolean);
    const bad = parts.filter((x) => !addSafeSender(x));
    $('#ssNew', body).value = bad.join('; ');
    if (bad.length) toast(`No son direcciones ni dominios válidos: ${bad.join(', ')}`, true);
    draw();
  };
  $('#ssAdd', body).addEventListener('click', add);
  $('#ssNew', body).addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); add(); } });
  $('#ssFilter', body).addEventListener('input', draw);
  list.addEventListener('click', (e) => { const b = e.target.closest('[data-ssdel]'); if (b) { removeSafeSender(b.dataset.ssdel); draw(); } });
  $('#ssClear', body).addEventListener('click', async () => {
    if (!safeSenders().length || !(await confirmDialog('Vaciar la lista', '¿Quitar todos los remitentes y dominios seguros?', 'Vaciar'))) return;
    saveSafeSenders([]); draw();
  });
  $('#ssExport', body).addEventListener('click', () => {
    const txt = safeSenders().join('\r\n');
    navigator.clipboard.writeText(txt).then(() => toast('Lista copiada al portapapeles (una entrada por línea).')).catch(() => toast('No se pudo copiar.', true));
  });
  $('#ssImport', body).addEventListener('click', async () => {
    const res = await dialog('Importar remitentes seguros', `<p>Pegue direcciones o dominios, separados por líneas, comas o punto y coma (por ejemplo, la lista exportada de Outlook).</p>
      <textarea id="ssPaste" style="width:100%;height:180px"></textarea>`,
      [{ label: 'Importar', primary: true, onClick: (close, b, ov) => close($('#ssPaste', ov).value) }, { label: 'Cancelar', value: null }], 520);
    if (!res) return;
    const parts = res.split(/[\r\n;,\s]+/).filter(Boolean);
    const ok = parts.filter((x) => addSafeSender(x)).length;
    toast(`${ok} entrada(s) importada(s)${parts.length > ok ? `; ${parts.length - ok} no válida(s)` : ''}.`);
    draw();
  });
  draw();
}

// ===================================================================== Notificaciones
/** Casillas de avisos por cuenta; los buzones compartidos, debajo de su cuenta principal. */
function ntAccountsHtml() {
  const on = (id) => (prefs.notifyAccounts || {})[id] !== false;
  const row = (a, extra) => `<label class="st-check nt-acc ${extra ? 'nt-extra' : ''}" data-ntrow="${extra ? 'shared' : 'main'}">
      <input type="checkbox" data-ntacc="${esc(a.id)}" ${on(a.id) ? 'checked' : ''}>
      <span>${icon(extra ? 'people' : 'account')} ${esc(a.label || a.email)}${a.label && a.email && a.label !== a.email ? ` <small class="hint">${esc(a.email)}</small>` : ''}${extra ? ' <small class="hint">· compartido</small>' : ''}</span></label>`;
  const mains = S.accounts.filter((a) => !a.owner);
  const orphans = S.accounts.filter((a) => a.owner && !mains.some((m) => m.id === a.owner));
  const html = mains.map((m) => row(m, false) + S.accounts.filter((a) => a.owner === m.id).map((a) => row(a, true)).join('')).join('') + orphans.map((a) => row(a, true)).join('');
  return html || '<div class="hint">No hay cuentas.</div>';
}

/** Atenúa las casillas que no tienen efecto (aviso general o de compartidos desactivado). */
function ntRefresh(body) {
  const all = !!prefs.notifyMail;
  const shared = prefs.notifyShared !== false;
  $$('[data-ntrow]', body).forEach((r) => {
    const off = !all || (r.dataset.ntrow === 'shared' && !shared);
    r.classList.toggle('nt-off', off);
    $('input', r).disabled = off;
  });
}

function stNotify(body) {
  body.innerHTML = `<div class="st-head"><h3>Notificaciones</h3></div>
    <div class="st-group">
      ${stCheck('notifyMail', prefs.notifyMail, 'Correo nuevo en la Bandeja de entrada', 'Notificación de Windows con el remitente y el asunto. Si llegan más de 3 a la vez, un único aviso.')}
      ${S.accounts.some((a) => a.owner) ? stCheck('notifyShared', prefs.notifyShared !== false, 'Avisar de los buzones compartidos y delegados', 'Activa o desactiva a la vez los avisos de todos los buzones compartidos. Desactivado, no avisa ninguno aunque esté marcado abajo.') : ''}
    </div>
    <div class="st-sub">Avisos de correo por cuenta</div>
    <div class="st-group nt-accs">${ntAccountsHtml()}</div>
    <div class="st-sub">Otras notificaciones</div>
    <div class="st-group">
      ${stCheck('notifyWa', prefs.notifyWa, 'Mensajes de WhatsApp', 'Requiere haber abierto WhatsApp al menos una vez y tener activado «Cargar WhatsApp al iniciar».')}
      ${stCheck('notifyTeams', prefs.notifyTeams !== false, 'Mensajes de Teams', 'Igual: haber abierto Teams una vez y «Cargar Teams al iniciar».')}
    </div>
    <button class="btn" id="stTest">${icon('bell')} Probar notificación</button>
    <p class="hint">Si no aparece, compruebe en Windows: Configuración → Sistema → Notificaciones → Globex MailC. Con «No molestar» activado Windows no las muestra.</p>`;
  stWire(body, (k, v) => { prefs[k] = v; savePrefs(); applyView(); if (k === 'notifyMail' || k === 'notifyShared') ntRefresh(body); });
  // Casillas de cada cuenta (no pasan por stWire: no son preferencias sueltas)
  body.addEventListener('change', (e) => {
    const c = e.target.closest('[data-ntacc]');
    if (!c) return;
    e.stopPropagation();
    prefs.notifyAccounts = { ...(prefs.notifyAccounts || {}), [c.dataset.ntacc]: c.checked };
    if (c.checked) delete prefs.notifyAccounts[c.dataset.ntacc];
    savePrefs();
  }, true);
  ntRefresh(body);
  $('#stTest', body).addEventListener('click', () => invoke('show_notification', { title: 'Globex MailC', body: 'Las notificaciones funcionan correctamente.' }).catch((e) => toast(String(e), true)));
}

// ===================================================================== WhatsApp
function stWhatsapp(body) {
  body.innerHTML = `<div class="st-head"><h3>WhatsApp</h3></div>
    <div class="st-group">
      ${stCheck('waEnabled', prefs.waEnabled !== false, 'Mostrar el botón de WhatsApp en la barra lateral')}
      ${stCheck('waPreload', prefs.waPreload !== false, 'Cargar WhatsApp al iniciar', 'En segundo plano, para ver los chats sin leer en el botón y recibir los avisos sin abrirlo.')}
    </div>
    <div class="st-actions"><button class="btn" id="stWaReload">Recargar WhatsApp</button><button class="btn" id="stWaClose">Cerrar WhatsApp (liberar memoria)</button></div>
    <p class="hint">WhatsApp Web se vincula con el código QR del teléfono (WhatsApp → Ajustes → Dispositivos vinculados). Para desvincular este equipo, use el menú de WhatsApp (⋮ → Cerrar sesión) o hágalo desde el teléfono.</p>`;
  stWire(body, (k, v) => {
    prefs[k] = v; savePrefs(); applyView();
    if (k === 'waEnabled' && !v && PM.mod === 'whatsapp') setModule('mail');
  });
  $('#stWaReload', body).addEventListener('click', () => webCommand('whatsapp', 'reload'));
  $('#stWaClose', body).addEventListener('click', () => { SET.ov?._close(false); webCommand('whatsapp', 'close'); });
}

// ===================================================================== Teams
function stTeams(body) {
  body.innerHTML = `<div class="st-head"><h3>Microsoft Teams</h3></div>
    <div class="st-group">
      ${stCheck('teamsEnabled', prefs.teamsEnabled !== false, 'Mostrar el botón de Teams en la barra lateral')}
      ${stCheck('teamsPreload', prefs.teamsPreload !== false, 'Cargar Teams al iniciar', 'En segundo plano, para ver los mensajes sin leer en el botón y recibir los avisos sin abrirlo.')}
      ${stCheck('notifyTeams', prefs.notifyTeams !== false, 'Avisos de mensajes de Teams')}
    </div>
    <div class="st-actions"><button class="btn" id="stTmReload">Recargar Teams</button><button class="btn" id="stTmClose">Cerrar Teams (liberar memoria)</button></div>
    <p class="hint">Es Teams en su versión web (teams.microsoft.com), con su cuenta de Microsoft 365: inicie sesión la primera vez y la sesión se conserva. Chats, canales, reuniones, llamadas y compartir pantalla funcionan como en el navegador; la primera vez que use la cámara o el micrófono se le pedirá permiso. Para cerrar la sesión, use su foto de perfil → Cerrar sesión, dentro de Teams.</p>`;
  stWire(body, (k, v) => {
    prefs[k] = v; savePrefs(); applyView();
    if (k === 'teamsEnabled' && !v && PM.mod === 'teams') setModule('mail');
  });
  $('#stTmReload', body).addEventListener('click', () => webCommand('teams', 'reload'));
  $('#stTmClose', body).addEventListener('click', () => { SET.ov?._close(false); webCommand('teams', 'close'); });
}

// ===================================================================== Exportar reglas
function stRulesExport(body) {
  body.innerHTML = `<div class="st-head"><h3>Exportar reglas</h3></div>
    <p class="hint">Copia de seguridad de las reglas de todas las cuentas y buzones, incluida la lista de remitentes no deseados,
      en el archivo «Globex MailC - reglas.json». Recoge las condiciones, las acciones y la carpeta de destino de cada regla.</p>
    <div class="st-group">
      <div class="rx-box"><b>Exportación automática</b>
        <span>Cada vez que se crea, modifica, activa, desactiva o elimina una regla desde Globex MailC, la copia se guarda sola en la carpeta del programa.</span>
        <div class="rx-info" id="rxInfo">Comprobando…</div></div>
    </div>
    <div class="st-actions"><button class="btn primary" id="rxNow">${icon('sync')} Exportar ahora</button>
      <button class="btn" id="rxTo">Exportar a otra carpeta…</button>
      <button class="btn" id="rxOpen" disabled>Mostrar el archivo</button></div>`;
  const info = $('#rxInfo', body);
  let file = '';
  const refresh = async () => {
    const r = await invoke('rules_export_info').catch(() => null);
    if (!r) { info.textContent = ''; return; }
    file = r.file;
    if (!$('#rxOpen', body)) return; // ya se ha cambiado de sección
    $('#rxOpen', body).disabled = !file;
    info.innerHTML = file
      ? `Última copia: <b>${esc(new Date(r.modified * 1000).toLocaleString('es-ES'))}</b><br><span class="rx-path">${esc(file)}</span>`
      : `Todavía no hay copia. Se guardará en:<br><span class="rx-path">${esc(r.dir)}</span>`;
  };
  const run = async (btn, dir) => {
    btn.disabled = true;
    const old = btn.innerHTML;
    btn.textContent = 'Exportando…';
    try {
      const p = await invoke('export_rules', { dir: dir || null });
      toast(`Reglas exportadas en ${p}`);
      if (!dir) refresh();
    } catch (e) { toast(String(e), true); }
    btn.disabled = false; btn.innerHTML = old;
  };
  $('#rxNow', body).addEventListener('click', (e) => run(e.currentTarget));
  $('#rxTo', body).addEventListener('click', async (e) => {
    const btn = e.currentTarget;
    const d = await invoke('pick_folder', { title: 'Carpeta donde exportar las reglas', start: null }).catch(() => null);
    if (d) run(btn, d);
  });
  $('#rxOpen', body).addEventListener('click', () => file && invoke('reveal_path', { path: file }).catch((err) => toast(String(err), true)));
  refresh();
}

// ===================================================================== Escritura
function stWriting(body) {
  const on = (k) => localStorage.getItem(k) !== '0';
  body.innerHTML = `<div class="st-head"><h3>Escritura</h3></div>
    <div class="st-group">
      ${stCheck('spellCheck', on('spellCheck'), 'Revisar la ortografía mientras escribo', 'Subraya en rojo las palabras mal escritas. Botón derecho sobre una: sugerencias, «Ignorar todo» y «Agregar al diccionario». Usa el corrector de Windows en español; el texto no sale de este equipo.')}
      ${stCheck('autoEmoji', on('autoEmoji'), 'Cambiar emoticonos por emojis', 'Al escribir un emoticono y pulsar espacio o Intro: :) 🙂 · :D 😃 · ;) 😉 · :( 🙁 · :P 😛 · :O 😮 · :* 😘 · &lt;3 ❤️ · (y) 👍 · xD 😆. Ctrl+Z lo deshace.')}
      ${stCheck('eugenviar', on('eugenviar'), 'Mostrar el botón «Eugenviar»', 'Junto a «Enviar», en la ventana de mensaje nuevo: añade al final del mensaje un chiste de Eugenio al azar y lo envía. Los chistes van incluidos en la aplicación (funciona sin conexión). Se aplica a las ventanas que se abran a partir de ahora.')}
    </div>
    <div class="st-actions"><button class="btn" id="wrIgn">Olvidar las palabras ignoradas</button></div>
    <p class="hint" id="wrLang"></p>`;
  stWire(body, (k, v) => localStorage.setItem(k, v ? '1' : '0'));
  $('#wrIgn', body).addEventListener('click', () => { localStorage.removeItem('spellIgnore'); toast('Se volverán a marcar las palabras ignoradas.'); });
  invoke('spell_language').then((l) => { const el = $('#wrLang', body); if (el) el.textContent = `Idioma del corrector: ${l}. Las palabras agregadas al diccionario se guardan en el diccionario de Windows.`; })
    .catch((e) => { const el = $('#wrLang', body); if (el) el.textContent = String(e); });
}

// ===================================================================== GIF animados
function stGifs(body) {
  body.innerHTML = `<div class="st-head"><h3>GIF animados</h3></div>
    <p class="hint">Al escribir un correo, botón derecho en el texto → «Insertar GIF animado…» (o el botón «GIF» de la cinta).
      Los GIF se buscan en GIPHY y se incrustan en el mensaje, así que el destinatario los ve aunque bloquee las imágenes externas.
      En la ventana de GIF, la estrella guarda un GIF en favoritos; los últimos que inserte aparecen en «Recientes».</p>
    ${stRow('Clave de la API de GIPHY', `<div class="ar-key"><input type="password" id="gfKey" class="st-input" style="width:300px" placeholder="Pegue aquí la clave" autocomplete="off">
      <button class="btn" id="gfSave">Guardar</button><button class="btn" id="gfDel">Quitar</button></div><div class="hint" id="gfState"></div>`,
      'Gratuita: cree una cuenta en developers.giphy.com y pulse «Create an API Key» (tipo API). Se guarda cifrada en este equipo; a GIPHY solo se le envía el texto que se busca.')}
    <div class="st-actions"><button class="btn" id="gfOpen">Abrir developers.giphy.com</button></div>`;
  const state = $('#gfState', body);
  const refresh = () => invoke('gif_key_status').then((ok) => { state.textContent = ok ? 'Clave guardada.' : 'Sin clave: los GIF no se pueden buscar todavía.'; }).catch(() => {});
  $('#gfSave', body).addEventListener('click', async () => {
    const k = $('#gfKey', body).value.trim();
    if (!k) return toast('Pegue la clave de GIPHY.', true);
    await invoke('gif_set_key', { key: k }).then(() => toast('Clave de GIPHY guardada.')).catch((e) => toast(String(e), true));
    $('#gfKey', body).value = '';
    refresh();
  });
  $('#gfDel', body).addEventListener('click', async () => { await invoke('gif_set_key', { key: '' }).catch(() => {}); refresh(); });
  $('#gfOpen', body).addEventListener('click', () => invoke('open_url', { url: 'https://developers.giphy.com/dashboard/' }).catch((e) => toast(String(e), true)));
  refresh();
}

// ===================================================================== Acerca de
function stAbout(body) {
  body.innerHTML = `<div class="st-head"><h3>Acerca de</h3></div>
    <div class="st-about"><img src="app-icon.png" alt=""><div><b>Globex MailC <span id="stVer"></span></b>
      <p>Cliente de correo de escritorio para Microsoft Exchange Server (EWS) y Exchange Online / Microsoft 365 (Microsoft Graph).</p>
      <p class="hint">Rust · Tauri 2 · SQLite (caché sin conexión) · Tantivy (búsqueda de texto completo).</p></div></div>
    <div class="st-actions"><button class="btn" id="stKeys">${icon('help')} Métodos abreviados de teclado</button><button class="btn" id="stNews">${icon('sparkle')} Novedades</button></div>
    <div class="st-head" style="margin-top:22px"><h3>Actualizaciones</h3></div>
    <div class="st-group">
      ${stCheck('autoUpdate', prefs.autoUpdate !== false, 'Actualizar automáticamente al abrir la aplicación', 'Se busca primero en GitHub: si hay una versión más nueva, firmada por el proyecto, se instala sola y la aplicación se vuelve a abrir. Si no hay Internet, se usa la carpeta de abajo.')}
    </div>
    ${stRow('GitHub', '<span class="hint" id="stGhInfo">Comprobando…</span> <button class="link" id="stGhOpen">Ver las versiones publicadas</button>')}
    ${stRow('Carpeta de los instaladores (sin Internet)', `<div class="upd-path"><input type="text" id="stUpdPath" class="st-input" value="${esc(updatePath())}" spellcheck="false" placeholder="${esc(UPDATE_DEFAULT_PATH)}"><button class="btn" id="stUpdBrowse">Examinar…</button><button class="btn" id="stUpdSave">Guardar</button><button class="btn" id="stUpdReset" title="Volver a ${esc(UPDATE_DEFAULT_PATH)}">Predeterminada</button></div>`,
      'Escriba la ruta o elíjala con «Examinar…». Carpeta de red con «Globex MailC_&lt;versión&gt;_x64-setup.exe» (si hay varios, se usa el de versión más alta), o la ruta del instalador. También vale una ruta UNC (\\\\servidor\\carpeta).')}
    <div class="st-actions"><button class="btn" id="stUpdNow">${icon('sync')} Buscar ahora</button><span class="hint" id="stUpdInfo"></span></div>`;
  $('#stKeys', body).addEventListener('click', showShortcuts);
  $('#stNews', body).addEventListener('click', () => showChangelog());
  stWire(body, (k, v) => { prefs[k] = v; savePrefs(); });
  const info = $('#stUpdInfo', body);
  const refresh = () => invoke('check_update', { source: updatePath() })
    .then((r) => { info.textContent = `Instalada: ${r.current}${r.available ? ` · Publicada: ${r.available}` : ''}${r.update ? ' (se actualizará)' : ''}`; })
    .catch((e) => { info.textContent = String(e); });
  invoke('app_version').then((v) => { $('#stVer', body).textContent = v; }).catch(() => {});
  const pathEl = $('#stUpdPath', body);
  const setPath = (v) => {
    pathEl.value = (v || '').trim() || UPDATE_DEFAULT_PATH;
    prefs.updatePath = pathEl.value; savePrefs();
    info.textContent = 'Comprobando…'; refresh();
  };
  pathEl.addEventListener('change', () => setPath(pathEl.value));
  pathEl.addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); setPath(pathEl.value); toast('Ruta de actualización guardada.'); } });
  $('#stUpdSave', body).addEventListener('click', () => { setPath(pathEl.value); toast('Ruta de actualización guardada.'); });
  $('#stUpdReset', body).addEventListener('click', () => setPath(UPDATE_DEFAULT_PATH));
  $('#stUpdBrowse', body).addEventListener('click', async () => {
    const p = await invoke('pick_folder', { title: 'Carpeta de los instaladores de Globex MailC', start: pathEl.value.trim() || null }).catch(() => null);
    if (p) { setPath(p); toast('Ruta de actualización guardada.'); }
  });
  $('#stUpdNow', body).addEventListener('click', () => { SET.ov?._close(false); checkForUpdates(true); });
  info.textContent = 'Comprobando…';
  refresh();
  const gh = $('#stGhInfo', body);
  invoke('gh_check_update')
    .then((r) => { gh.textContent = `Instalada: ${r.current}${r.available ? ` · Publicada: ${r.available}` : ''} · ${r.update ? 'se actualizará' : r.note}`; })
    .catch((e) => { gh.textContent = String(e); });
  $('#stGhOpen', body).addEventListener('click', () => invoke('open_url', { url: GITHUB_RELEASES }).catch((e) => toast(String(e), true)));
}
