// Ventana principal de Globex MailC.
const PAGE = 200;
const CACHE_STEPS = [1, 3, 6, 12, 24, 36, 60, 0];

const S = {
  accounts: [],
  folders: {},
  cur: null,               // { acc, folder, kind }
  filter: 'all',
  search: null,            // { query, scope, server }
  items: [],
  totalCached: 0,
  serverTotal: 0,
  cutoff: null,
  online: { offset: 0, more: false, loading: false, shown: false },
  selected: new Set(),
  anchor: null,
  message: null,
  progress: {},
  readTimer: null,
  listToken: 0,
  readToken: 0,
  filters: {},
};
const prefs = Object.assign(
  { readingPane: 'right', folderPane: true, preview: true, grouping: true, notifyMail: true, notifyWa: true, notifyTeams: true, notifyShared: true, confirmDelete: false,
    startModule: 'last', mbxAuto: 'ask', waEnabled: true, waPreload: true, teamsEnabled: true, teamsPreload: true, autoUpdate: true, markReadDelay: 1, foldersWidth: 260, listWidth: 440, listHeight: 0 },
  JSON.parse(localStorage.getItem('prefs') || '{}'),
);
const expanded = JSON.parse(localStorage.getItem('expanded') || '{}');
const savePrefs = () => localStorage.setItem('prefs', JSON.stringify(prefs));
const saveExpanded = () => localStorage.setItem('expanded', JSON.stringify(expanded));

const acc = (id) => S.accounts.find((a) => a.id === id);
const folderOf = (accId, fid) => (S.folders[accId] || []).find((f) => f.id === fid);
const selectedItems = () => S.items.filter((m) => S.selected.has(m.id));

// ================================================================== interfaz fija
function setupChrome() {
  $('#searchIcon').outerHTML = icon('search');
  $('#searchClear').innerHTML = icon('close');
  $('#hdrSync').innerHTML = icon('sync');
  $('#hdrSettings').innerHTML = icon('settings');
  $('#railMail').innerHTML = icon('mail');
  $('#railAdd').innerHTML = icon('addaccount');
  $('#railSettings').innerHTML = icon('settings');

  const labels = {
    new: ['newmail', 'Correo nuevo'], delete: ['trash', 'Eliminar'], archive: ['archive', 'Archivar'], move: ['move', 'Mover a'],
    reply: ['reply', 'Responder'], reply_all: ['replyall', 'Responder a todos'], forward: ['forward', 'Reenviar'], toAgenda: ['calendar', 'Crear cita / tarea'],
    toggleRead: ['read', 'Leído / No leído'], flag: ['flag', 'Marcar'], sync: ['sync', 'Enviar y recibir'],
    paneRight: ['layoutright', 'Panel de lectura: derecha'], paneBottom: ['layoutbottom', 'Abajo'], paneOff: ['layoutoff', 'Desactivado'],
    toggleFolders: ['folderpane', 'Panel de carpetas'], togglePreview: ['preview', 'Vista previa del mensaje'],
    toggleGroup: ['group', 'Agrupar por fecha'], syncFolder: ['inbox', 'Actualizar carpeta'],
    rules: ['rules', 'Reglas'], publi: ['publi', 'PubliDetector'], spamclean: ['spamclean', 'SpamCleaner'],autoreply: ['sparkle', 'Respuestas propuestas'],
    notifyMail: ['bell', 'Avisos de correo'], notifyWa: ['bell', 'Avisos de WhatsApp'], notifyTeams: ['bell', 'Avisos de Teams'],
    settings: ['database', 'Configuración de caché y cuentas'], shortcuts: ['help', 'Métodos abreviados'], changelog: ['sparkle', 'Novedades'], wishes: ['star', 'Lista de deseos'], about: ['mail', 'Acerca de'],
    helpdoc: ['help', 'Ayuda'], update: ['sync', 'Buscar actualizaciones'],
  };
  $$('[data-cmd]').forEach((b) => {
    const [ic, text] = labels[b.dataset.cmd] || ['folder', b.dataset.cmd];
    b.innerHTML = `${icon(ic)}<span>${esc(text)}</span>`;
    b.addEventListener('click', () => command(b.dataset.cmd));
  });
  $$('.ribbon .tab').forEach((t) => t.addEventListener('click', () => {
    $$('.ribbon .tab').forEach((x) => x.classList.toggle('active', x === t));
    $$('.ribbon .row').forEach((r) => r.classList.toggle('active', r.dataset.row === t.dataset.tab));
  }));
  $$('.pivot').forEach((p) => p.addEventListener('click', () => {
    S.filter = p.dataset.filter;
    $$('.pivot').forEach((x) => x.classList.toggle('active', x === p));
    if (S.search) clearSearch(); else loadList(true);
  }));
  $('#hdrSync').addEventListener('click', () => command('sync'));
  $('#sortBtn').addEventListener('click', (e) => showSortMenu(e));
  // Rueda dentada (arriba y en la barra lateral): configuración, actualizar, ayuda
  const gearMenu = (x, y) => showMenu(x, y, [
    { icon: 'settings', label: 'Configuración…', action: () => showSettings() },
    { icon: 'account', label: 'Cuentas y buzones…', action: () => showSettings('accounts') },
    { icon: 'sun', label: 'Apariencia…', action: () => showSettings('appearance') },
    { icon: 'addaccount', label: 'Agregar cuenta…', action: showAddAccount },
    '-',
    { icon: 'sync', label: 'Buscar actualizaciones e instalar', action: () => { toast('Buscando actualizaciones…'); checkForUpdates(true); } },
    '-',
    { icon: 'help', label: 'Ayuda: qué hace cada función', action: () => showHelp() },
    { icon: 'sparkle', label: 'Novedades', action: () => showChangelog() },
    { icon: 'star', label: 'Lista de deseos: pedir una mejora…', action: () => showWishes() },
    { icon: 'help', label: 'Métodos abreviados de teclado', action: showShortcuts },
    { icon: 'mail', label: 'Acerca de Globex MailC', action: showAbout },
  ]);
  $('#hdrSettings').addEventListener('click', (e) => {
    const r = e.currentTarget.getBoundingClientRect();
    gearMenu(r.right - 260, r.bottom + 4);
  });
  $('#railAdd').addEventListener('click', (e) => {
    if (!S.accounts.some((a) => !a.owner)) return showAddAccount();
    const r = e.currentTarget.getBoundingClientRect();
    showMenu(r.right + 4, r.top, [
      { icon: 'addaccount', label: 'Agregar cuenta…', action: showAddAccount },
      { icon: 'people', label: 'Agregar buzón compartido o delegado…', action: () => showAddMailbox() },
    ]);
  });
  $('#railSettings').addEventListener('click', (e) => {
    const r = e.currentTarget.getBoundingClientRect();
    gearMenu(r.right + 4, Math.max(8, r.bottom - 330));
  });

  // Búsqueda
  const input = $('#search');
  let st;
  input.addEventListener('input', () => {
    $('#searchBox').classList.toggle('has-text', !!input.value);
    clearTimeout(st);
    if (PM.mod !== 'mail') { st = setTimeout(() => pimSearch(input.value.trim()), 220); return; }
    if (!input.value.trim() && !filtersActive()) { if (S.search) clearSearch(); return; }
    st = setTimeout(() => runSearch(false), 280);
  });
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && PM.mod !== 'mail') { clearTimeout(st); pimSearch(input.value.trim()); return; }
    if (e.key === 'Enter') { clearTimeout(st); runSearch(false); }
    if (e.key === 'Escape') clearSearch();
  });
  $('#searchClear').addEventListener('click', clearSearch);
  $('#searchFilters').innerHTML = icon('filter');
  $('#searchFilters').addEventListener('click', showSearchFilters);
  $('#list .list-head').insertAdjacentHTML('afterend', '<div id="searchChips" class="s-chips hidden"></div>');
  $('#searchChips').addEventListener('click', onChipClick);
  $('#scope').addEventListener('change', () => S.search && runSearch(S.search.server));
  // «Buscar en el servidor»: sin tocarlo, se busca en lo guardado en el equipo; esto pregunta al Exchange
  $('#searchServer .ss-i').innerHTML = icon('cloud');
  $('#searchServer').addEventListener('click', () => {
    if (PM.mod !== 'mail') return toast('La búsqueda en el servidor es para el correo.');
    if (!input.value.trim() && !filtersActive()) { input.focus(); return toast('Escriba primero qué quiere buscar.'); }
    clearTimeout(st);
    runSearch(true);
  });

  // Lista de mensajes
  const list = $('#messages');
  list.addEventListener('scroll', () => {
    if (list.scrollTop + list.clientHeight >= list.scrollHeight - 300) loadMore();
  });
  list.addEventListener('click', onListClick);
  list.addEventListener('dblclick', (e) => {
    const row = e.target.closest('.msg');
    if (row) openWindow(row.dataset.id);
  });
  list.addEventListener('contextmenu', onListContext);
  list.addEventListener('dragstart', (e) => {
    const row = e.target.closest('.msg');
    if (!row) return;
    if (!S.selected.has(row.dataset.id)) selectOnly(row.dataset.id);
    const ids = [...S.selected];
    e.dataTransfer.setData('application/x-mailc', JSON.stringify({ account: S.cur.acc, folder: S.cur.folder, ids }));
    e.dataTransfer.effectAllowed = 'move';
  });
  list.addEventListener('keydown', onListKey);

  setupSplitters();
  applyView();
}

function setupSplitters() {
  $$('.splitter').forEach((sp) => {
    sp.addEventListener('mousedown', (e) => {
      e.preventDefault();
      const which = sp.dataset.split;
      const target = which === 'folders' ? $('#folders') : $('#list');
      const vertical = which === 'list' && prefs.readingPane === 'bottom';
      const start = vertical ? e.clientY : e.clientX;
      const size = vertical ? target.offsetHeight : target.offsetWidth;
      const move = (ev) => {
        const d = (vertical ? ev.clientY : ev.clientX) - start;
        const v = Math.max(160, size + d);
        if (vertical) { target.style.height = v + 'px'; prefs.listHeight = v; } else {
          target.style.width = v + 'px';
          if (which === 'folders') prefs.foldersWidth = v; else prefs.listWidth = v;
        }
      };
      const up = () => { removeEventListener('mousemove', move); removeEventListener('mouseup', up); savePrefs(); };
      addEventListener('mousemove', move);
      addEventListener('mouseup', up);
    });
  });
}

function applyView() {
  const c = $('#content');
  c.className = prefs.readingPane === 'bottom' ? 'bottom' : prefs.readingPane === 'off' ? 'off' : '';
  $('#folders').style.display = prefs.folderPane ? '' : 'none';
  $('[data-split=folders]').style.display = prefs.folderPane ? '' : 'none';
  $('#folders').style.width = prefs.foldersWidth + 'px';
  const l = $('#list');
  l.style.width = prefs.readingPane === 'right' ? prefs.listWidth + 'px' : '';
  l.style.height = prefs.readingPane === 'bottom' && prefs.listHeight ? prefs.listHeight + 'px' : '';
  $('#messages').classList.toggle('no-preview', !prefs.preview);
  const on = (cmd, v) => $$(`[data-cmd=${cmd}]`).forEach((b) => b.classList.toggle('on', v));
  on('paneRight', prefs.readingPane === 'right');
  on('paneBottom', prefs.readingPane === 'bottom');
  on('paneOff', prefs.readingPane === 'off');
  on('toggleFolders', prefs.folderPane);
  on('togglePreview', prefs.preview);
  on('toggleGroup', prefs.grouping);
  on('notifyMail', prefs.notifyMail);
  on('notifyWa', prefs.notifyWa);
  on('notifyTeams', prefs.notifyTeams);
  $('#railWa')?.classList.toggle('hidden', prefs.waEnabled === false);
  $('#railTeams')?.classList.toggle('hidden', prefs.teamsEnabled === false);
}

function updateCommands() {
  const n = S.selected.size;
  $$('[data-sel]').forEach((b) => (b.disabled = b.dataset.sel === 'one' ? n !== 1 : n === 0));
}

// ================================================================== cuentas y carpetas
async function loadAccounts() {
  S.accounts = await invoke('list_accounts');
  renderTree();
  if (!S.accounts.length) {
    renderEmptyReading('Agregue una cuenta para empezar', 'Exchange Server (EWS) o Exchange Online / Microsoft 365');
    setTimeout(showAddAccount, 200);
    return;
  }
  for (const a of S.accounts) await loadFolders(a.id);
}

const folderTimers = {};
function scheduleFolders(id) {
  clearTimeout(folderTimers[id]);
  folderTimers[id] = setTimeout(() => loadFolders(id), 250);
}

async function loadFolders(id) {
  try {
    S.folders[id] = await invoke('get_folders', { account: id });
  } catch { S.folders[id] = []; }
  renderTree();
  if (!S.cur && S.folders[id].length) {
    const inbox = S.folders[id].find((f) => f.kind === 'inbox') || S.folders[id][0];
    selectFolder(id, inbox.id);
  }
  updateStatus();
}

const KIND_ORDER = { inbox: 0, drafts: 1, sent: 2, deleted: 3, junk: 4, archive: 5, outbox: 6 };
function sortedChildren(list, parent) {
  return list
    .filter((f) => (f.parent_id || null) === parent)
    .sort((a, b) => (KIND_ORDER[a.kind] ?? 99) - (KIND_ORDER[b.kind] ?? 99) || a.name.localeCompare(b.name, 'es'));
}

// ------------------------------------------------------------------ Favoritos
// Carpetas de cualquier cuenta o buzón, arriba del panel de carpetas (como en Outlook).
let favorites = JSON.parse(localStorage.getItem('favorites') || '[]');
const saveFavorites = () => localStorage.setItem('favorites', JSON.stringify(favorites));
const isFavorite = (acc, fid) => favorites.some((x) => x.acc === acc && x.fid === fid);

function toggleFavorite(acc, fid) {
  const name = folderOf(acc, fid)?.name || 'La carpeta';
  if (isFavorite(acc, fid)) {
    favorites = favorites.filter((x) => !(x.acc === acc && x.fid === fid));
    toast(`«${name}» quitada de Favoritos.`);
  } else {
    favorites.push({ acc, fid });
    expanded['acc:__fav'] = true;
    saveExpanded();
    toast(`«${name}» agregada a Favoritos.`);
  }
  saveFavorites();
  renderTree();
}

function moveFavorite(acc, fid, delta) {
  const i = favorites.findIndex((x) => x.acc === acc && x.fid === fid);
  const j = i + delta;
  if (i < 0 || j < 0 || j >= favorites.length) return;
  [favorites[i], favorites[j]] = [favorites[j], favorites[i]];
  saveFavorites();
  renderTree();
}

function renderFavorites() {
  // Cuentas que ya no existen: fuera. Carpetas aún no cargadas o desaparecidas: no se muestran
  const before = favorites.length;
  favorites = favorites.filter((x) => S.accounts.some((a) => a.id === x.acc));
  if (favorites.length !== before) saveFavorites();
  const collapsed = expanded['acc:__fav'] === false;
  const many = S.accounts.length > 1;
  const rows = favorites.map((x) => {
    const f = folderOf(x.acc, x.fid);
    if (!f) return '';
    const sel = S.cur && S.cur.acc === x.acc && S.cur.folder === f.id;
    const muted = f.kind === 'drafts' || f.kind === 'outbox';
    const n = muted ? f.total : f.unread;
    const bold = f.unread > 0 && !['drafts', 'outbox', 'deleted', 'junk', 'sent'].includes(f.kind);
    const acc = S.accounts.find((a) => a.id === x.acc);
    return `<div class="f-item fav-item ${sel ? 'selected' : ''} ${bold ? 'unread' : ''}" data-acc="${x.acc}" data-fid="${esc(f.id)}" data-fav="1" style="padding-left:6px"
        title="${esc(f.name)}${acc ? ' — ' + esc(acc.label || acc.email) : ''}">
        <span class="caret"></span>${icon(KIND_ICON[f.kind] || 'folder')}
        <span class="name">${esc(f.name)}${many && acc ? `<small>${esc(acc.label || acc.email)}</small>` : ''}</span>${n ? `<span class="count ${muted ? 'muted' : ''}">${n}</span>` : ''}</div>`;
  }).join('');
  return `<div class="acc fav ${collapsed ? 'collapsed' : ''}" data-acc="__fav">
      <div class="acc-head" data-acc-toggle="__fav"><span class="caret">${icon('chevdown')}</span>${icon('star')}<span class="name">Favoritos</span></div>
      <div class="acc-tree">${rows || '<div class="fav-empty">Clic derecho en una carpeta → <b>Agregar a Favoritos</b></div>'}</div></div>`;
}

function renderTree() {
  const root = $('#folders');
  let html = S.accounts.length ? renderFavorites() : '';
  for (const a of S.accounts) {
    const folders = S.folders[a.id] || [];
    const collapsed = expanded['acc:' + a.id] === false;
    let msg = '';
    if (a.status === 'connecting') msg = `<div class="acc-msg">Conectando…</div>`;
    else if (a.status === 'needs_password') msg = `<div class="acc-msg">Se necesita la contraseña. <a data-pw="${a.id}">Conectar</a></div>`;
    else if (a.status === 'error') msg = `<div class="acc-msg err">${esc(a.message)} <a data-retry="${a.id}">Reintentar</a></div>`;
    else if (a.status === 'disconnected' && !folders.length) msg = `<div class="acc-msg">Sin conexión</div>`;
    const own = a.owner && S.accounts.find((x) => x.id === a.owner);
    const tip = own ? `Buzón ${a.email}, abierto con la cuenta ${own.email}` : a.email;
    html += `<div class="acc ${collapsed ? 'collapsed' : ''} ${a.owner ? 'extra' : ''}" data-acc="${a.id}">
      <div class="acc-head f-acc" data-acc-toggle="${a.id}" draggable="true" title="Arrastre para cambiar el orden"><span class="caret">${icon('chevdown')}</span>${icon(a.owner ? 'people' : 'account')}
        <span class="name" title="${esc(tip)}">${esc(a.label)}</span>${a.owner ? '<span class="acc-tag" title="Buzón compartido o delegado">compartido</span>' : ''}</div>${msg}
      <div class="acc-tree">${renderFolders(a.id, folders, null, 0)}</div></div>`;
  }
  root.innerHTML = html;
  root.onclick = (e) => {
    const t = e.target.closest('[data-acc-toggle]');
    if (t) { const id = t.dataset.accToggle; expanded['acc:' + id] = expanded['acc:' + id] === false; saveExpanded(); renderTree(); return; }
    const pw = e.target.closest('[data-pw]');
    if (pw) { askPassword(pw.dataset.pw); return; }
    const rt = e.target.closest('[data-retry]');
    if (rt) { reconnect(rt.dataset.retry); return; }
    const caret = e.target.closest('.f-item .caret');
    const it = e.target.closest('.f-item');
    if (!it) return;
    if (caret && it.dataset.haschildren) { expanded[it.dataset.fid] = it.classList.contains('closed'); saveExpanded(); renderTree(); return; }
    selectFolder(it.dataset.acc, it.dataset.fid);
  };
  root.oncontextmenu = (e) => {
    const head = e.target.closest('.acc-head');
    if (head) { e.preventDefault(); const a = S.accounts.find((x) => x.id === head.dataset.accToggle); return a && accountMenu(e, a); }
    const it = e.target.closest('.f-item');
    if (!it) return;
    e.preventDefault();
    const { acc, fid } = it.dataset;
    const fav = isFavorite(acc, fid);
    const favItems = [{ icon: 'star', label: fav ? 'Quitar de Favoritos' : 'Agregar a Favoritos', action: () => toggleFavorite(acc, fid) }];
    if (it.dataset.fav) {
      const i = favorites.findIndex((x) => x.acc === acc && x.fid === fid);
      if (i > 0) favItems.push({ icon: 'arrowup', label: 'Subir en Favoritos', action: () => moveFavorite(acc, fid, -1) });
      if (i < favorites.length - 1) favItems.push({ icon: 'arrowdown', label: 'Bajar en Favoritos', action: () => moveFavorite(acc, fid, 1) });
    }
    showMenu(e.clientX, e.clientY, [
      ...favItems,
      '-',
      { icon: 'sync', label: 'Actualizar carpeta', action: () => invoke('set_active_folder', { account: it.dataset.acc, folder: it.dataset.fid }) },
      { icon: 'read', label: 'Marcar todo como leído', action: () => markFolderRead(it.dataset.acc, it.dataset.fid) },
      { icon: 'plus', label: 'Nueva subcarpeta…', action: () => newFolderDialog(it.dataset.acc, it.dataset.fid) },
      '-',
      { icon: 'rules', label: 'Reglas…', action: () => showRules(it.dataset.acc) },
    ]);
  };
  setupAccountDrag(root);
  $$('.f-item', root).forEach((el) => {
    el.addEventListener('dragover', (e) => {
      if (!e.dataTransfer.types.includes('application/x-mailc')) return;
      e.preventDefault();
      el.classList.add('drop');
    });
    el.addEventListener('dragleave', () => el.classList.remove('drop'));
    el.addEventListener('drop', (e) => {
      el.classList.remove('drop');
      const data = JSON.parse(e.dataTransfer.getData('application/x-mailc') || 'null');
      if (!data || data.account !== el.dataset.acc || data.folder === el.dataset.fid) { if (data) toast('Solo se puede mover dentro de la misma cuenta.', true); return; }
      e.preventDefault();
      moveTo(data.ids, el.dataset.fid);
    });
  });
}

/** Ordenar las cuentas y los buzones arrastrando su cabecera en el panel de carpetas. */
function setupAccountDrag(root) {
  const ACC = 'application/x-mailc-acc';
  const clear = () => $$('.f-acc', root).forEach((h) => h.classList.remove('drag-over', 'below', 'dragging'));
  $$('.f-acc', root).forEach((h) => {
    h.addEventListener('dragstart', (e) => {
      e.dataTransfer.setData(ACC, h.dataset.accToggle);
      e.dataTransfer.effectAllowed = 'move';
      h.classList.add('dragging');
    });
    h.addEventListener('dragend', clear);
    h.addEventListener('dragover', (e) => {
      if (!e.dataTransfer.types.includes(ACC)) return;
      e.preventDefault();
      const r = h.getBoundingClientRect();
      $$('.f-acc', root).forEach((x) => x !== h && x.classList.remove('drag-over', 'below'));
      h.classList.add('drag-over');
      h.classList.toggle('below', e.clientY > r.top + r.height / 2);
    });
    h.addEventListener('dragleave', () => h.classList.remove('drag-over', 'below'));
    h.addEventListener('drop', (e) => {
      const from = e.dataTransfer.getData(ACC);
      if (!from) return;
      e.preventDefault();
      const below = h.classList.contains('below');
      clear();
      const to = h.dataset.accToggle;
      if (from === to) return;
      const ids = S.accounts.map((a) => a.id).filter((id) => id !== from);
      ids.splice(ids.indexOf(to) + (below ? 1 : 0), 0, from);
      S.accounts.sort((a, b) => ids.indexOf(a.id) - ids.indexOf(b.id));
      renderTree();
      invoke('reorder_accounts', { ids }).catch((x) => toast(String(x), true));
    });
  });
}

function renderFolders(accId, list, parent, depth) {
  return sortedChildren(list, parent).map((f) => {
    const kids = list.some((x) => x.parent_id === f.id);
    const open = expanded[f.id] === true;
    const sel = S.cur && S.cur.acc === accId && S.cur.folder === f.id;
    const muted = f.kind === 'drafts' || f.kind === 'outbox';
    const n = muted ? f.total : f.unread;
    const bold = f.unread > 0 && !['drafts', 'outbox', 'deleted', 'junk', 'sent'].includes(f.kind);
    return `<div class="f-item ${sel ? 'selected' : ''} ${kids && !open ? 'closed' : ''} ${bold ? 'unread' : ''}"
        data-acc="${accId}" data-fid="${esc(f.id)}" ${kids ? 'data-haschildren="1"' : ''} style="padding-left:${6 + depth * 14}px">
        <span class="caret">${kids ? icon('chevdown') : ''}</span>${icon(KIND_ICON[f.kind] || 'folder')}
        <span class="name">${esc(f.name)}</span>${n ? `<span class="count ${muted ? 'muted' : ''}">${n}</span>` : ''}</div>` +
      (kids && open ? renderFolders(accId, list, f.id, depth + 1) : '');
  }).join('');
}

function selectFolder(accId, fid) {
  const f = folderOf(accId, fid);
  S.cur = { acc: accId, folder: fid, kind: f?.kind || 'folder' };
  // Desplegar los antecesores
  let p = f?.parent_id;
  while (p) { expanded[p] = true; p = folderOf(accId, p)?.parent_id; }
  if (S.search) { S.search = null; $('#search').value = ''; $('#searchBox').classList.remove('has-text'); }
  $('#listTitle').textContent = f?.name || '';
  S.sort = sortFor(accId, fid);
  renderSortButton();
  renderTree();
  invoke('set_active_folder', { account: accId, folder: fid }).catch(() => {});
  loadList(true);
}

// ================================================================== lista
async function loadList(reset, keep = false) {
  if (!S.cur) return;
  if (S.search) return runSearch(S.search.server, true);
  const token = ++S.listToken;
  const limit = keep ? Math.max(PAGE, S.items.filter((m) => !m.online).length) : PAGE;
  if (reset) {
    S.items = []; S.selected.clear(); S.anchor = null; S.online = { offset: 0, more: false, loading: false, shown: false };
    $('#messages').scrollTop = 0;
    renderEmptyReading();
  }
  const r = await invoke('list_messages', { account: S.cur.acc, folder: S.cur.folder, filter: S.filter, offset: 0, limit, sort: (S.sort || DEFAULT_SORT).by, dir: (S.sort || DEFAULT_SORT).dir }).catch((e) => { toast(String(e), true); return null; });
  if (!r || token !== S.listToken) return;
  const onlineItems = keep ? S.items.filter((m) => m.online) : [];
  S.items = r.items.concat(onlineItems);
  S.totalCached = r.total_cached;
  S.serverTotal = r.server_total;
  S.cutoff = r.cutoff;
  for (const id of [...S.selected]) if (!S.items.some((m) => m.id === id)) S.selected.delete(id);
  renderList();
  updateStatus();
  refreshOpenVerb();
}

/** Tras responder o reenviar el mensaje abierto, su aviso «Respondió a este mensaje…» aparece sin volver a abrirlo. */
function refreshOpenVerb() {
  const m = S.message;
  const it = m && S.items.find((x) => x.id === m.id);
  if (!it || (it.verb || 0) === (m.verb || 0)) return;
  m.verb = it.verb;
  m.verb_time = Math.floor(Date.now() / 1000);
  const box = $('#reading');
  box.querySelector('.r-verb')?.remove();
  box.querySelector('.r-head')?.insertAdjacentHTML('afterend', verbBanner(m));
}

async function loadMore() {
  if (S.search || !S.cur) return;
  const cached = S.items.filter((m) => !m.online).length;
  if (cached < S.totalCached && !S.loadingMore) {
    S.loadingMore = true;
    const token = S.listToken;
    const r = await invoke('list_messages', { account: S.cur.acc, folder: S.cur.folder, filter: S.filter, offset: cached, limit: PAGE, sort: (S.sort || DEFAULT_SORT).by, dir: (S.sort || DEFAULT_SORT).dir }).catch(() => null);
    S.loadingMore = false;
    if (!r || token !== S.listToken) return;
    const known = new Set(S.items.map((m) => m.id));
    S.items = S.items.concat(r.items.filter((m) => !known.has(m.id)));
    renderList();
  } else if (S.online.shown && S.online.more) {
    loadOlder();
  }
}

async function loadOlder() {
  if (S.online.loading || !S.cur) return;
  S.online.loading = true;
  S.online.shown = true;
  renderList();
  const token = S.listToken;
  try {
    const items = await invoke('list_older', { account: S.cur.acc, folder: S.cur.folder, offset: S.online.offset, limit: 50 });
    if (token !== S.listToken) return;
    S.online.offset += items.length;
    S.online.more = items.length === 50;
    const known = new Set(S.items.map((m) => m.id));
    S.items = S.items.concat(items.filter((m) => !known.has(m.id)));
  } catch (e) { toast(String(e), true); S.online.more = false; }
  S.online.loading = false;
  renderList();
}

function rowHtml(m) {
  // En Enviados, Borradores y Bandeja de salida se muestra el destinatario (el remitente es uno mismo)
  const out = isOutgoingMsg(m);
  const who = out ? { name: m.to || '', email: m.to || '' } : m.sender;
  const cls = ['msg', m.is_read ? '' : 'unread', m.flagged ? 'flagged' : '', S.selected.has(m.id) ? 'selected' : '', m.online ? 'online' : ''].join(' ');
  const icons = verbIcon(m) + (m.importance === 'high' ? `<span class="red">${icon('important')}</span>` : '') +
    (m.has_attachments ? icon('attach') : '') + (m.flagged ? `<span class="red">${icon('flagfill')}</span>` : '');
  return `<div class="${cls}" data-id="${esc(m.id)}" draggable="true">
    ${avatarHtml(who)}
    <div class="m-body">
      <div class="m-line"><span class="m-from" title="${esc(out ? 'Para: ' + (m.to || '') : (m.sender?.email || ''))}">${esc(out ? (m.to || '(sin destinatarios)') : (display(m.sender) || '(sin remitente)'))}</span><span class="m-icons">${icons}</span></div>
      <div class="m-line"><span class="m-subj">${esc(m.subject || '(sin asunto)')}</span><span class="m-date">${esc((S.sort?.by === 'size' && m.size) ? humanSize(m.size) : shortDate(m.received))}</span></div>
      <div class="m-prev">${S.search?.scope === 'all' && !m.online ? `<span class="td-acc">${esc(folderOf(S.cur.acc, m.folder_id)?.name || '')}</span>` : ''}${esc(m.preview)}</div>
    </div>
    <div class="hover-actions">
      <button data-ha="delete" title="Eliminar">${icon('trash')}</button>
      <button data-ha="read" title="${m.is_read ? 'Marcar como no leído' : 'Marcar como leído'}">${icon(m.is_read ? 'unread' : 'read')}</button>
      <button data-ha="flag" title="Marcar">${icon(m.flagged ? 'flagfill' : 'flag')}</button>
    </div></div>`;
}

function renderList() {
  const el = $('#messages');
  const top = el.scrollTop;
  let html = '';
  let last = null;
  for (const m of S.items) {
    if (prefs.grouping && (!S.search || (S.sort || DEFAULT_SORT).by !== 'date')) {
      const g = groupFor(m);
      if (g !== last) { html += `<div class="group">${g}</div>`; last = g; }
    }
    html += rowHtml(m);
  }
  if (!S.items.length) {
    html = S.search
      ? `<div class="empty">${icon('search')}<div class="big">No se encontraron resultados</div><div>en la caché local</div></div>`
      : `<div class="empty">${icon('inbox')}<div class="big">Todo listo</div><div>No hay elementos en esta vista.</div></div>`;
  }
  html += footerHtml();
  el.innerHTML = html;
  el.scrollTop = top;
  const foot = $('.list-foot a', el);
  if (foot) foot.addEventListener('click', foot.dataset.act === 'server' ? () => runSearch(true) : loadOlder);
  updateCommands();
}

function footerHtml() {
  if (S.search) {
    if (S.search.server) return `<div class="list-foot">${S.items.length} resultado(s) del servidor.</div>`;
    return `<div class="list-foot">${S.items.length} resultado(s) en la caché local.<br>
      ¿No encuentra lo que busca? <a data-act="server">Buscar en el servidor</a></div>`;
  }
  const cached = S.items.filter((m) => !m.online).length;
  if (cached < S.totalCached) return '';
  if (S.online.loading) return `<div class="list-foot">Cargando elementos del servidor…</div>`;
  if (S.filter === 'all' && S.cutoff && S.serverTotal > S.totalCached && (!S.online.shown || S.online.more)) {
    const since = new Date(S.cutoff * 1000).toLocaleDateString('es-ES');
    return `<div class="list-foot">La caché contiene el correo desde el ${since}.<br>
      <a data-act="older">Hay más elementos en esta carpeta en el servidor. Haga clic aquí para verlos.</a></div>`;
  }
  return '';
}

function patchRow(id) {
  const m = S.items.find((x) => x.id === id);
  const el = $(`.msg[data-id="${CSS.escape(id)}"]`);
  if (m && el) el.outerHTML = rowHtml(m);
}

// ---------------------------------------------------------------- selección
function selectOnly(id) {
  S.selected = new Set([id]);
  S.anchor = id;
  $$('.msg').forEach((el) => el.classList.toggle('selected', el.dataset.id === id));
  onSelectionChanged();
}

function onListClick(e) {
  const row = e.target.closest('.msg');
  if (!row) return;
  const id = row.dataset.id;
  const ha = e.target.closest('[data-ha]');
  if (ha) {
    e.stopPropagation();
    const m = S.items.find((x) => x.id === id);
    if (ha.dataset.ha === 'delete') doDelete([m]);
    if (ha.dataset.ha === 'read') setRead([m], !m.is_read);
    if (ha.dataset.ha === 'flag') toggleFlag([m]);
    return;
  }
  if (e.ctrlKey || e.metaKey) {
    S.selected.has(id) ? S.selected.delete(id) : S.selected.add(id);
    S.anchor = id;
  } else if (e.shiftKey && S.anchor) {
    const ids = S.items.map((m) => m.id);
    const [a, b] = [ids.indexOf(S.anchor), ids.indexOf(id)].sort((x, y) => x - y);
    S.selected = new Set(ids.slice(a, b + 1));
  } else {
    S.selected = new Set([id]);
    S.anchor = id;
  }
  $$('.msg').forEach((el) => el.classList.toggle('selected', S.selected.has(el.dataset.id)));
  onSelectionChanged();
}

function onListKey(e) {
  if (!['ArrowDown', 'ArrowUp', 'Home', 'End', 'Enter'].includes(e.key) && !(e.key === 'a' && e.ctrlKey)) return;
  e.preventDefault();
  if (e.key === 'a') { S.selected = new Set(S.items.map((m) => m.id)); renderList(); onSelectionChanged(); return; }
  if (e.key === 'Enter') { if (S.selected.size === 1) openWindow([...S.selected][0]); return; }
  const ids = S.items.map((m) => m.id);
  if (!ids.length) return;
  let i = ids.indexOf(S.anchor);
  if (e.key === 'ArrowDown') i = Math.min(ids.length - 1, i + 1);
  if (e.key === 'ArrowUp') i = Math.max(0, i - 1);
  if (e.key === 'Home') i = 0;
  if (e.key === 'End') i = ids.length - 1;
  selectOnly(ids[i]);
  $(`.msg[data-id="${CSS.escape(ids[i])}"]`)?.scrollIntoView({ block: 'nearest' });
}

function onSelectionChanged() {
  updateCommands();
  clearTimeout(S.readTimer);
  const sel = selectedItems();
  if (sel.length !== 1) {
    S.message = null;
    renderEmptyReading(sel.length ? `${sel.length} elementos seleccionados` : undefined);
    return;
  }
  if (prefs.readingPane === 'off') return;
  showMessage(sel[0]);
}

async function showMessage(summary) {
  const token = ++S.readToken;
  const accId = S.cur.acc;
  $('#reading').innerHTML = '<div class="loading-bar"></div>';
  try {
    const msg = await invoke('get_message', { account: accId, id: summary.id });
    if (token !== S.readToken) return;
    S.message = msg;
    // Respondido / reenviado que la lista aún no conocía: se marca ya en la fila
    if (msg.verb && summary.verb !== msg.verb) { summary.verb = msg.verb; patchRow(summary.id); }
    renderMessage($('#reading'), msg, {
      account: accId,
      canPopout: true,
      onReply: (mode) => compose(mode, msg.id),
      onAction: (a) => messageAction(a, [summary]),
      onAttachment: (att, save) => handleAttachment(accId, msg, att, save),
      onRespond: (r) => respondMeeting(accId, msg, r),
    });
    if (!summary.is_read && prefs.markReadDelay >= 0) {
      S.readTimer = setTimeout(() => {
        if (S.selected.size === 1 && S.selected.has(summary.id) && !summary.is_read) setRead([summary], true);
      }, prefs.markReadDelay * 1000);
    }
  } catch (e) {
    if (token !== S.readToken) return;
    renderEmptyReading('No se pudo abrir el mensaje', String(e));
  }
}

function renderEmptyReading(title = 'Seleccione un elemento para leerlo', sub = 'No hay nada seleccionado') {
  $('#reading').innerHTML = `<div class="empty">${icon('mail')}<div class="big">${esc(title)}</div><div>${esc(sub)}</div></div>`;
}

// ================================================================== búsqueda
// Filtros de la búsqueda avanzada (además de los operadores que se escriban en el cuadro)
const FILTER_LABELS = {
  from: 'De', to: 'Para', subject: 'Asunto', body: 'Contiene', attachment: 'Adjunto', dateFrom: 'Desde', dateTo: 'Hasta',
  hasAtt: 'Con adjuntos', unread: 'No leídos', flagged: 'Marcados', important: 'Importancia alta',
};
const filtersActive = () => Object.values(S.filters).some(Boolean);

function searchQuery() {
  const f = S.filters;
  // De/Para: de «Nombre <correo>» basta la dirección
  const addr = (s) => splitAddressList(s).map((x) => (x.match(/<([^>]+)>/) || [])[1] || x).join(' ');
  const day = (s, plus) => (s ? Math.floor(addDays(fromYmd(s), plus).getTime() / 1000) : null);
  return {
    text: $('#search').value.trim(),
    from: addr(f.from), to: addr(f.to), subject: f.subject || '', body: f.body || '', attachment: f.attachment || '',
    date_from: day(f.dateFrom, 0), date_to: day(f.dateTo, 1),
    has_attachments: !!f.hasAtt, unread: !!f.unread, flagged: !!f.flagged, important: !!f.important,
    folder: $('#scope').value === 'folder' ? S.cur.folder : null,
  };
}

async function runSearch(server, keepSel = false) {
  if (!S.cur) return;
  const query = searchQuery();
  if (!query.text && !filtersActive()) { if (S.search) clearSearch(); return; }
  const scope = $('#scope').value;
  S.search = { query: query.text, scope, server };
  const token = ++S.listToken;
  if (!keepSel) { S.selected.clear(); renderEmptyReading(); }
  $('#listTitle').textContent = server ? `Resultados en el servidor` : `Resultados de la búsqueda`;
  $('#listLoading').classList.remove('hidden');
  $('#searchServer').classList.toggle('busy', !!server);
  renderFilterChips();
  try {
    const items = server
      ? await invoke('search_server', { account: S.cur.acc, query })
      : await invoke('search', { account: S.cur.acc, query });
    if (token !== S.listToken) return;
    S.items = items;
    if ((S.sort || DEFAULT_SORT).by !== 'date' || (S.sort || DEFAULT_SORT).dir !== 'desc') sortClientSide(S.items);
  } catch (e) {
    if (token !== S.listToken) return;
    S.items = [];
    toast(String(e), true);
  } finally {
    if (token === S.listToken) $('#searchServer').classList.remove('busy');
    $('#listLoading').classList.add('hidden');
  }
  renderList();
  updateStatus();
}

function renderFilterChips() {
  const box = $('#searchChips');
  if (!box) return;
  const f = S.filters;
  const fmt = (k, v) => (k === 'dateFrom' || k === 'dateTo' ? fromYmd(v).toLocaleDateString('es-ES') : v);
  const chips = Object.entries(f).filter(([, v]) => v).map(([k, v]) =>
    `<span class="s-chip">${esc(FILTER_LABELS[k])}${v === true ? '' : `: <b>${esc(fmt(k, v))}</b>`}<button data-rmfilter="${k}" title="Quitar este filtro">${icon('close')}</button></span>`);
  box.innerHTML = chips.length ? `${icon('filter')}${chips.join('')}<a data-editfilters>Modificar</a><a data-clearfilters>Quitar filtros</a>` : '';
  box.classList.toggle('hidden', !chips.length);
  $('#searchFilters').classList.toggle('on', chips.length > 0);
}

function onChipClick(e) {
  const rm = e.target.closest('[data-rmfilter]');
  if (rm) { delete S.filters[rm.dataset.rmfilter]; renderFilterChips(); return runSearch(false); }
  if (e.target.closest('[data-clearfilters]')) { S.filters = {}; renderFilterChips(); return runSearch(false); }
  if (e.target.closest('[data-editfilters]')) return showSearchFilters();
}

function showSearchFilters() {
  if ($('.sfilters')) return $('.sfilters').remove();
  if (PM.mod !== 'mail') return;
  const f = S.filters;
  const box = document.createElement('div');
  box.className = 'sfilters';
  const chk = (id, k) => `<label class="check"><input type="checkbox" id="${id}" ${f[k] ? 'checked' : ''}> ${FILTER_LABELS[k]}</label>`;
  box.innerHTML = `<div class="sf-grid">
      <label>De</label><div class="sf-ac"><input type="text" id="sfFrom" value="${esc(f.from || '')}" placeholder="Nombre o dirección del remitente" autocomplete="off"></div>
      <label>Para / CC</label><div class="sf-ac"><input type="text" id="sfTo" value="${esc(f.to || '')}" placeholder="Nombre o dirección de un destinatario" autocomplete="off"></div>
      <label>Asunto</label><input type="text" id="sfSubject" value="${esc(f.subject || '')}">
      <label>Contiene</label><input type="text" id="sfBody" value="${esc(f.body || '')}" placeholder="Palabras del texto del mensaje">
      <label>Adjunto</label><input type="text" id="sfAtt" value="${esc(f.attachment || '')}" placeholder="Nombre del archivo adjunto">
      <label>Fecha</label><div class="sf-dates">
        <select id="sfRange"><option value="">Cualquier fecha</option><option value="today">Hoy</option><option value="yesterday">Ayer</option>
          <option value="week">Últimos 7 días</option><option value="month">Últimos 30 días</option><option value="thismonth">Este mes</option>
          <option value="lastmonth">El mes pasado</option><option value="year">Este año</option><option value="custom">Intervalo…</option></select>
        <input type="date" id="sfFromD" value="${esc(f.dateFrom || '')}" title="Desde"><span>–</span><input type="date" id="sfToD" value="${esc(f.dateTo || '')}" title="Hasta"></div>
      <label>Buscar en</label><select id="sfScope"><option value="folder">Carpeta actual</option><option value="all">Todo el buzón</option></select>
      <span></span><div class="sf-checks">${chk('sfHasAtt', 'hasAtt')}${chk('sfUnread', 'unread')}${chk('sfFlagged', 'flagged')}${chk('sfImportant', 'important')}</div>
    </div>
    <div class="sf-foot"><span class="hint">También puede escribir en el cuadro: <b>de:</b> <b>para:</b> <b>asunto:</b> <b>desde:</b>2026-01-01
      <b>hasta:</b> <b>tiene:adjunto</b> <b>es:noleido</b> y "frases exactas".</span>
      <button class="btn" id="sfClear">Borrar</button><button class="btn primary" id="sfGo">Buscar</button></div>`;
  document.body.appendChild(box);
  const r = $('#searchBox').getBoundingClientRect();
  box.style.left = Math.max(8, Math.min(r.left, innerWidth - box.offsetWidth - 8)) + 'px';
  box.style.top = r.bottom + 4 + 'px';
  $('#sfScope', box).value = $('#scope').value;
  attachAutocomplete($('#sfFrom', box), $('#sfFrom', box).parentNode);
  attachAutocomplete($('#sfTo', box), $('#sfTo', box).parentNode);
  const setRange = (v) => {
    const t = startOfDay(new Date());
    const set = (a, b) => { $('#sfFromD', box).value = a ? ymd(a) : ''; $('#sfToD', box).value = b ? ymd(b) : ''; };
    if (v === 'today') set(t, t);
    if (v === 'yesterday') set(addDays(t, -1), addDays(t, -1));
    if (v === 'week') set(addDays(t, -6), t);
    if (v === 'month') set(addDays(t, -29), t);
    if (v === 'thismonth') set(new Date(t.getFullYear(), t.getMonth(), 1), t);
    if (v === 'lastmonth') set(new Date(t.getFullYear(), t.getMonth() - 1, 1), new Date(t.getFullYear(), t.getMonth(), 0));
    if (v === 'year') set(new Date(t.getFullYear(), 0, 1), t);
    if (v === '') set(null, null);
  };
  $('#sfRange', box).addEventListener('change', (e) => { setRange(e.target.value); if (e.target.value === 'custom') $('#sfFromD', box).focus(); });
  ['#sfFromD', '#sfToD'].forEach((id) => $(id, box).addEventListener('change', () => ($('#sfRange', box).value = 'custom')));
  if (f.dateFrom || f.dateTo) $('#sfRange', box).value = 'custom';
  const go = () => {
    const v = (id) => $(id, box).value.trim();
    S.filters = {
      from: v('#sfFrom').replace(/[;,\s]+$/, ''), to: v('#sfTo').replace(/[;,\s]+$/, ''), subject: v('#sfSubject'), body: v('#sfBody'), attachment: v('#sfAtt'),
      dateFrom: v('#sfFromD'), dateTo: v('#sfToD'),
      hasAtt: $('#sfHasAtt', box).checked, unread: $('#sfUnread', box).checked, flagged: $('#sfFlagged', box).checked, important: $('#sfImportant', box).checked,
    };
    for (const k of Object.keys(S.filters)) if (!S.filters[k]) delete S.filters[k];
    if (S.filters.dateFrom && S.filters.dateTo && S.filters.dateFrom > S.filters.dateTo) return toast('La fecha «desde» es posterior a la fecha «hasta».', true);
    $('#scope').value = $('#sfScope', box).value;
    box.remove();
    renderFilterChips();
    if (!filtersActive() && !$('#search').value.trim()) return clearSearch();
    runSearch(false);
  };
  $('#sfGo', box).addEventListener('click', go);
  $('#sfClear', box).addEventListener('click', () => {
    $$('input[type=text], input[type=date]', box).forEach((i) => (i.value = ''));
    $$('input[type=checkbox]', box).forEach((i) => (i.checked = false));
    $('#sfRange', box).value = '';
  });
  box.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && e.target.tagName === 'INPUT') { e.preventDefault(); go(); }
    if (e.key === 'Escape') { e.stopPropagation(); box.remove(); }
  });
  const outside = (e) => {
    if (!box.isConnected) return document.removeEventListener('mousedown', outside);
    if (!box.contains(e.target) && !e.target.closest('#searchFilters')) { box.remove(); document.removeEventListener('mousedown', outside); }
  };
  document.addEventListener('mousedown', outside);
  setTimeout(() => $('#sfFrom', box).focus(), 30);
}
function clearSearch() {
  $('#search').value = '';
  $('#searchBox').classList.remove('has-text');
  if (PM.mod !== 'mail') return pimSearch('');
  S.filters = {};
  renderFilterChips();
  if (!S.search) return;
  S.search = null;
  if (S.cur) $('#listTitle').textContent = folderOf(S.cur.acc, S.cur.folder)?.name || '';
  loadList(true);
}

// ================================================================== acciones
function command(cmd) {
  const sel = selectedItems();
  switch (cmd) {
    case 'new': return compose('new');
    case 'delete': return doDelete(sel);
    case 'archive': return messageAction('archive', sel);
    case 'move': return messageAction('move', sel);
    case 'reply': case 'reply_all': case 'forward':
      if (sel.length === 1) compose(cmd, sel[0].id);
      return;
    case 'toAgenda': return sel.length === 1 && S.cur && mailToAgenda(S.cur.acc, sel[0]);
    case 'toggleRead': return sel.length && setRead(sel, sel.some((m) => !m.is_read));
    case 'flag': return toggleFlag(sel);
    case 'sync': toast('Enviando y recibiendo…'); return invoke('sync_now', { id: null });
    case 'syncFolder': return S.cur && invoke('set_active_folder', { account: S.cur.acc, folder: S.cur.folder });
    case 'paneRight': prefs.readingPane = 'right'; break;
    case 'paneBottom': prefs.readingPane = 'bottom'; break;
    case 'paneOff': prefs.readingPane = 'off'; break;
    case 'toggleFolders': prefs.folderPane = !prefs.folderPane; break;
    case 'togglePreview': prefs.preview = !prefs.preview; break;
    case 'toggleGroup': prefs.grouping = !prefs.grouping; renderList(); break;
    case 'notifyMail': prefs.notifyMail = !prefs.notifyMail; toast(prefs.notifyMail ? 'Avisos de correo nuevo activados.' : 'Avisos de correo nuevo desactivados.'); break;
    case 'notifyWa': prefs.notifyWa = !prefs.notifyWa; toast(prefs.notifyWa ? 'Avisos de WhatsApp activados.' : 'Avisos de WhatsApp desactivados.'); break;
    case 'notifyTeams': prefs.notifyTeams = !prefs.notifyTeams; toast(prefs.notifyTeams ? 'Avisos de Teams activados.' : 'Avisos de Teams desactivados.'); break;
    case 'settings': return showSettings();
    case 'rules': return showRules();
    case 'publi': return showPubliDetector();
    case 'spamclean': return showSpamCleaner();
    case 'autoreply': return showAutoReplies();
    case 'shortcuts': return showShortcuts();
    case 'about': return showAbout();
    case 'changelog': return showChangelog();
    case 'wishes': return showWishes();
    case 'helpdoc': return showHelp();
    case 'update': toast('Buscando actualizaciones…'); return checkForUpdates(true);
  }
  savePrefs();
  applyView();
}

function messageAction(a, items) {
  switch (a) {
    case 'delete': return doDelete(items);
    case 'unread': return setRead(items, false);
    case 'read': return setRead(items, true);
    case 'flag': return toggleFlag(items);
    case 'window': return items.length === 1 && openWindow(items[0].id);
    case 'archive':
      if (!items.length) return;
      removeFromList(items);
      return invoke('archive_messages', { account: S.cur.acc, ids: items.map((m) => m.id) })
        .then(() => toast(`Archivado: ${items.length} elemento(s).`))
        .catch((e) => { toast(String(e), true); loadList(false, true); });
    case 'move':
      if (!items.length) return;
      return pickFolder(S.cur.acc).then((dest) => dest && dest !== S.cur.folder && moveTo(items.map((m) => m.id), dest));
  }
}

function removeFromList(items) {
  const ids = new Set(items.map((m) => m.id));
  const order = S.items.map((m) => m.id);
  const first = order.findIndex((id) => ids.has(id));
  S.items = S.items.filter((m) => !ids.has(m.id));
  S.totalCached = Math.max(0, S.totalCached - items.filter((m) => !m.online).length);
  S.selected.clear();
  const next = S.items[Math.min(first, S.items.length - 1)];
  renderList();
  if (next) selectOnly(next.id); else renderEmptyReading();
}

/** Supr: a Elementos eliminados. Mayús+Supr (hard) o Supr dentro de Elementos eliminados: borrado definitivo, con confirmación. */
async function doDelete(items, hard = false) {
  if (!items.length || !S.cur) return;
  const folder = S.cur.folder;
  const acc = S.cur.acc;
  const inDeleted = folderOf(acc, folder)?.kind === 'deleted';
  if (!hard && !inDeleted && prefs.confirmDelete) {
    const n = items.length;
    if (!(await confirmDialog('Eliminar', `¿Mover ${n === 1 ? 'este elemento' : `estos ${n} elementos`} a Elementos eliminados?`, 'Eliminar'))) return;
  }
  if (hard || inDeleted) {
    const n = items.length;
    const ok = await confirmDialog('Eliminar definitivamente',
      `¿Eliminar definitivamente ${n === 1 ? 'este elemento' : `estos ${n} elementos`}? No pasará${n === 1 ? '' : 'n'} por Elementos eliminados y no se podrá${n === 1 ? '' : 'n'} recuperar desde aquí.`, 'Eliminar definitivamente');
    if (!ok) return;
  }
  removeFromList(items);
  const toDeleted = !hard && !inDeleted;
  invoke('delete_messages', { account: acc, ids: items.map((m) => m.id), folder, hard: hard || inDeleted })
    .then(() => toast(toDeleted ? `Movido a Elementos eliminados: ${items.length} elemento(s).` : `Eliminado definitivamente: ${items.length} elemento(s).`))
    .catch((e) => { toast(String(e), true); loadList(false, true); });
}

function moveTo(ids, dest) {
  const items = S.items.filter((m) => ids.includes(m.id));
  removeFromList(items);
  const name = folderOf(S.cur.acc, dest)?.name || '';
  invoke('move_messages', { account: S.cur.acc, ids, dest })
    .then(() => toast(`Movido a ${name}: ${ids.length} elemento(s).`))
    .catch((e) => { toast(String(e), true); loadList(false, true); });
}

function setRead(items, read) {
  const changed = items.filter((m) => m.is_read !== read);
  if (!changed.length) return;
  changed.forEach((m) => { m.is_read = read; patchRow(m.id); });
  const f = folderOf(S.cur.acc, S.cur.folder);
  if (f && !S.search) { f.unread = Math.max(0, f.unread + (read ? -changed.length : changed.length)); renderTree(); updateStatus(); }
  invoke('set_read', { account: S.cur.acc, ids: changed.map((m) => m.id), read }).catch((e) => toast(String(e), true));
}

function toggleFlag(items) {
  if (!items.length) return;
  const flagged = !items.every((m) => m.flagged);
  items.forEach((m) => { m.flagged = flagged; patchRow(m.id); });
  if (S.message && items.some((m) => m.id === S.message.id)) { S.message.flagged = flagged; }
  invoke('set_flag', { account: S.cur.acc, ids: items.map((m) => m.id), flagged }).catch((e) => toast(String(e), true));
}

async function markFolderRead(accId, fid) {
  const r = await invoke('list_messages', { account: accId, folder: fid, filter: 'unread', offset: 0, limit: 5000 });
  if (!r.items.length) return toast('No hay elementos sin leer en la caché.');
  await invoke('set_read', { account: accId, ids: r.items.map((m) => m.id), read: true });
  toast(`${r.items.length} mensaje(s) marcados como leídos.`);
  if (S.cur?.folder === fid) loadList(false, true);
}

function compose(mode, messageId = null, to = null) {
  const account = S.cur?.acc || S.accounts[0]?.id;
  if (!account) return showAddAccount();
  invoke('open_compose', { mode, account, message: messageId, to }).catch((e) => toast(String(e), true));
}

function openWindow(id) {
  const m = S.items.find((x) => x.id === id);
  if (!m || !S.cur) return;
  invoke('open_message_window', { account: S.cur.acc, message: id, subject: m.subject || '' }).catch((e) => toast(String(e), true));
  if (!m.is_read) setRead([m], true);
}

function onListContext(e) {
  const row = e.target.closest('.msg');
  if (!row) return;
  e.preventDefault();
  if (!S.selected.has(row.dataset.id)) selectOnly(row.dataset.id);
  const items = selectedItems();
  const one = items.length === 1;
  showMenu(e.clientX, e.clientY, [
    { icon: 'reply', label: 'Responder', action: () => command('reply'), disabled: !one },
    { icon: 'replyall', label: 'Responder a todos', action: () => command('reply_all'), disabled: !one },
    { icon: 'forward', label: 'Reenviar', action: () => command('forward'), disabled: !one },
    '-',
    { icon: 'read', label: 'Marcar como leído', action: () => setRead(items, true) },
    { icon: 'unread', label: 'Marcar como no leído', action: () => setRead(items, false) },
    { icon: 'flag', label: 'Marcar / quitar marca', action: () => toggleFlag(items) },
    '-',
    { icon: 'move', label: 'Mover a…', action: () => messageAction('move', items) },
    { icon: 'archive', label: 'Archivar', action: () => messageAction('archive', items) },
    { icon: 'trash', label: 'Eliminar (Supr)', action: () => doDelete(items) },
    { icon: 'trash', label: 'Eliminar definitivamente (Mayús+Supr)', action: () => doDelete(items, true) },
    '-',
    { icon: 'open', label: 'Abrir en una ventana nueva', action: () => openWindow(items[0].id), disabled: !one },
    { icon: 'file', label: 'Ver cabecera y puntuación de spam', action: () => showHeaders(S.cur.acc, items[0].id, items[0].subject, items[0].folder_id || S.cur.folder), disabled: !one },
    { icon: 'calendar', label: 'Crear cita / tarea…', action: () => mailToAgenda(S.cur.acc, items[0]), disabled: !one },
    '-',
    { icon: 'rules', label: 'Crear regla…', action: () => createRuleFromMessage(items[0], items) },
    { icon: 'settings', label: 'Administrar reglas…', action: () => showRules(S.cur.acc) },
    '-',
    { icon: 'shield', label: one ? 'Agregar remitente a remitentes seguros' : 'Agregar remitentes a remitentes seguros', action: () => trustSenders(items) },
    { icon: 'junk', label: one ? 'Agregar remitente a remitentes no deseados' : 'Agregar remitentes a remitentes no deseados', action: () => blockSenders(items) },
  ]);
}

/** Desde la lista: agrega los remitentes y, si el mensaje abierto es de uno de ellos, descarga su contenido. */
function trustSenders(items) {
  const added = [...new Set(items.map((m) => m.sender?.email).filter(Boolean))].map(addSafeSender).filter(Boolean);
  if (!added.length) return toast('Los mensajes seleccionados no tienen remitente.', true);
  toast(added.length === 1 ? `${added[0]} agregado a remitentes seguros.` : `${added.length} remitentes agregados a remitentes seguros.`);
  const m = S.message;
  if (m && added.includes((m.sender?.email || '').toLowerCase()) && $('.r-blocked')) showRemote($('#reading'), m);
}

// ================================================================== diálogos
function pickFolder(accId) {
  const list = S.folders[accId] || [];
  const build = (parent, depth) => sortedChildren(list, parent).map((f) =>
    `<div class="f-item" data-pick="${esc(f.id)}" style="padding-left:${6 + depth * 14}px"><span class="caret"></span>${icon(KIND_ICON[f.kind] || 'folder')}<span class="name">${esc(f.name)}</span></div>` + build(f.id, depth + 1)).join('');
  let chosen = null;
  const p = dialog('Mover elementos', `<p>Seleccione la carpeta de destino:</p><div class="tree-pick">${build(null, 0)}</div>`, [
    { label: 'Nueva carpeta…', onClick: async (close) => { const id = await newFolderDialog(accId, chosen); if (id) close(id); } },
    { label: 'Mover', primary: true, onClick: (close) => chosen && close(chosen) },
    { label: 'Cancelar', value: null },
  ], 420);
  const ov = $$('.overlay').pop();
  $$('[data-pick]', ov).forEach((el) => {
    el.addEventListener('click', () => { chosen = el.dataset.pick; $$('[data-pick]', ov).forEach((x) => x.classList.toggle('selected', x === el)); });
    el.addEventListener('dblclick', () => ov._close(el.dataset.pick));
  });
  return p;
}

function cacheOptions(selected) {
  return CACHE_STEPS.map((m) => `<option value="${m}" ${m === selected ? 'selected' : ''}>${monthsLabel(m)}</option>`).join('');
}

async function showAddAccount() {
  let kind = 'graph';
  // Con el registro propio de «Globex MailC» en Entra ID basta con el correo: el Id. pasa a opcional
  const builtin = await invoke('graph_builtin_client').catch(() => false);
  // Con el cliente OAuth de Google integrado, Gmail entra con la cuenta de Google y sin contraseña de aplicación
  const google = await invoke('google_builtin_client').catch(() => false);
  const appPw = `<div class="help">Gmail necesita una <b>contraseña de aplicación</b> (la contraseña normal de Google no sirve):
        <ol class="gm-steps"><li>Active la <b>verificación en dos pasos</b> en su cuenta de Google, si no la tiene.</li>
        <li>Abra <a data-url="https://myaccount.google.com/apppasswords">Contraseñas de aplicación</a> e inicie sesión.</li>
        <li>Escriba «Globex MailC» como nombre y pulse <b>Crear</b>.</li>
        <li>Copie las 16 letras que aparecen y péguelas aquí debajo.</li></ol></div>
      <div class="field"><label>Contraseña de aplicación</label><input type="password" id="gPass" placeholder="xxxx xxxx xxxx xxxx"></div>
      <label class="check"><input type="checkbox" id="gRemember" checked> Recordar la contraseña (cifrada en este equipo)</label>`;
  const clientField = `<div class="field"><label>Id. de aplicación (cliente) de Entra ID${builtin ? ' (opcional)' : ''}</label><input type="text" id="aClient" placeholder="${builtin ? 'Vacío = el de Globex MailC' : '00000000-0000-0000-0000-000000000000'}"></div>
      <div class="field"><label>Inquilino (tenant)</label><input type="text" id="aTenant" value="organizations">
        <span class="hint">«organizations», su dominio (empresa.onmicrosoft.com) o el Id. del inquilino.</span></div>`;
  const body = `
    <div class="seg"><button data-kind="graph" class="active">Exchange Online / Microsoft 365</button><button data-kind="ews">Exchange Server (on-premise)</button><button data-kind="gmail">Gmail</button><button data-kind="mail">IMAP / POP3</button></div>
    <div class="field"><label>Correo electrónico</label><input type="email" id="aEmail" placeholder="usuario@globex.es"></div>
    <div class="field"><label>Nombre para mostrar (opcional)</label><input type="text" id="aName"></div>
    <div id="kGraph">
      ${builtin ? `<div class="help">Al conectar se abrirá el navegador para iniciar sesión con su cuenta de Microsoft 365 (admite MFA) y aceptar los permisos de Globex MailC.
        En algunas empresas el administrador de Microsoft 365 tiene que aprobar la aplicación la primera vez.</div>
        <details class="adv"><summary>Opciones avanzadas</summary>${clientField}</details>`
      : `${clientField}
      <div class="help">Al conectar se abrirá el navegador para iniciar sesión (admite MFA). Requiere un registro de aplicación con
        URI de redirección <code>http://localhost</code> (cliente público) y permisos delegados <code>Mail.ReadWrite</code>,
        <code>Mail.Send</code>, <code>User.Read</code>, <code>Calendars.ReadWrite</code>, <code>Contacts.ReadWrite</code>,
        <code>Tasks.ReadWrite</code>, <code>MailboxSettings.ReadWrite</code> (reglas) y <code>offline_access</code>.</div>`}
    </div>
    <div id="kEws" class="hidden">
      <div class="field"><label>Usuario</label><input type="text" id="aUser" placeholder="DOMINIO\\usuario  o  usuario@dominio"></div>
      <div class="field"><label>Contraseña</label><input type="password" id="aPass"></div>
      <div class="field"><label>Servidor (opcional)</label><input type="text" id="aServer" placeholder="Vacío = detección automática (Autodiscover)"></div>
      <div class="field"><label>URL de EWS (opcional)</label><input type="text" id="aUrl" placeholder="https://mail.empresa.local/EWS/Exchange.asmx"></div>
      <div class="field"><label>Autenticación</label><select id="aAuth"><option>NTLM</option><option value="basic">Básica</option></select></div>
      <label class="check"><input type="checkbox" id="aVerify" checked> Verificar el certificado SSL del servidor</label>
      <label class="check"><input type="checkbox" id="aRemember" checked> Recordar la contraseña (cifrada en este equipo)</label>
    </div>
    <div id="kGmail" class="hidden">
      ${google ? `<div class="help">Al conectar se abrirá el navegador para <b>iniciar sesión con Google</b> (admite la verificación en dos pasos)
        y permitir que Globex MailC lea y envíe su correo. No hace falta ninguna contraseña de aplicación.</div>
        <details class="adv" id="gAdv"><summary>Usar una contraseña de aplicación en su lugar</summary>${appPw}</details>` : appPw}
      <div class="hint">Gmail entra por IMAP: correo y carpetas (etiquetas). El calendario y los contactos de Google no se sincronizan.</div>
    </div>
    <div id="kMail" class="hidden">
      <div class="help">Para iCloud o Yahoo use una <b>contraseña de aplicación</b>: la contraseña normal no sirve si tiene la verificación en dos pasos.
        Las cuentas IMAP y POP3 no tienen calendario, contactos, tareas ni reglas en el servidor.</div>
      <div class="field"><label>Tipo</label><select id="mProto"><option value="imap">IMAP (recomendado: carpetas y estado sincronizados)</option><option value="pop3">POP3 (solo Bandeja de entrada)</option></select></div>
      <div class="field"><label>Usuario</label><input type="text" id="mUser" placeholder="Vacío = la dirección de correo"></div>
      <div class="field"><label>Contraseña</label><input type="password" id="mPass"></div>
      <div class="mail-srv">
        <div class="field"><label>Servidor de entrada</label><input type="text" id="mInHost" placeholder="imap.empresa.com"></div>
        <div class="field"><label>Puerto</label><input type="number" id="mInPort" placeholder="993"></div>
        <div class="field"><label>Seguridad</label><select id="mInSec"><option value="ssl">SSL/TLS</option><option value="starttls">STARTTLS</option><option value="none">Ninguna</option></select></div>
      </div>
      <div class="mail-srv">
        <div class="field"><label>Servidor de salida (SMTP)</label><input type="text" id="mOutHost" placeholder="smtp.empresa.com"></div>
        <div class="field"><label>Puerto</label><input type="number" id="mOutPort" placeholder="587"></div>
        <div class="field"><label>Seguridad</label><select id="mOutSec"><option value="starttls">STARTTLS</option><option value="ssl">SSL/TLS</option><option value="none">Ninguna</option></select></div>
      </div>
      <label class="check"><input type="checkbox" id="mVerify" checked> Verificar el certificado SSL del servidor</label>
      <label class="check"><input type="checkbox" id="mRemember" checked> Recordar la contraseña (cifrada en este equipo)</label>
    </div>
    <div class="field" style="margin-top:12px"><label>Correo que se mantendrá sin conexión (caché local)</label>
      <select id="aMonths">${cacheOptions(12)}</select></div>
    <div class="err-text" id="aErr"></div>`;
  dialog('Agregar cuenta', body, [
    {
      label: 'Conectar', primary: true, onClick: async (close, btn, ov) => {
        const v = (id) => $('#' + id, ov).value.trim();
        if (kind === 'gmail') {
          const pw = $('#gPass', ov).value.replace(/\s+/g, '');
          const oauth = google && !($('#gAdv', ov)?.open && pw);
          const gi = {
            kind: 'imap', email: v('aEmail'), displayName: v('aName'), password: oauth ? '' : pw, authType: oauth ? 'google' : 'basic',
            inHost: 'imap.gmail.com', inPort: 993, inSecurity: 'ssl', smtpHost: 'smtp.gmail.com', smtpPort: 465, smtpSecurity: 'ssl',
            verifySsl: true, rememberPassword: oauth || $('#gRemember', ov).checked, cacheMonths: +$('#aMonths', ov).value,
          };
          if (!gi.email || (!oauth && !pw)) {
            $('#aErr', ov).textContent = oauth ? 'Escriba su dirección de Gmail.' : 'Escriba su dirección de Gmail y la contraseña de aplicación.';
            return;
          }
          btn.disabled = true;
          $('#aErr', ov).style.color = 'var(--text2)';
          $('#aErr', ov).textContent = oauth ? 'Inicie sesión con Google en la ventana del navegador…' : 'Conectando con Gmail…';
          try {
            const view = await invoke('add_account', { input: snake(gi) });
            close(true);
            upsertAccount(view);
            renderTree();
            toast('Cuenta de Gmail agregada. Descargando el correo a la caché local…');
            setTimeout(() => loadFolders(view.id), 1500);
          } catch (e) {
            btn.disabled = false;
            $('#aErr', ov).style.color = '';
            const m = String(e);
            $('#aErr', ov).textContent = !oauth && /usuario o la contraseña/.test(m)
              ? 'Google no acepta la contraseña. Compruebe que es una contraseña de aplicación (16 letras), no la contraseña normal de su cuenta.' : m;
          }
          return;
        }
        if (kind === 'mail') {
          const mi = {
            kind: v('mProto'), email: v('aEmail'), displayName: v('aName'), username: v('mUser'), password: $('#mPass', ov).value,
            inHost: v('mInHost'), inPort: +v('mInPort') || 0, inSecurity: $('#mInSec', ov).value,
            smtpHost: v('mOutHost'), smtpPort: +v('mOutPort') || 0, smtpSecurity: $('#mOutSec', ov).value,
            verifySsl: $('#mVerify', ov).checked, rememberPassword: $('#mRemember', ov).checked, cacheMonths: +$('#aMonths', ov).value,
          };
          if (!mi.email || !mi.password || !mi.inHost || !mi.smtpHost) {
            $('#aErr', ov).textContent = 'Complete el correo, la contraseña y los dos servidores.';
            return;
          }
          btn.disabled = true;
          $('#aErr', ov).style.color = 'var(--text2)';
          $('#aErr', ov).textContent = 'Conectando con ' + mi.inHost + '…';
          try {
            const view = await invoke('add_account', { input: snake(mi) });
            close(true);
            upsertAccount(view);
            renderTree();
            toast('Cuenta agregada. Descargando el correo a la caché local…');
            setTimeout(() => loadFolders(view.id), 1500);
          } catch (e) {
            btn.disabled = false;
            $('#aErr', ov).style.color = '';
            $('#aErr', ov).textContent = String(e);
          }
          return;
        }
        const input = {
          kind, email: v('aEmail'), displayName: v('aName'), clientId: v('aClient'), tenant: v('aTenant'),
          username: v('aUser'), password: $('#aPass', ov).value, server: v('aServer'), ewsUrl: v('aUrl'),
          authType: $('#aAuth', ov).value, verifySsl: $('#aVerify', ov).checked, rememberPassword: $('#aRemember', ov).checked,
          cacheMonths: +$('#aMonths', ov).value,
        };
        if (!input.email || (kind === 'graph' && !input.clientId && !builtin) || (kind === 'ews' && !input.password)) {
          $('#aErr', ov).textContent = 'Complete el correo y ' + (kind === 'graph' ? 'el Id. de aplicación.' : 'la contraseña.');
          return;
        }
        btn.disabled = true;
        $('#aErr', ov).textContent = '';
        $('#aErr', ov).style.color = 'var(--text2)';
        $('#aErr', ov).textContent = kind === 'graph' ? 'Inicie sesión en la ventana del navegador…' : 'Conectando con Exchange…';
        try {
          const view = await invoke('add_account', { input: snake(input) });
          close(true);
          // El evento account-status puede haber llegado antes que esta respuesta: no duplicar
          upsertAccount(view);
          renderTree();
          toast('Cuenta agregada. Descargando el correo a la caché local…');
          setTimeout(() => loadFolders(view.id), 1500);
        } catch (e) {
          btn.disabled = false;
          $('#aErr', ov).style.color = '';
          $('#aErr', ov).textContent = String(e);
        }
      },
    },
    { label: 'Cancelar', value: false },
  ]);
  const ov = $$('.overlay').pop();
  $$('.seg button', ov).forEach((b) => b.addEventListener('click', () => {
    kind = b.dataset.kind;
    $$('.seg button', ov).forEach((x) => x.classList.toggle('active', x === b));
    $('#kGraph', ov).classList.toggle('hidden', kind !== 'graph');
    $('#kEws', ov).classList.toggle('hidden', kind !== 'ews');
    $('#kMail', ov).classList.toggle('hidden', kind !== 'mail');
    $('#kGmail', ov).classList.toggle('hidden', kind !== 'gmail');
    $('#aEmail', ov).placeholder = kind === 'gmail' ? 'usuario@gmail.com' : 'usuario@globex.es';
    if (kind === 'mail') mailGuess(ov);
  }));
  $('#aEmail', ov).addEventListener('change', () => kind === 'mail' && mailGuess(ov));
  $$('#kGmail [data-url]', ov).forEach((a) => a.addEventListener('click', (e) => { e.preventDefault(); invoke('open_url', { url: a.dataset.url }); }));
  $('#mProto', ov).addEventListener('change', () => mailGuess(ov, true));
  $('#mInSec', ov).addEventListener('change', () => { $('#mInPort', ov).value = mailPort($('#mProto', ov).value, $('#mInSec', ov).value); });
  $('#mOutSec', ov).addEventListener('change', () => { $('#mOutPort', ov).value = mailPort('smtp', $('#mOutSec', ov).value); });
}

// Servidores de los proveedores más comunes; para los demás, imap./pop./smtp. + dominio
const MAIL_PROVIDERS = {
  'gmail.com': ['imap.gmail.com', 'pop.gmail.com', 'smtp.gmail.com'],
  'googlemail.com': ['imap.gmail.com', 'pop.gmail.com', 'smtp.gmail.com'],
  'outlook.com': ['outlook.office365.com', 'outlook.office365.com', 'smtp-mail.outlook.com'],
  'hotmail.com': ['outlook.office365.com', 'outlook.office365.com', 'smtp-mail.outlook.com'],
  'hotmail.es': ['outlook.office365.com', 'outlook.office365.com', 'smtp-mail.outlook.com'],
  'live.com': ['outlook.office365.com', 'outlook.office365.com', 'smtp-mail.outlook.com'],
  'yahoo.com': ['imap.mail.yahoo.com', 'pop.mail.yahoo.com', 'smtp.mail.yahoo.com'],
  'yahoo.es': ['imap.mail.yahoo.com', 'pop.mail.yahoo.com', 'smtp.mail.yahoo.com'],
  'icloud.com': ['imap.mail.me.com', '', 'smtp.mail.me.com'],
  'me.com': ['imap.mail.me.com', '', 'smtp.mail.me.com'],
  'gmx.es': ['imap.gmx.es', 'pop.gmx.es', 'mail.gmx.es'],
  'gmx.com': ['imap.gmx.com', 'pop.gmx.com', 'mail.gmx.com'],
  'zoho.com': ['imap.zoho.eu', 'pop.zoho.eu', 'smtp.zoho.eu'],
  'ionos.es': ['imap.ionos.es', 'pop.ionos.es', 'smtp.ionos.es'],
};
const mailPort = (proto, sec) => ({ imap: { ssl: 993, starttls: 143, none: 143 }, pop3: { ssl: 995, starttls: 110, none: 110 }, smtp: { ssl: 465, starttls: 587, none: 25 } })[proto][sec];

/** Rellena los servidores a partir del dominio del correo (sin pisar lo que el usuario haya escrito). */
function mailGuess(ov, protoChanged) {
  const email = $('#aEmail', ov).value.trim().toLowerCase();
  const dom = email.split('@')[1];
  const proto = $('#mProto', ov).value;
  const p = MAIL_PROVIDERS[dom];
  const inH = $('#mInHost', ov), outH = $('#mOutHost', ov);
  if (dom && (!inH.value || inH.dataset.auto === '1' || protoChanged)) {
    inH.value = p ? (proto === 'imap' ? p[0] : p[1]) : `${proto === 'imap' ? 'imap' : 'pop'}.${dom}`;
    inH.dataset.auto = '1';
  }
  if (dom && (!outH.value || outH.dataset.auto === '1')) {
    outH.value = p ? p[2] : `smtp.${dom}`;
    outH.dataset.auto = '1';
  }
  $('#mInPort', ov).value = mailPort(proto, $('#mInSec', ov).value);
  if (!$('#mOutPort', ov).value) $('#mOutPort', ov).value = mailPort('smtp', $('#mOutSec', ov).value);
  inH.oninput = () => { inH.dataset.auto = ''; };
  outH.oninput = () => { outH.dataset.auto = ''; };
}

const snake = (o) => Object.fromEntries(Object.entries(o).map(([k, v]) => [k.replace(/[A-Z]/g, (c) => '_' + c.toLowerCase()), v]));

function askPassword(id) {
  const a = acc(id);
  dialog('Contraseña', `<div class="field"><label>Contraseña de ${esc(a.email)}</label><input type="password" id="pw"></div>
    <label class="check"><input type="checkbox" id="pwRemember" checked> Recordar la contraseña</label><div class="err-text" id="pwErr"></div>`, [
    {
      label: 'Conectar', primary: true, onClick: async (close, btn, ov) => {
        btn.disabled = true;
        try {
          await invoke('connect_account', { id, password: $('#pw', ov).value, remember: $('#pwRemember', ov).checked });
          close(true);
        } catch (e) { btn.disabled = false; $('#pwErr', ov).textContent = String(e); }
      },
    },
    { label: 'Cancelar', value: false },
  ], 420);
}

function reconnect(id) {
  invoke('connect_account', { id, password: null, remember: false }).catch((e) => toast(String(e), true));
}

function showShortcuts() {
  const rows = [['Ctrl+1 / 2 / 3 / 4 / 5', 'Correo / Calendario / Contactos / Tareas / Hoy'], ['Ctrl+6 / 7 / 8', 'WhatsApp / Teams / Conversaciones habituales'], ['Ctrl+N', 'Elemento nuevo'], ['Ctrl+R', 'Responder'], ['Ctrl+Mayús+R', 'Responder a todos'], ['Ctrl+F', 'Reenviar'],
    ['Supr', 'Eliminar'], ['Ctrl+Q / Ctrl+U', 'Marcar como leído / no leído'], ['Insert', 'Marcar para seguimiento'],
    ['Ctrl+Mayús+V', 'Mover a carpeta'], ['Ctrl+E / F3', 'Buscar'], ['Esc', 'Cerrar la búsqueda'], ['F9 / F5', 'Enviar y recibir'], ['F1', 'Ayuda'],
    ['Intro', 'Abrir en ventana nueva'], ['Ctrl+A', 'Seleccionar todo'], ['Ctrl+Intro', 'Enviar (al redactar)']];
  dialog('Métodos abreviados de teclado', `<div class="kv">${rows.map(([k, v]) => `<div><b>${k}</b></div><div>${v}</div>`).join('')}</div>
    <p class="hint" style="font-size:12px;color:var(--text2)">Búsqueda: escriba palabras, direcciones (<b>ana@globex.es</b>), dominios (<b>@globex.es</b>) o "frases exactas". Operadores: <b>de:</b> <b>para:</b> <b>asunto:</b> <b>cuerpo:</b> <b>adjunto:</b> <b>desde:</b>AAAA-MM-DD <b>hasta:</b> <b>fecha:</b>hoy <b>tiene:adjunto</b> <b>es:noleido</b> <b>es:marcado</b> <b>es:importante</b>. El botón de filtros, a la derecha del cuadro de búsqueda, abre la búsqueda avanzada. Sin distinguir mayúsculas ni acentos.</p>`, [{ label: 'Cerrar', primary: true }], 520);
}

function showAbout() {
  invoke('app_version').then((v) => { const el = $('#aboutVer'); if (el) el.textContent = v; }).catch(() => {});
  dialog('Acerca de Globex MailC', `<div class="about-top"><img id="aboutIcon" src="app-icon.png" alt="" draggable="false"><p><b>Globex MailC <span id="aboutVer"></span></b></p></div>
    <p>Cliente de correo de escritorio para Microsoft Exchange Server (EWS) y Exchange Online / Microsoft 365 (Microsoft Graph).</p>
    <p>Rust · Tauri 2 · SQLite (caché sin conexión) · Tantivy (búsqueda de texto completo).</p>
    <p class="hint" id="aboutUpd">Comprobando si hay una versión nueva…</p>`, [
    { label: 'Buscar actualizaciones', primary: true, onClick: (close) => { close(true); checkForUpdates(true); } },
    { label: 'Cerrar' },
  ], 460);
  // Si hay versión nueva se dice aquí mismo; el botón la instala
  invoke('gh_check_update').then((g) => {
    const el = $('#aboutUpd');
    if (el) el.textContent = g.update ? `Hay una versión nueva: la ${g.available}. Pulse «Buscar actualizaciones» para instalarla.` : g.note || 'Tiene la última versión.';
  }).catch(() => { const el = $('#aboutUpd'); if (el) el.textContent = 'No se pudo consultar GitHub; «Buscar actualizaciones» probará también la carpeta de red.'; });
  const ov = [...document.querySelectorAll('.overlay')].pop();
  if (ov && typeof wireGameEgg === 'function') wireGameEgg(ov);
}

// ================================================================== estado
function updateStatus() {
  if (PM.mod !== 'mail') {
    $('#statusLeft').textContent = pimStatus();
  } else if (S.search) {
    $('#statusLeft').textContent = `Resultados: ${S.items.length}`;
  } else if (S.cur) {
    const f = folderOf(S.cur.acc, S.cur.folder);
    $('#statusLeft').textContent = f
      ? `Elementos: ${f.total.toLocaleString('es-ES')}    No leídos: ${f.unread.toLocaleString('es-ES')}    En caché: ${S.totalCached.toLocaleString('es-ES')}`
      : '';
  }
  const busy = Object.values(S.progress).find((p) => p.busy);
  const any = busy || Object.values(S.progress).slice(-1)[0];
  const connected = S.accounts.some((a) => a.status === 'connected');
  const offline = S.accounts.length && !connected && !S.accounts.some((a) => a.status === 'connecting');
  const text = any?.text || (connected ? 'Conectado a Microsoft Exchange' : offline ? 'Sin conexión · trabajando con la caché local' : S.accounts.length ? 'Conectando…' : '');
  $('#statusRight').innerHTML = `${busy ? `<span class="spin">${icon('sync')}</span>` : connected ? icon('check') : ''}<span>${esc(text)}</span>`;
  $('#hdrSync').classList.toggle('spin', !!busy);
}

// ================================================================== eventos del backend
/** Actualiza la cuenta si ya está en la lista; si no, la añade. Nunca la duplica. */
function upsertAccount(view) {
  const i = S.accounts.findIndex((a) => a.id === view.id);
  if (i >= 0) S.accounts[i] = { ...S.accounts[i], ...view };
  else S.accounts.push(view);
}

let listTimer;
function setupEvents() {
  listen('account-status', ({ payload }) => {
    upsertAccount(payload);
    if (payload.status === 'connected') setTimeout(() => checkNewMailboxes(S.accounts.find((a) => a.id === payload.id)), 2500);
    renderTree();
    if (PM.mod !== 'mail') renderPimSide();
    updateStatus();
  });
  listen('folders-changed', ({ payload }) => scheduleFolders(payload.account));
  listen('messages-changed', ({ payload }) => {
    habitMessagesChanged();
    if (PM.mod === 'today') { clearTimeout(listTimer); listTimer = setTimeout(() => loadToday(true), 500); return; }
    if (PM.mod === 'habit') return;
    if (!S.cur || S.search || payload.account !== S.cur.acc) return;
    if (payload.folder && payload.folder !== S.cur.folder) return;
    clearTimeout(listTimer);
    listTimer = setTimeout(() => loadList(false, true), 350);
  });
  listen('sync-progress', ({ payload }) => {
    S.progress[payload.account] = payload;
    updateStatus();
  });
  listen('action-error', ({ payload }) => toast(String(payload), true));
  listen('compose-to', ({ payload }) => compose('new', null, payload));
  listen('scheduled-sent', ({ payload }) => toast(`Enviado el mensaje programado «${payload.subject || '(sin asunto)'}».`));
}

document.addEventListener('keydown', (e) => {
  if (e.target.closest?.('input, textarea, select, .overlay')) return;
  const k = e.key.toLowerCase();
  const ctrl = e.ctrlKey || e.metaKey;
  const run = (fn) => { e.preventDefault(); fn(); };
  // Ctrl+1..4: Correo, Calendario, Contactos, Tareas (como en Outlook)
  const mods = { 1: 'mail', 2: 'calendar', 3: 'contacts', 4: 'tasks', 5: 'today', 6: 'whatsapp', 7: 'teams', 8: 'habit' };
  if (ctrl && !e.shiftKey && mods[e.key]) return run(() => setModule(mods[e.key]));
  if ((ctrl && k === 'e') || e.key === 'F3') return run(() => { $('#search').focus(); $('#search').select(); });
  if (e.key === 'F1') return run(() => showHelp());
  if (PM.mod !== 'mail') return pimKey(e, run);
  if (ctrl && !e.shiftKey && k === 'n') return run(() => command('new'));
  if (ctrl && e.shiftKey && k === 'r') return run(() => command('reply_all'));
  if (ctrl && !e.shiftKey && k === 'r') return run(() => command('reply'));
  if (ctrl && k === 'f') return run(() => command('forward'));
  if (ctrl && k === 'q') return run(() => setRead(selectedItems(), true));
  if (ctrl && k === 'u') return run(() => setRead(selectedItems(), false));
  if (ctrl && e.shiftKey && k === 'v') return run(() => command('move'));
  if ((ctrl && k === 'e') || e.key === 'F3') return run(() => { $('#search').focus(); $('#search').select(); });
  if (e.key === 'F9' || e.key === 'F5') return run(() => command('sync'));
  if (e.key === 'Delete' && e.shiftKey) return run(() => doDelete(selectedItems(), true));
  if (e.key === 'Delete') return run(() => command('delete'));
  if (e.key === 'Insert') return run(() => command('flag'));
  if (e.key === 'Escape' && S.search) return run(clearSearch);
});
document.addEventListener('contextmenu', (e) => {
  if (!e.target.closest('input, textarea, [contenteditable]')) e.preventDefault();
});

setupChrome();
setupEvents();
setupPim();
setupCalPlus();
setupWebApps();
setupUpdates();
if (typeof setupWishes === 'function') setupWishes();
setupAutoReply();
setupChangelog();
setupNotifications();
loadAccounts().then(() => {
  updateStatus();
  // Se vuelve a abrir el módulo que se usaba al cerrar
  const start = prefs.startModule && prefs.startModule !== 'last' ? prefs.startModule : localStorage.getItem('module');
  const m = isWebMod(start) && !webEnabled(start) ? 'mail' : start;
  if (m && m !== 'mail' && (S.accounts.length || isWebMod(m))) setModule(m);
});
