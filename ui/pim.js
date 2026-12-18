// Calendario, Contactos y Tareas de la ventana principal.
// Todo se lee de la caché SQLite local; los cambios se envían al servidor y la caché se actualiza.

const TZ = Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC';
const CAL_COLORS = ['#0F6CBD', '#C239B3', '#0B6A0B', '#CA5010', '#8764B8', '#038387', '#C50F1F', '#986F0B', '#4F6BED', '#7A7574'];
// Altura de una hora en las vistas Día/Semana (zoom de la escala de tiempo, como en Outlook)
const HOUR_STEPS = [32, 44, 60, 88];
let HOUR_PX = HOUR_STEPS.includes(+localStorage.getItem('calHourPx')) ? +localStorage.getItem('calHourPx') : 44;
/** Horario laboral (Configuración): fuera de él las horas se ven sombreadas. */
const calWorkHours = () => [+(localStorage.getItem('calWorkStart') ?? 8), +(localStorage.getItem('calWorkEnd') ?? 18)];
/** Número de semana ISO (lunes a domingo), como el que muestra Outlook. */
function isoWeek(d) {
  const t = new Date(Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()));
  t.setUTCDate(t.getUTCDate() + 4 - (t.getUTCDay() || 7));
  return Math.ceil(((t - Date.UTC(t.getUTCFullYear(), 0, 1)) / 86400000 + 1) / 7);
}

const PM = {
  mod: 'mail',
  folders: {},     // cuenta -> [PimFolder]
  errors: {},      // cuenta -> último error de sincronización
  loaded: new Set(),
  cal: {
    view: localStorage.getItem('calView') || 'workweek',
    date: null,
    mini: null,
    hidden: new Set(JSON.parse(localStorage.getItem('calHidden') || '[]')),
    events: [],
    token: 0,
    online: false,
    search: null,  // { q, results }
  },
  con: { acc: null, folder: null, query: '', items: [], sel: null, token: 0 },
  task: { acc: null, list: null, filter: 'pending', query: '', items: [], sel: null, token: 0 },
};

// ------------------------------------------------------------------ fechas
const startOfDay = (d) => new Date(d.getFullYear(), d.getMonth(), d.getDate());
const addDays = (d, n) => new Date(d.getFullYear(), d.getMonth(), d.getDate() + n);
const monday = (d) => addDays(startOfDay(d), -((d.getDay() + 6) % 7));
const hm = (d) => `${d.getHours()}:${pad(d.getMinutes())}`;
const ymd = (d) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
const localStr = (d) => `${ymd(d)}T${pad(d.getHours())}:${pad(d.getMinutes())}:00`;
const fromYmd = (s) => { const [y, m, d] = s.split('-').map(Number); return new Date(y, m - 1, d); };
const tsDate = (ts) => new Date(ts * 1000);
const dayLong = (d) => `${DIAS_L[d.getDay()]}, ${d.getDate()} de ${MESES[d.getMonth()]} de ${d.getFullYear()}`;
const dayShort = (d) => `${DIAS[d.getDay()]} ${d.getDate()} ${MESES[d.getMonth()].slice(0, 3)}`;
PM.cal.date = startOfDay(new Date());

function evWhen(ev) {
  const s = tsDate(ev.start), e = tsDate(ev.end);
  if (ev.all_day) {
    const last = addDays(e, -1);
    return sameDay(s, last) || last < s ? `${dayLong(s)} · Todo el día` : `${dayLong(s)} – ${dayLong(last)} · Todo el día`;
  }
  return sameDay(s, e) || (e - s <= 86400000 && e.getHours() === 0 && e.getMinutes() === 0 && sameDay(s, addDays(e, -1)))
    ? `${dayLong(s)} · ${hm(s)} – ${hm(e)}`
    : `${dayLong(s)} ${hm(s)} – ${dayLong(e)} ${hm(e)}`;
}

// ------------------------------------------------------------------ carpetas
const accLabel = (id) => { const a = S.accounts.find((x) => x.id === id); return a ? a.label || a.email : id; };
const foldersOf = (accId, kind) => (PM.folders[accId] || []).filter((f) => f.kind === kind);

function allCalendars() {
  const out = [];
  for (const a of S.accounts) for (const f of foldersOf(a.id, 'calendar')) out.push({ acc: a.id, f, color: CAL_COLORS[out.length % CAL_COLORS.length] });
  return out;
}
const calColor = (accId, calId) => allCalendars().find((c) => c.acc === accId && c.f.id === calId)?.color || CAL_COLORS[0];
const calName = (accId, calId) => allCalendars().find((c) => c.acc === accId && c.f.id === calId)?.f.name || '';

async function loadPimFolders() {
  await Promise.all(S.accounts.map(async (a) => {
    PM.folders[a.id] = await invoke('pim_folders', { account: a.id }).catch(() => []);
  }));
}

// ------------------------------------------------------------------ módulos
function setupPim() {
  $('#railToday').innerHTML = icon('sun');
  $('#railHabit').innerHTML = icon('people');
  $('#railCal').innerHTML = icon('calendar');
  $('#railCon').innerHTML = icon('people');
  $('#railTask').innerHTML = icon('tasks');
  $$('#rail [data-mod]').forEach((b) => b.addEventListener('click', () => setModule(b.dataset.mod)));

  const labels = {
    newEvent: ['plus', 'Evento nuevo'], today: ['today', 'Hoy'], prev: ['chevleft', ''], next: ['chevright', ''],
    vday: ['dayview', 'Día'], vworkweek: ['weekview', 'Semana laboral'], vweek: ['weekview', 'Semana'], vmonth: ['monthview', 'Mes'],
    syncPim: ['sync', 'Actualizar'], newContact: ['plus', 'Contacto nuevo'], editContact: ['edit', 'Editar'], deleteContact: ['trash', 'Eliminar'],
    mailContact: ['newmail', 'Enviar correo'], newTask: ['plus', 'Tarea nueva'], completeTask: ['check', 'Marcar como completada'],
    importantTask: ['star', 'Importante'], deleteTask: ['trash', 'Eliminar'],
    tdNewMail: ['newmail', 'Correo nuevo'], tdNewEvent: ['calendar', 'Evento nuevo'], tdNewTask: ['tasks', 'Tarea nueva'],
    tdReply: ['reply', 'Responder'], tdReplyAll: ['replyall', 'Responder a todos'], tdForward: ['forward', 'Reenviar'],
    tdDelete: ['trash', 'Eliminar'], tdArchive: ['archive', 'Archivar'], tdRead: ['read', 'Leído / No leído'], tdFlag: ['flag', 'Marcar'],
    tdSync: ['sync', 'Actualizar todo'],
    hbRefresh: ['sync', 'Actualizar'], hbSummarize: ['sparkle', 'Resumir con IA'], hbSummarizeAll: ['sparkle', 'Resumir todas'],
    hbReply: ['reply', 'Responder'], hbNewMail: ['newmail', 'Correo nuevo'], hbAdd: ['plus', 'Agregar persona'],
    hbIgnore: ['close', 'Ignorar'], hbSettings: ['settings', 'Configurar'],
  };
  $$('[data-pcmd]').forEach((b) => {
    const [ic, text] = labels[b.dataset.pcmd];
    b.innerHTML = `${icon(ic)}${text ? `<span>${esc(text)}</span>` : ''}`;
    b.addEventListener('click', () => pimCommand(b.dataset.pcmd));
  });

  const main = $('#pimMain');
  main.addEventListener('click', (e) => (PM.mod === 'habit' ? onHabitClick(e) : PM.mod === 'today' ? onTodayClick(e) : onMainClick(e)));
  main.addEventListener('dblclick', (e) => (PM.mod === 'habit' ? onHabitDblClick(e) : PM.mod === 'today' ? onTodayDblClick(e) : onMainDblClick(e)));
  main.addEventListener('keydown', (e) => (PM.mod === 'habit' ? null : PM.mod === 'today' ? onTodayKey(e) : onMainKey(e)));
  $('#pimSide').addEventListener('click', onSideClick);
  $('#pimSide').addEventListener('change', onSideChange);

  let timers = {};
  listen('pim-changed', ({ payload }) => {
    const { account, kind, error } = payload;
    if (kind === 'error') {
      PM.errors[account] = error;
      if (PM.mod !== 'mail') renderPimSide();
      return;
    }
    if (kind === 'folders') delete PM.errors[account];
    clearTimeout(timers[kind]);
    timers[kind] = setTimeout(async () => {
      if (kind === 'folders') {
        PM.folders[account] = await invoke('pim_folders', { account }).catch(() => PM.folders[account] || []);
        if (PM.mod !== 'mail') { renderPimSide(); reloadModule(); }
      } else if (PM.mod === 'today' && kind !== 'contacts') {
        loadToday(true);
      } else if ((kind === 'calendar' && PM.mod === 'calendar') || (kind === 'contacts' && PM.mod === 'contacts') || (kind === 'tasks' && PM.mod === 'tasks')) {
        reloadModule(true);
      }
      if (kind === 'calendar') checkReminders();
    }, 300);
  });

  setInterval(checkReminders, 30000);
  setTimeout(checkReminders, 4000);
  setInterval(() => { if (PM.mod === 'calendar') placeNowLine(); }, 60000);
}

async function setModule(m) {
  if (PM.mod === m) return;
  if (PM.mod === 'mail' && S.search) clearSearch();
  if (isWebMod(PM.mod)) webLeave(PM.mod);
  PM.mod = m;
  localStorage.setItem('module', m);
  $('#body').className = 'mod-' + m;
  $$('#rail [data-mod]').forEach((b) => b.classList.toggle('active', b.dataset.mod === m));
  const tabs = $$('.ribbon .tab');
  tabs.forEach((t) => t.classList.toggle('hidden', t.dataset.mod !== m && t.dataset.mod !== 'all'));
  tabs.find((t) => t.dataset.mod === m)?.click();
  $('#search').value = '';
  $('#searchBox').classList.remove('has-text');
  if (isWebMod(m)) { $('#scope').classList.add('hidden'); $('#searchServer').classList.add('hidden'); $('#searchFilters')?.classList.add('hidden'); $('#search').placeholder = WEBAPPS[m].search; webEnter(m); return; }
  $('#search').placeholder = { mail: 'Buscar correo (de:, para:, asunto:, desde:, tiene:adjunto…)', today: 'Filtrar lo de hoy', habit: 'Buscar personas o asuntos', calendar: 'Buscar en el calendario', contacts: 'Buscar contactos', tasks: 'Buscar tareas' }[m];
  $('#scope').classList.toggle('hidden', m !== 'mail');
  $('#searchServer').classList.toggle('hidden', m !== 'mail');
  $('#searchFilters')?.classList.toggle('hidden', m !== 'mail');
  TD.query = '';
  PM.cal.search = null;
  PM.con.query = '';
  PM.task.query = '';
  if (m === 'mail') { updateStatus(); return; }

  if (!PM.loaded.has('folders')) {
    $('#pimMain').innerHTML = '<div class="loading-bar"></div>';
    await loadPimFolders();
    PM.loaded.add('folders');
    // Primera vez: sincronizar si hace más de 10 minutos
    invoke('sync_pim', { account: null, kind: null, maxAge: 600 }).catch(() => {});
  }
  if (PM.mod !== m) return;
  renderPimSide();
  reloadModule();
}

function reloadModule(keep = false) {
  if (PM.mod === 'habit') return loadHabitual(keep);
  if (PM.mod === 'today') return loadToday(keep);
  if (PM.mod === 'calendar') return PM.cal.search ? runCalSearch(PM.cal.search.q) : loadEvents();
  if (PM.mod === 'contacts') return loadContacts(keep);
  if (PM.mod === 'tasks') return loadTasks(keep);
}

function pimStatus() {
  if (PM.mod === 'habit') return habitStatus();
  if (PM.mod === 'today') return todayStatus();
  if (PM.mod === 'calendar') {
    if (PM.cal.search) return `Resultados: ${PM.cal.search.results.length}`;
    return `Eventos: ${PM.cal.events.length}${PM.cal.online ? ' · consultados en el servidor (fuera de la caché)' : ''}`;
  }
  if (PM.mod === 'contacts') return `Contactos: ${PM.con.items.length}`;
  if (PM.mod === 'tasks') return `Tareas: ${visibleTasks().length}`;
  return '';
}

function pimSearch(q) {
  if (PM.mod === 'habit') return habitSearch(q);
  if (PM.mod === 'today') return todaySearch(q);
  if (PM.mod === 'calendar') {
    if (!q) { PM.cal.search = null; return loadEvents(); }
    return runCalSearch(q);
  }
  if (PM.mod === 'contacts') { PM.con.query = q; return loadContacts(); }
  if (PM.mod === 'tasks') { PM.task.query = q; renderTasks(); updateStatus(); }
}

function pimKey(e, run) {
  if (PM.mod === 'habit') return habitKey(e, run);
  if (PM.mod === 'today') return todayKey(e, run);
  const ctrl = e.ctrlKey || e.metaKey;
  const k = e.key.toLowerCase();
  if (ctrl && k === 'n') return run(() => pimCommand({ calendar: 'newEvent', contacts: 'newContact', tasks: 'newTask' }[PM.mod]));
  if (e.key === 'F9' || e.key === 'F5') return run(() => pimCommand('syncPim'));
  if (e.key === 'Escape' && $('#search').value) return run(clearSearch);
  if (e.key === 'Delete') {
    if (PM.mod === 'contacts') return run(() => PM.con.sel && deleteContact(PM.con.sel, e.shiftKey));
    if (PM.mod === 'tasks') return run(() => PM.task.sel && deleteTask(PM.task.sel, e.shiftKey));
  }
  if (PM.mod === 'calendar' && !ctrl && !e.altKey) {
    if (e.key === 'ArrowLeft') return run(() => pimCommand('prev'));
    if (e.key === 'ArrowRight') return run(() => pimCommand('next'));
  }
  if (PM.mod === 'contacts' && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) return run(() => moveContactSel(e.key === 'ArrowDown' ? 1 : -1));
}

function pimCommand(c) {
  if (c.startsWith('hb')) return habitCommand(c);
  if (c.startsWith('td')) return todayCommand(c === 'tdNewEvent' ? 'newEvent' : c);
  const cal = PM.cal;
  switch (c) {
    case 'syncPim':
      invoke('sync_pim', { account: null, kind: null, maxAge: null }).catch((e) => toast(String(e), true));
      toast('Sincronizando calendario, contactos y tareas…');
      return;
    case 'newEvent': {
      const base = sameDay(cal.date, new Date()) ? new Date() : new Date(cal.date.getTime() + 9 * 3600000);
      const s = new Date(base); s.setMinutes(s.getMinutes() < 30 ? 30 : 60, 0, 0);
      return editEvent(null, { start: s, end: new Date(s.getTime() + 3600000), allDay: false });
    }
    case 'today': cal.date = startOfDay(new Date()); cal.mini = null; return loadEvents();
    case 'goto': return calGotoDate();
    case 'zoomIn': case 'zoomOut': {
      const i = HOUR_STEPS.indexOf(HOUR_PX) + (c === 'zoomIn' ? 1 : -1);
      if (i < 0 || i >= HOUR_STEPS.length) return;
      // Se conserva la hora que estaba arriba
      const sc = $('.tg-scroll');
      const topHour = sc ? sc.scrollTop / HOUR_PX : null;
      HOUR_PX = HOUR_STEPS[i];
      localStorage.setItem('calHourPx', HOUR_PX);
      renderCalendar();
      if (topHour !== null && $('.tg-scroll')) $('.tg-scroll').scrollTop = topHour * HOUR_PX;
      return;
    }
    case 'prev': case 'next': {
      const dir = c === 'next' ? 1 : -1;
      const d = cal.date;
      cal.date = cal.view === 'day' ? addDays(d, dir)
        : cal.view === 'month' ? new Date(d.getFullYear(), d.getMonth() + dir, 1)
          : addDays(d, 7 * dir);
      cal.mini = null;
      return loadEvents();
    }
    case 'vday': case 'vworkweek': case 'vweek': case 'vmonth':
      cal.view = c.slice(1);
      localStorage.setItem('calView', cal.view);
      cal.search = null;
      return loadEvents();
    case 'newContact': return editContact(null);
    case 'editContact': return PM.con.sel && editContact(PM.con.sel);
    case 'deleteContact': return PM.con.sel && deleteContact(PM.con.sel);
    case 'mailContact': return PM.con.sel?.emails?.[0] && compose('new', null, contactAddress(PM.con.sel));
    case 'newTask': { const i = $('#taskAdd'); if (i) i.focus(); return; }
    case 'completeTask': return PM.task.sel && toggleTaskDone(PM.task.sel);
    case 'importantTask': return PM.task.sel && toggleTaskStar(PM.task.sel);
    case 'deleteTask': return PM.task.sel && deleteTask(PM.task.sel);
  }
}

function updatePimCommands() {
  $$('[data-pcmd^="v"]').forEach((b) => b.classList.toggle('on', b.dataset.pcmd === 'v' + PM.cal.view));
  $$('[data-need="contact"]').forEach((b) => (b.disabled = !PM.con.sel));
  $$('[data-pcmd="mailContact"]').forEach((b) => (b.disabled = !PM.con.sel?.emails?.length));
  $$('[data-need="task"]').forEach((b) => (b.disabled = !PM.task.sel));
  $$('[data-need="tdmail"]').forEach((b) => (b.disabled = !TD.sel));
  $$('[data-need="hbperson"]').forEach((b) => (b.disabled = !hbSelected()));
  updateStatus();
}

// ------------------------------------------------------------------ panel lateral
function renderPimSide() {
  const side = $('#pimSide');
  if (PM.mod === 'mail' || PM.mod === 'today' || PM.mod === 'habit') return;
  const kind = { calendar: 'calendar', contacts: 'contacts', tasks: 'tasks' }[PM.mod];
  let html = PM.mod === 'calendar' ? miniMonthHtml() : '';
  const any = S.accounts.some((a) => foldersOf(a.id, kind).length);
  for (const a of S.accounts) {
    const list = foldersOf(a.id, kind);
    const err = PM.errors[a.id];
    html += `<div class="acc"><div class="acc-head nocursor"><span class="name">${esc(a.label || a.email)}</span></div>`;
    if (!list.length) {
      html += `<div class="acc-msg">${a.status === 'connected' ? 'Sin carpetas (o falta permiso).' : 'Aún no se ha sincronizado.'}</div>`;
    }
    for (const f of list) html += sideItemHtml(a.id, f);
    if (err) html += `<div class="acc-msg err">${esc(err)}</div>`;
    html += '</div>';
  }
  if (!S.accounts.length) html += '<div class="acc-msg">Agregue una cuenta para empezar.</div>';
  else if (!any && S.accounts.some((a) => a.kind === 'graph')) {
    html += `<div class="help">En Exchange Online (Microsoft 365) se necesitan los permisos <b>Calendars.ReadWrite</b>,
      <b>Contacts.ReadWrite</b> y <b>Tasks.ReadWrite</b>. Si la cuenta se agregó antes, quítela y vuelva a agregarla para conceder el permiso.</div>`;
  }
  side.innerHTML = html;
}

function sideItemHtml(accId, f) {
  const depth = f.parent_id && (PM.folders[accId] || []).some((x) => x.id === f.parent_id) ? 1 : 0;
  const pad = `style="padding-left:${10 + depth * 16}px"`;
  if (f.kind === 'calendar') {
    const color = calColor(accId, f.id);
    const on = !PM.cal.hidden.has(f.id);
    return `<label class="p-item calitem" ${pad}><input type="checkbox" data-cal="${esc(f.id)}" ${on ? 'checked' : ''} style="--c:${color}">
      <span class="name">${esc(f.name)}</span></label>`;
  }
  const cur = f.kind === 'contacts' ? PM.con : PM.task;
  const sel = cur.acc === accId && (f.kind === 'contacts' ? cur.folder : cur.list) === f.id;
  return `<div class="p-item ${sel ? 'selected' : ''}" ${pad} data-acc="${esc(accId)}" data-fid="${esc(f.id)}">
    ${icon(f.kind === 'contacts' ? 'people' : 'tasks')}<span class="name">${esc(f.name)}</span></div>`;
}

function miniMonthHtml() {
  const cal = PM.cal;
  const m = cal.mini || new Date(cal.date.getFullYear(), cal.date.getMonth(), 1);
  cal.mini = m;
  const [rs, re] = calRange();
  const today = new Date();
  let d = monday(m);
  let cells = '';
  for (let i = 0; i < 42; i++, d = addDays(d, 1)) {
    const cls = [d.getMonth() !== m.getMonth() ? 'other' : '', sameDay(d, today) ? 'today' : '', d >= rs && d < re ? 'insel' : ''].join(' ');
    cells += `<button class="${cls}" data-day="${ymd(d)}">${d.getDate()}</button>`;
  }
  return `<div class="mini">
    <div class="mini-head"><span>${MESES[m.getMonth()]} ${m.getFullYear()}</span>
      <button data-mini="-1" title="Mes anterior">${icon('chevleft')}</button><button data-mini="1" title="Mes siguiente">${icon('chevright')}</button></div>
    <div class="mini-grid">${['L', 'M', 'X', 'J', 'V', 'S', 'D'].map((x) => `<span>${x}</span>`).join('')}${cells}</div></div>`;
}

function onSideClick(e) {
  const mini = e.target.closest('[data-mini]');
  if (mini) {
    const m = PM.cal.mini;
    PM.cal.mini = new Date(m.getFullYear(), m.getMonth() + +mini.dataset.mini, 1);
    $('.mini').outerHTML = miniMonthHtml();
    return;
  }
  const day = e.target.closest('[data-day]');
  if (day) {
    PM.cal.date = fromYmd(day.dataset.day);
    if (PM.cal.view === 'month') PM.cal.mini = null;
    PM.cal.search = null;
    $('#search').value = '';
    $('#searchBox').classList.remove('has-text');
    return loadEvents();
  }
  const it = e.target.closest('.p-item[data-fid]');
  if (it) {
    const cur = PM.mod === 'contacts' ? PM.con : PM.task;
    cur.acc = it.dataset.acc;
    if (PM.mod === 'contacts') cur.folder = it.dataset.fid; else cur.list = it.dataset.fid;
    cur.sel = null;
    renderPimSide();
    reloadModule();
  }
}

function onSideChange(e) {
  const id = e.target.dataset.cal;
  if (!id) return;
  if (e.target.checked) PM.cal.hidden.delete(id); else PM.cal.hidden.add(id);
  localStorage.setItem('calHidden', JSON.stringify([...PM.cal.hidden]));
  loadEvents();
}

// ================================================================== CALENDARIO
function calRange() {
  const d = PM.cal.date, v = PM.cal.view;
  if (v === 'day') return [d, addDays(d, 1)];
  if (v === 'workweek') { const s = monday(d); return [s, addDays(s, 5)]; }
  if (v === 'week') { const s = monday(d); return [s, addDays(s, 7)]; }
  const s = monday(new Date(d.getFullYear(), d.getMonth(), 1));
  return [s, addDays(s, 42)];
}

function calTitle() {
  const [s, e0] = calRange();
  const e = addDays(e0, -1);
  if (PM.cal.view === 'day') return dayLong(s);
  if (PM.cal.view === 'month') { const d = PM.cal.date; return `${MESES[d.getMonth()]} de ${d.getFullYear()}`; }
  const wk = ` · semana ${isoWeek(s)}`;
  if (s.getMonth() === e.getMonth()) return `${s.getDate()}–${e.getDate()} de ${MESES[s.getMonth()]} de ${s.getFullYear()}${wk}`;
  if (s.getFullYear() === e.getFullYear()) return `${s.getDate()} de ${MESES[s.getMonth()]} – ${e.getDate()} de ${MESES[e.getMonth()]} de ${e.getFullYear()}${wk}`;
  return `${s.getDate()} de ${MESES[s.getMonth()]} de ${s.getFullYear()} – ${e.getDate()} de ${MESES[e.getMonth()]} de ${e.getFullYear()}${wk}`;
}

async function loadEvents() {
  if (PM.mod !== 'calendar') return;
  const cal = PM.cal;
  const token = ++cal.token;
  const [s, e] = calRange();
  const from = Math.floor(s.getTime() / 1000), to = Math.floor(e.getTime() / 1000);
  const byAcc = {};
  for (const c of allCalendars()) if (!cal.hidden.has(c.f.id)) (byAcc[c.acc] ||= []).push(c.f.id);
  let online = false;
  const res = await Promise.all(Object.entries(byAcc).map(([account, calendars]) =>
    invoke('list_events', { account, calendars, from, to })
      .then((r) => { online ||= r.online; return r.events.map((ev) => ({ ...ev, _acc: account })); })
      .catch((err) => { toast(String(err), true); return []; })));
  if (token !== cal.token || PM.mod !== 'calendar') return;
  cal.events = res.flat();
  cal.events.forEach((ev) => (ev._color = calColor(ev._acc, ev.calendar_id)));
  cal.online = online;
  renderCalendar();
  if ($('.mini')) $('.mini').outerHTML = miniMonthHtml();
}

function renderCalendar() {
  const main = $('#pimMain');
  const keepScroll = $('.tg-scroll', main)?.scrollTop;
  const view = PM.cal.view;
  const head = `<div class="cal-head">
    <button class="btn sm" data-act="today">Hoy</button>
    <button class="ibtn" data-act="prev" title="Anterior">${icon('chevleft')}</button>
    <button class="ibtn" data-act="next" title="Siguiente">${icon('chevright')}</button>
    <button class="cal-title" data-act="goto" title="Ir a una fecha">${esc(calTitle())}</button>
    ${PM.cal.online ? `<span class="cal-online" title="Este periodo está fuera de la caché: se ha consultado al servidor">${icon('cloud')} En el servidor</span>` : ''}
    ${view !== 'month' ? `<div class="cal-zoom" title="Escala de tiempo"><button class="ibtn" data-act="zoomOut" title="Reducir la escala de tiempo" ${HOUR_PX === HOUR_STEPS[0] ? 'disabled' : ''}>−</button><button class="ibtn" data-act="zoomIn" title="Ampliar la escala de tiempo" ${HOUR_PX === HOUR_STEPS.at(-1) ? 'disabled' : ''}>+</button></div>` : ''}
    <div class="seg sm">${[['day', 'Día'], ['workweek', 'Semana laboral'], ['week', 'Semana'], ['month', 'Mes']]
      .map(([v, l]) => `<button data-view="${v}" class="${view === v ? 'active' : ''}">${l}</button>`).join('')}</div>
  </div>`;
  main.innerHTML = `<div class="cal pane">${head}${view === 'month' ? monthHtml() : timeGridHtml()}</div>`;
  const sc = $('.tg-scroll', main);
  if (sc) {
    sc.scrollTop = keepScroll ?? calWorkHours()[0] * HOUR_PX - 4;
    // Las cabeceras dejan el hueco de la barra de desplazamiento para que las columnas coincidan
    const sb = sc.offsetWidth - sc.clientWidth;
    $$('.tg-top, .tg-allday', main).forEach((x) => (x.style.paddingRight = sb + 'px'));
  }
  placeNowLine();
  updatePimCommands();
}

function evClasses(ev) {
  return [
    ev.is_cancelled ? 'cancelled' : '',
    ev.my_response === 'declined' ? 'declined' : '',
    ev.my_response === 'tentative' || ev.show_as === 'tentative' ? 'tentative' : '',
    ev.show_as === 'free' ? 'free' : '',
    ev.show_as === 'oof' ? 'oof' : '',
    ev.my_response === 'none' && ev.is_meeting ? 'unanswered' : '',
  ].join(' ');
}

const isAllDayLike = (ev) => ev.all_day || ev.end - ev.start >= 86400;

function timeGridHtml() {
  const [s, e] = calRange();
  const days = [];
  for (let d = s; d < e; d = addDays(d, 1)) days.push(d);
  const today = new Date();
  const evs = PM.cal.events;

  // Fila de día completo
  const allday = days.map((d) => {
    const ds = d.getTime() / 1000, de = addDays(d, 1).getTime() / 1000;
    const list = evs.map((ev, i) => [ev, i]).filter(([ev]) => isAllDayLike(ev) && ev.start < de && ev.end > ds);
    return `<div class="ad-cell">${list.map(([ev, i]) =>
      `<div class="ev-chip ${evClasses(ev)}" data-ev="${i}" style="--c:${ev._color}" title="${esc(ev.subject)}">${esc(ev.subject || '(sin asunto)')}</div>`).join('')}</div>`;
  }).join('');

  // Columnas con horas
  const cols = days.map((d) => {
    const ds = d.getTime() / 1000, de = addDays(d, 1).getTime() / 1000;
    const segs = evs.map((ev, i) => ({ ev, i })).filter(({ ev }) => !isAllDayLike(ev) && ev.start < de && ev.end > ds)
      .map((x) => ({ ...x, s: Math.max(x.ev.start, ds), e: Math.min(Math.max(x.ev.end, x.ev.start + 60), de) }));
    layoutSegs(segs);
    const blocks = segs.map(({ ev, i, s: ss, e: ee, col, n }) => {
      const top = ((ss - ds) / 3600) * HOUR_PX;
      const h = Math.max(((ee - ss) / 3600) * HOUR_PX - 2, 18);
      const st = tsDate(ev.start), en = tsDate(ev.end);
      // «Unirse» en las reuniones en línea desde 15 minutos antes hasta que terminan (como Teams)
      const now = Date.now() / 1000;
      const join = ev.online_url && now >= ev.start - 900 && now < ev.end ? `<button class="ev-join" data-join="${i}" title="Unirse a la reunión">${icon('video')} Unirse</button>` : '';
      return `<div class="ev ${evClasses(ev)} ${h < 36 ? 'short' : ''}" data-ev="${i}" style="top:${top}px;height:${h}px;left:calc(${(col / n) * 100}% + 1px);width:calc(${100 / n}% - 4px);--c:${ev._color}"
        title="${esc(`${ev.subject}\n${hm(st)} – ${hm(en)}${ev.location ? '\n' + ev.location : ''}${ev.private ? '\nPrivado' : ''}`)}">
        <b>${ev.private ? `<i class="ev-priv" title="Privado">${icon('shield')}</i>` : ''}${esc(ev.subject || '(sin asunto)')}</b>${h >= 36 ? `<span>${hm(st)} – ${hm(en)}</span>` : ''}${ev.location && h >= 52 ? `<span>${esc(ev.location)}</span>` : ''}
        ${join}${ev.is_recurring ? `<i class="rec">${icon('repeat')}</i>` : ''}${ev.end <= de ? '<i class="ev-grip" title="Arrastre para cambiar la duración"></i>' : ''}</div>`;
    }).join('');
    return `<div class="tg-col ${sameDay(d, today) ? 'today' : ''} ${d.getDay() % 6 === 0 ? 'weekend' : ''}" data-date="${ymd(d)}">${blocks}</div>`;
  }).join('');

  const hours = Array.from({ length: 24 }, (_, h) => `<div class="tg-hour">${h ? `${h}:00` : ''}</div>`).join('');
  const heads = days.map((d) => `<div class="tg-dh ${sameDay(d, today) ? 'today' : ''}" data-goto="${ymd(d)}">
    <span class="num">${d.getDate()}</span><span>${DIAS_L[d.getDay()]}</span></div>`).join('');
  const cs = `grid-template-columns: 52px repeat(${days.length}, 1fr)`;
  const [ws, we] = calWorkHours();
  return `<div class="tg" style="--hp:${HOUR_PX}px;--ws:${ws * HOUR_PX}px;--we:${we * HOUR_PX}px">
    <div class="tg-top" style="${cs}"><div></div>${heads}</div>
    <div class="tg-allday" style="${cs}"><div class="tg-adl">Todo el día</div>${allday}</div>
    <div class="tg-scroll"><div class="tg-body" style="${cs};height:${24 * HOUR_PX}px"><div class="tg-hours">${hours}</div>${cols}</div></div>
  </div>`;
}

/** Distribuye en columnas los eventos que se solapan. */
function layoutSegs(segs) {
  segs.sort((a, b) => a.s - b.s || b.e - a.e);
  let cluster = [], ends = [], clusterEnd = -1;
  const flush = () => { cluster.forEach((x) => (x.n = ends.length)); cluster = []; ends = []; clusterEnd = -1; };
  for (const x of segs) {
    const xe = Math.max(x.e, x.s + 1200);
    if (cluster.length && x.s >= clusterEnd) flush();
    let c = ends.findIndex((end) => end <= x.s);
    if (c < 0) { c = ends.length; ends.push(xe); } else ends[c] = xe;
    x.col = c;
    cluster.push(x);
    clusterEnd = Math.max(clusterEnd, xe);
  }
  flush();
}

function placeNowLine() {
  $$('.now-line').forEach((n) => n.remove());
  const col = $('.tg-col.today');
  if (!col) return;
  const n = new Date();
  const line = document.createElement('div');
  line.className = 'now-line';
  line.style.top = ((n.getHours() * 60 + n.getMinutes()) / 60) * HOUR_PX + 'px';
  col.appendChild(line);
}

function monthHtml() {
  const [s] = calRange();
  const m = PM.cal.date.getMonth();
  const today = new Date();
  const evs = PM.cal.events;
  let cells = '';
  for (let i = 0; i < 42; i++) {
    const d = addDays(s, i);
    const ds = d.getTime() / 1000, de = addDays(d, 1).getTime() / 1000;
    const list = evs.map((ev, idx) => [ev, idx]).filter(([ev]) => ev.start < de && ev.end > ds)
      .sort(([a], [b]) => (isAllDayLike(b) - isAllDayLike(a)) || a.start - b.start);
    const shown = list.slice(0, 3).map(([ev, idx]) => {
      const t = isAllDayLike(ev) ? '' : `<em>${hm(tsDate(Math.max(ev.start, ds)))}</em> `;
      return `<div class="ev-chip ${isAllDayLike(ev) ? '' : 'timed'} ${evClasses(ev)}" data-ev="${idx}" style="--c:${ev._color}" title="${esc(ev.subject)}">${t}${esc(ev.subject || '(sin asunto)')}</div>`;
    }).join('');
    const more = list.length > 3 ? `<div class="more" data-goto="${ymd(d)}">${list.length - 3} más</div>` : '';
    const wk = i % 7 === 0 ? `<span class="m-wk" title="Semana ${isoWeek(d)}">S${isoWeek(d)}</span>` : '';
    cells += `<div class="m-cell ${d.getMonth() !== m ? 'other' : ''} ${sameDay(d, today) ? 'today' : ''}" data-date="${ymd(d)}">
      <div class="m-top"><div class="m-num" data-goto="${ymd(d)}">${d.getDate() === 1 ? `${d.getDate()} ${MESES[d.getMonth()].slice(0, 3)}` : d.getDate()}</div>${wk}</div>${shown}${more}</div>`;
  }
  return `<div class="month"><div class="m-dows">${DIAS_L.slice(1).concat(DIAS_L[0]).map((x) => `<div>${x}</div>`).join('')}</div>
    <div class="m-grid">${cells}</div></div>`;
}

// ---------------------------------------------------------------- búsqueda en el calendario
async function runCalSearch(q) {
  const res = await Promise.all(S.accounts.map((a) => invoke('search_events', { account: a.id, query: q })
    .then((l) => l.map((ev) => ({ ...ev, _acc: a.id, _color: calColor(a.id, ev.calendar_id) }))).catch(() => [])));
  if (PM.mod !== 'calendar') return;
  const results = res.flat().sort((a, b) => b.start - a.start);
  PM.cal.search = { q, results };
  PM.cal.events = results;
  const now = Date.now() / 1000;
  $('#pimMain').innerHTML = `<div class="cal pane"><div class="cal-head"><div class="cal-title">Resultados para «${esc(q)}»</div>
    <button class="btn sm" data-act="closeSearch">Cerrar la búsqueda</button></div>
    <div class="cal-results">${results.length ? results.map((ev, i) => `<div class="cr ${ev.end < now ? 'past' : ''}" data-ev="${i}" style="--c:${ev._color}">
      <div class="cr-bar"></div><div class="cr-main"><b>${esc(ev.subject || '(sin asunto)')}</b>
      <span>${esc(evWhen(ev))}${ev.location ? ' · ' + esc(ev.location) : ''}</span></div></div>`).join('')
      : `<div class="empty">${icon('calendar')}<div class="big">No hay eventos</div><div>La búsqueda abarca el periodo guardado en la caché.</div></div>`}</div></div>`;
  updatePimCommands();
}

// ---------------------------------------------------------------- interacción
function onMainClick(e) {
  // Al terminar de arrastrar una cita no se abre
  if (PM.mod === 'calendar' && calDragJustEnded()) return;
  const join = e.target.closest('[data-join]');
  if (join && PM.mod === 'calendar') {
    const ev = PM.cal.events[+join.dataset.join];
    return invoke('open_url', { url: ev.online_url }).catch((x) => toast(String(x), true));
  }
  const act = e.target.closest('[data-act]');
  if (act) {
    if (act.dataset.act === 'closeSearch') return clearSearch();
    return pimCommand(act.dataset.act);
  }
  const v = e.target.closest('[data-view]');
  if (v) return pimCommand('v' + v.dataset.view);
  if (PM.mod === 'calendar') {
    const ev = e.target.closest('[data-ev]');
    if (ev) {
      const item = PM.cal.events[+ev.dataset.ev];
      if (PM.cal.search) { PM.cal.date = startOfDay(tsDate(item.start)); }
      return showEvent(item);
    }
    const g = e.target.closest('[data-goto]');
    if (g) { PM.cal.date = fromYmd(g.dataset.goto); PM.cal.view = 'day'; localStorage.setItem('calView', 'day'); return loadEvents(); }
    return;
  }
  if (PM.mod === 'contacts') return onContactsClick(e);
  if (PM.mod === 'tasks') return onTasksClick(e);
}

function onMainDblClick(e) {
  if (PM.mod !== 'calendar' || e.target.closest('[data-ev], [data-goto]')) return;
  const col = e.target.closest('.tg-col');
  if (col) {
    const r = col.getBoundingClientRect();
    const min = Math.floor(((e.clientY - r.top) / HOUR_PX) * 2) * 30;
    const s = fromYmd(col.dataset.date);
    s.setMinutes(min);
    return editEvent(null, { start: s, end: new Date(s.getTime() + 3600000), allDay: false });
  }
  const cell = e.target.closest('.m-cell, .ad-cell');
  if (cell) {
    let date = cell.dataset.date;
    if (!date) { const i = [...cell.parentNode.querySelectorAll('.ad-cell')].indexOf(cell); date = ymd(addDays(calRange()[0], i)); }
    const s = fromYmd(date);
    editEvent(null, { start: s, end: addDays(s, 1), allDay: true });
  }
}

function onMainKey(e) {
  if (PM.mod === 'tasks' && e.target.id === 'taskAdd' && e.key === 'Enter') {
    e.preventDefault();
    const v = e.target.value.trim();
    if (v) { e.target.value = ''; quickAddTask(v); }
  }
}

const RESP_LABEL = { accepted: 'Ha aceptado', tentative: 'Ha aceptado provisionalmente', declined: 'Ha rechazado', none: 'No ha respondido', organizer: 'Usted es el organizador' };
const ATT_ICON = { accepted: ['check', 'ok'], tentative: ['tentative', 'tent'], declined: ['close', 'no'], none: ['circle', 'none'], organizer: ['star', 'ok'] };

async function showEvent(summary) {
  let ev = summary;
  try {
    ev = { ...summary, ...(await invoke('get_event', { account: summary._acc, id: summary.id })) };
  } catch (err) {
    if (!summary.has_details) toast(`Sin conexión: se muestran solo los datos en caché (${err})`, true);
  }
  ev._acc = summary._acc;
  ev._color = calColor(ev._acc, ev.calendar_id || summary.calendar_id);
  if (!ev.calendar_id) ev.calendar_id = summary.calendar_id;
  const organizer = ev.my_response === 'organizer' || !ev.is_meeting;
  const att = ev.attendees || [];
  const body = `<div class="ev-peek" style="--c:${ev._color}">
    ${ev.is_cancelled ? '<div class="ep-cancel">Este evento se ha cancelado.</div>' : ''}
    <div class="ep-row">${icon('clock')}<span>${esc(evWhen(ev))}</span></div>
    ${ev.is_recurring ? `<div class="ep-row">${icon('repeat')}<span>Repetición de una serie periódica</span></div>` : ''}
    ${ev.location ? `<div class="ep-row">${icon('location')}<span>${esc(ev.location)}</span></div>` : ''}
    ${ev.online_url ? `<div class="ep-row">${icon('video')}<button class="btn primary sm" id="epJoin">Unirse a la reunión</button></div>` : ''}
    <div class="ep-row">${icon('calendar')}<span>${esc(calName(ev._acc, ev.calendar_id) || 'Calendario')} · ${esc(accLabel(ev._acc))}</span></div>
    ${ev.reminder != null ? `<div class="ep-row">${icon('bell')}<span>Aviso ${esc(reminderLabel(ev.reminder).toLowerCase())}</span></div>` : ''}
    ${ev.private ? `<div class="ep-row">${icon('shield')}<span>Privado: los demás solo ven que está ocupado</span></div>` : ''}
    ${ev.is_meeting ? `<div class="ep-row">${icon('people')}<div class="ep-people">
      ${ev.organizer?.email || ev.organizer?.name ? `<div>${avatarHtml(ev.organizer, 'sm')}<span>${esc(display(ev.organizer))}<small>Organizador</small></span></div>` : ''}
      ${att.map((a) => { const [ic, cls] = ATT_ICON[a.response] || ATT_ICON.none; return `<div>${avatarHtml(a, 'sm')}<span>${esc(display(a))}
        <small>${a.kind === 'optional' ? 'Opcional · ' : a.kind === 'resource' ? 'Recurso · ' : ''}${esc(RESP_LABEL[a.response] || '')}</small></span><i class="att ${cls}">${icon(ic)}</i></div>`; }).join('')}
      </div></div>` : ''}
    ${ev.is_meeting && !organizer ? `<div class="ep-resp">${esc(RESP_LABEL[ev.my_response] || '')}</div>` : ''}
    ${ev.body_html && ev.body_html.replace(/<[^>]*>|&nbsp;|\s/g, '') ? '<iframe class="ep-body"></iframe>' : ''}
  </div>`;
  const buttons = [];
  if (ev.is_meeting && !organizer && !ev.is_cancelled) {
    for (const [r, l] of [['accept', 'Aceptar'], ['tentative', 'Provisional'], ['decline', 'Rechazar']]) {
      buttons.push({ label: l, onClick: async (close, btn) => { btn.disabled = true; if (await respondEvent(ev, r)) close(); else btn.disabled = false; } });
    }
  }
  buttons.push({ label: 'Editar', primary: organizer, onClick: (close) => { close(); editEvent(ev); } });
  buttons.push({ label: 'Duplicar', onClick: (close) => { close(); duplicateEvent(ev); } });
  if (ev.is_meeting) buttons.push({ label: 'Responder a todos', onClick: (close) => { close(); mailAttendees(ev); } });
  buttons.push({ label: 'Eliminar', onClick: async (close) => { if (await deleteEvent(ev)) close(); } });
  buttons.push({ label: 'Cerrar', value: null });
  dialog(ev.subject || '(sin asunto)', body, buttons, 600);
  const ov = $$('.overlay').pop();
  const fr = $('.ep-body', ov);
  if (fr) setFrameHtml(fr, ev.body_html);
  $('#epJoin', ov)?.addEventListener('click', () => invoke('open_url', { url: ev.online_url }).catch((e) => toast(String(e), true)));
}

async function respondEvent(ev, response) {
  try {
    await invoke('respond_event', { account: ev._acc, id: ev.id, response, fromMessage: false });
    toast({ accept: 'Reunión aceptada', tentative: 'Aceptada provisionalmente', decline: 'Reunión rechazada' }[response] + '. Se ha enviado la respuesta al organizador.');
    if (response === 'decline') PM.cal.events = PM.cal.events.filter((x) => x.id !== ev.id);
    else { const x = PM.cal.events.find((x) => x.id === ev.id); if (x) x.my_response = response === 'accept' ? 'accepted' : 'tentative'; }
    if (PM.mod === 'calendar' && !PM.cal.search) renderCalendar();
    return true;
  } catch (e) { toast(String(e), true); return false; }
}

async function deleteEvent(ev) {
  const organizer = ev.my_response === 'organizer' || !ev.is_meeting;
  const notify = ev.is_meeting && organizer && (ev.attendees || []).length > 0;
  const text = notify ? `Se eliminará «${ev.subject}» y se enviará una cancelación a los asistentes.`
    : ev.is_meeting && !organizer ? `Se quitará «${ev.subject}» de su calendario sin avisar al organizador. Para avisarle, use «Rechazar».`
      : `¿Eliminar «${ev.subject || 'este evento'}»?`;
  if (!(await confirmDialog(ev.is_recurring ? 'Eliminar esta repetición' : 'Eliminar evento', text, notify ? 'Enviar cancelación' : 'Eliminar'))) return false;
  try {
    await invoke('delete_event', { account: ev._acc, id: ev.id, notifyAttendees: notify });
    PM.cal.events = PM.cal.events.filter((x) => x.id !== ev.id);
    if (PM.mod === 'calendar') PM.cal.search ? runCalSearch(PM.cal.search.q) : renderCalendar();
    toast('Evento eliminado.');
    return true;
  } catch (e) { toast(String(e), true); return false; }
}

const REMINDERS = [[null, 'Ninguno'], [0, 'A la hora de inicio'], [5, '5 minutos antes'], [10, '10 minutos antes'], [15, '15 minutos antes'],
  [30, '30 minutos antes'], [60, '1 hora antes'], [120, '2 horas antes'], [720, '12 horas antes'], [1080, '18 horas antes'],
  [1440, '1 día antes'], [2880, '2 días antes'], [10080, '1 semana antes']];
function reminderLabel(m) {
  return REMINDERS.find(([v]) => v === m)?.[1] || (m >= 60 && m % 60 === 0 ? `${m / 60} horas antes` : `${m} minutos antes`);
}
const SHOW_AS = [['free', 'Disponible'], ['elsewhere', 'Trabajando en otro lugar'], ['tentative', 'Provisional'], ['busy', 'Ocupado'], ['oof', 'Fuera de la oficina']];

/**
 * Editor de eventos y reuniones. ev: evento existente (con detalles) o null;
 * def: {start, end, allDay, subject, body_html, acc} (los tres últimos, p. ej., al crear la cita desde un correo).
 */
function editEvent(ev, def = {}) {
  const cals = allCalendars().filter((c) => S.accounts.find((a) => a.id === c.acc));
  if (!cals.length) return toast('No hay calendarios: agregue una cuenta o espere a que termine la sincronización.', true);
  const organizer = !ev || ev.my_response === 'organizer' || !ev.is_meeting;
  const pick = cals.find((c) => ev && c.acc === ev._acc && c.f.id === ev.calendar_id)
    || cals.find((c) => c.acc === (def.acc || S.cur?.acc) && c.f.is_default) || cals.find((c) => c.f.is_default) || cals[0];
  let start = ev ? tsDate(ev.start) : def.start;
  let end = ev ? tsDate(ev.end) : def.end;
  const allDay = ev ? ev.all_day : !!def.allDay;
  const endShown = allDay ? addDays(end, -1) : end;
  const toList = (kind) => {
    if (!ev) return (kind === 'required' ? def.req : def.opt) || '';
    return (ev.attendees || []).filter((a) => a.kind === kind).map((a) => full(a)).join('; ') + ((ev.attendees || []).some((a) => a.kind === kind) ? '; ' : '');
  };
  const reminder = ev ? ev.reminder : def.reminder !== undefined ? def.reminder : 15;
  const groups = S.accounts.map((a) => {
    const list = cals.filter((c) => c.acc === a.id);
    return list.length ? `<optgroup label="${esc(a.label || a.email)}">${list.map((c) =>
      `<option value="${cals.indexOf(c)}" ${c === pick ? 'selected' : ''}>${esc(c.f.name)}</option>`).join('')}</optgroup>` : '';
  }).join('');
  const body = `<div class="ev-form">
    <div class="ef-row"><label>Calendario</label><select id="eCal" ${ev ? 'disabled' : ''}>${groups}</select></div>
    <div class="ef-row"><label>Título</label><input type="text" id="eSubj" value="${esc(ev?.subject || def.subject || '')}" placeholder="Agregar un título" ${organizer ? '' : 'disabled'}></div>
    <div class="ef-row ac"><label>Obligatorios</label><input type="text" id="eReq" value="${esc(toList('required'))}" placeholder="Invitar a asistentes (opcional)" ${organizer ? '' : 'disabled'} autocomplete="off"></div>
    <div class="ef-row ac"><label>Opcionales</label><input type="text" id="eOpt" value="${esc(toList('optional'))}" ${organizer ? '' : 'disabled'} autocomplete="off"></div>
    ${organizer ? `<div class="ef-row"><span></span><div class="ef-time"><button class="btn sm" id="eAvail" type="button" title="Asistente para programación: cuándo están libres los asistentes">${icon('people')} Ver disponibilidad</button></div></div>
    <div id="eAvailBox" class="hidden"></div>` : ''}
    <div class="ef-row"><label>Inicio</label><div class="ef-time">
      <input type="date" id="eSD" value="${ymd(start)}"><input type="time" id="eST" step="900" value="${pad(start.getHours())}:${pad(start.getMinutes())}">
      <label class="check"><input type="checkbox" id="eAll" ${allDay ? 'checked' : ''}> Todo el día</label></div></div>
    <div class="ef-row"><label>Fin</label><div class="ef-time">
      <input type="date" id="eED" value="${ymd(endShown)}"><input type="time" id="eET" step="900" value="${pad(end.getHours())}:${pad(end.getMinutes())}"></div></div>
    ${!ev ? `<div class="ef-row"><label>Repetir</label><div class="ef-time"><select id="eRep"></select>
      <span id="eRepEnd" class="ef-time hidden"><span class="ef-lbl">hasta</span><input type="date" id="eUntil" title="Último día (vacío: sin fin)"></span></div></div>` : ''}
    <div class="ef-row"><label>Ubicación</label><input type="text" id="eLoc" value="${esc(ev?.location || def.location || '')}" placeholder="Agregar una ubicación" ${organizer ? '' : 'disabled'}></div>
    <div class="ef-row"><span></span><div class="ef-time">
      <label class="check" title="Los demás solo ven que está ocupado, no el asunto ni los detalles"><input type="checkbox" id="ePriv" ${(ev ? ev.private : def.private) ? 'checked' : ''} ${organizer ? '' : 'disabled'}> ${icon('shield')} Privado</label>
      <label class="check hidden" id="eTeamsL" title="Crea el enlace para unirse a la reunión en Microsoft Teams"><input type="checkbox" id="eTeams" ${ev?.online_url ? 'checked disabled' : ''}> ${icon('teams')} Reunión de Teams</label></div></div>
    <div class="ef-row"><label>Mostrar como</label><div class="ef-time">
      <select id="eShow">${SHOW_AS.map(([v, l]) => `<option value="${v}" ${(ev?.show_as || def.show_as || 'busy') === v ? 'selected' : ''}>${l}</option>`).join('')}</select>
      <span class="ef-lbl">${icon('bell')}</span>
      <select id="eRem">${REMINDERS.map(([v, l]) => `<option value="${v ?? ''}" ${v === reminder ? 'selected' : ''}>${l}</option>`).join('')}
        ${reminder != null && !REMINDERS.some(([v]) => v === reminder) ? `<option value="${reminder}" selected>${reminderLabel(reminder)}</option>` : ''}</select></div></div>
    ${ev?.is_recurring ? '<div class="help">Pertenece a una serie periódica: solo se modificará esta repetición.</div>' : ''}
    ${!organizer ? '<div class="help">Es una reunión de otra persona: puede cambiar el aviso y cómo se muestra en su calendario.</div>' : ''}
    <div id="eBody" class="ev-body" contenteditable="${organizer}" data-placeholder="Agregar una descripción"></div>
    <div class="err-text" id="eErr"></div>
  </div>`;
  const hasAtt = () => parseAddresses($('#eReq', ov).value).length + parseAddresses($('#eOpt', ov).value).length > 0;
  const save = async (close, btn) => {
    const err = (t) => { $('#eErr', ov).textContent = t; };
    const c = cals[+$('#eCal', ov).value];
    const all = $('#eAll', ov).checked;
    let s, e;
    if (!$('#eSD', ov).value || !$('#eED', ov).value) return err('Indique las fechas de inicio y fin.');
    if (all) {
      s = fromYmd($('#eSD', ov).value);
      e = addDays(fromYmd($('#eED', ov).value), 1);
    } else {
      const [sh, sm] = ($('#eST', ov).value || '00:00').split(':').map(Number);
      const [eh, em] = ($('#eET', ov).value || '00:00').split(':').map(Number);
      s = fromYmd($('#eSD', ov).value); s.setHours(sh, sm);
      e = fromYmd($('#eED', ov).value); e.setHours(eh, em);
    }
    if (e <= s) return err('La finalización debe ser posterior al inicio.');
    const rem = $('#eRem', ov).value;
    const input = {
      id: ev?.id ?? null,
      calendar_id: c.f.id,
      subject: $('#eSubj', ov).value.trim(),
      location: $('#eLoc', ov).value.trim(),
      start_local: localStr(s),
      end_local: localStr(e),
      start: Math.floor(s.getTime() / 1000),
      end: Math.floor(e.getTime() / 1000),
      all_day: all,
      tz: TZ,
      required: parseAddresses($('#eReq', ov).value),
      optional: parseAddresses($('#eOpt', ov).value),
      body_html: $('#eBody', ov).innerHTML,
      show_as: $('#eShow', ov).value,
      reminder: rem === '' ? null : +rem,
      is_organizer: organizer,
      private: $('#ePriv', ov).checked,
      teams: !$('#eTeamsL', ov).classList.contains('hidden') && $('#eTeams', ov).checked && !$('#eTeams', ov).disabled,
      recurrence: null,
    };
    const rep = $('#eRep', ov)?.value;
    if (rep && rep !== 'none') {
      const until = $('#eUntil', ov).value;
      if (until && fromYmd(until) < startOfDay(s)) return err('La repetición debe terminar después del primer día.');
      input.recurrence = { freq: rep, interval: 1, start_date: ymd(s), until, count: 0 };
    }
    btn.disabled = true;
    err('');
    try {
      await invoke('save_event', { account: c.acc, event: input });
      close(true);
      toast(organizer && hasAtt() ? (ev ? 'Actualización enviada a los asistentes.' : 'Convocatoria enviada.') : 'Evento guardado.');
      PM.cal.date = startOfDay(s);
      if (PM.cal.hidden.delete(c.f.id)) localStorage.setItem('calHidden', JSON.stringify([...PM.cal.hidden]));
      if (PM.mod === 'calendar') { PM.cal.search = null; loadEvents(); renderPimSide(); }
    } catch (x) { btn.disabled = false; err(String(x)); }
  };
  dialog(ev ? (organizer ? 'Editar evento' : 'Opciones de la reunión') : 'Evento nuevo', body, [
    { label: 'Guardar', primary: true, onClick: save },
    { label: 'Cancelar', value: false },
  ], 680);
  const ov = $$('.overlay').pop();
  $('#eBody', ov).innerHTML = sanitizeHtml(ev?.body_html || def.body_html || '');
  attachAutocomplete($('#eReq', ov), $('#eReq', ov).parentNode);
  attachAutocomplete($('#eOpt', ov), $('#eOpt', ov).parentNode);
  const saveBtn = $('.btn.primary', ov);
  const label = () => { saveBtn.textContent = organizer && hasAtt() ? 'Enviar' : 'Guardar'; };
  ['#eReq', '#eOpt'].forEach((id) => $(id, ov).addEventListener('input', label));
  label();
  const syncAll = () => { const a = $('#eAll', ov).checked; $('#eST', ov).classList.toggle('hidden', a); $('#eET', ov).classList.toggle('hidden', a); };
  $('#eAll', ov).addEventListener('change', syncAll);
  syncAll();
  // Al mover el inicio, el final se desplaza conservando la duración
  const startVal = () => { const d = fromYmd($('#eSD', ov).value || ymd(start)); const [h, m] = ($('#eST', ov).value || '0:0').split(':').map(Number); d.setHours(h, m); return d; };
  let prevStart = startVal();
  const shift = () => {
    if (!$('#eSD', ov).value) return;
    const ns = startVal();
    const ed = fromYmd($('#eED', ov).value || ymd(ns));
    const [h, m] = ($('#eET', ov).value || '0:0').split(':').map(Number);
    ed.setHours(h, m);
    const ne = new Date(ed.getTime() + (ns - prevStart));
    $('#eED', ov).value = ymd(ne);
    $('#eET', ov).value = `${pad(ne.getHours())}:${pad(ne.getMinutes())}`;
    prevStart = ns;
  };
  $('#eSD', ov).addEventListener('change', shift);
  $('#eST', ov).addEventListener('change', shift);
  // «Repetir»: los textos dependen del día de inicio («Cada semana el jueves»…)
  const rep = $('#eRep', ov);
  if (rep) {
    const fill = () => {
      const d = fromYmd($('#eSD', ov).value || ymd(start));
      const cur = rep.value || 'none';
      rep.innerHTML = [['none', 'No se repite'], ['daily', 'Cada día'], ['weekdays', 'Cada día laborable (lunes a viernes)'],
        ['weekly', `Cada semana el ${DIAS_L[d.getDay()].toLowerCase()}`], ['monthly', `Cada mes el día ${d.getDate()}`],
        ['yearly', `Cada año el ${d.getDate()} de ${MESES[d.getMonth()]}`]].map(([v, l]) => `<option value="${v}" ${v === cur ? 'selected' : ''}>${l}</option>`).join('');
      $('#eRepEnd', ov).classList.toggle('hidden', rep.value === 'none');
    };
    fill();
    rep.addEventListener('change', fill);
    $('#eSD', ov).addEventListener('change', fill);
  }
  // Reunión de Teams: solo en cuentas de Microsoft 365 (Exchange Server no la crea)
  const teamsVis = () => {
    const c = cals[+$('#eCal', ov).value];
    const acc = S.accounts.find((a) => a.id === c?.acc);
    $('#eTeamsL', ov).classList.toggle('hidden', !organizer || acc?.kind !== 'graph');
  };
  $('#eCal', ov).addEventListener('change', teamsVis);
  teamsVis();
  if (def.teams && !$('#eTeamsL', ov).classList.contains('hidden')) $('#eTeams', ov).checked = true;
  // Asistente para programación
  $('#eAvail', ov)?.addEventListener('click', () => {
    const emails = [...parseAddresses($('#eReq', ov).value), ...parseAddresses($('#eOpt', ov).value)];
    const c = cals[+$('#eCal', ov).value];
    showAvailability(ov, c.acc, emails, startVal(), (ns) => {
      const dur = (() => { const ed = fromYmd($('#eED', ov).value); const [h, m] = ($('#eET', ov).value || '0:0').split(':').map(Number); ed.setHours(h, m); return ed - startVal(); })();
      const ne = new Date(ns.getTime() + Math.max(dur, 1800000));
      $('#eSD', ov).value = ymd(ns); $('#eST', ov).value = `${pad(ns.getHours())}:${pad(ns.getMinutes())}`;
      $('#eED', ov).value = ymd(ne); $('#eET', ov).value = `${pad(ne.getHours())}:${pad(ne.getMinutes())}`;
      prevStart = ns;
      $('#eRep', ov)?.dispatchEvent(new Event('change'));
    });
  });
  setTimeout(() => (organizer ? $('#eSubj', ov) : $('#eRem', ov)).focus(), 40);
}

// ---------------------------------------------------------------- avisos
const snoozed = JSON.parse(localStorage.getItem('remSnooze') || '{}');
const remKey = (r) => `${r.event.id}:${r.event.start}`;
let remList = [];
async function checkReminders() {
  const list = await invoke('due_reminders').catch(() => []);
  const now = Date.now() / 1000;
  for (const k of Object.keys(snoozed)) if (snoozed[k] < now - 86400) delete snoozed[k];
  localStorage.setItem('remSnooze', JSON.stringify(snoozed));
  remList = list.filter((r) => (snoozed[remKey(r)] || 0) <= now);
  renderReminders();
}

function renderReminders() {
  const box = $('#reminders');
  if (!remList.length) { box.classList.add('hidden'); box.innerHTML = ''; return; }
  const now = Date.now() / 1000;
  const when = (ev) => {
    const m = Math.round((ev.start - now) / 60);
    if (ev.all_day) return 'Todo el día';
    if (m > 1) return m >= 90 ? `Dentro de ${Math.round(m / 60)} h` : `Dentro de ${m} min`;
    if (m >= -1) return 'Ahora';
    return -m >= 90 ? `Hace ${Math.round(-m / 60)} h` : `Hace ${-m} min`;
  };
  box.innerHTML = `<div class="rm-head">${icon('bell')}<b>${remList.length === 1 ? '1 aviso' : `${remList.length} avisos`}</b>
    <button class="ibtn" data-rm="all" title="Descartar todos">${icon('close')}</button></div>
    ${remList.map((r, i) => `<div class="rm" style="--c:${calColor(r.account, r.event.calendar_id)}">
      <div class="rm-main" data-rmopen="${i}"><b>${esc(r.event.subject || '(sin asunto)')}</b>
        <span>${esc(when(r.event))} · ${hm(tsDate(r.event.start))}${r.event.location ? ' · ' + esc(r.event.location) : ''}</span></div>
      ${r.event.online_url ? `<button class="btn sm" data-rmjoin="${i}">Unirse</button>` : ''}
      <select data-rmsnooze="${i}" title="Posponer"><option value="">Posponer…</option><option value="5">5 min</option><option value="10">10 min</option>
        <option value="15">15 min</option><option value="60">1 hora</option><option value="start">Hasta el inicio</option></select>
      <button class="btn sm" data-rmdismiss="${i}">Descartar</button></div>`).join('')}`;
  box.classList.remove('hidden');
  box.onclick = (e) => {
    const t = e.target.closest('[data-rm],[data-rmopen],[data-rmjoin],[data-rmdismiss]');
    if (!t) return;
    if (t.dataset.rm === 'all') { remList.forEach((r) => (snoozed[remKey(r)] = r.event.end)); }
    if (t.dataset.rmdismiss) { const r = remList[+t.dataset.rmdismiss]; snoozed[remKey(r)] = r.event.end; }
    if (t.dataset.rmjoin) { invoke('open_url', { url: remList[+t.dataset.rmjoin].event.online_url }).catch((x) => toast(String(x), true)); return; }
    if (t.dataset.rmopen) {
      const r = remList[+t.dataset.rmopen];
      setModule('calendar').then(() => { PM.cal.date = startOfDay(tsDate(r.event.start)); loadEvents(); });
      showEvent({ ...r.event, _acc: r.account });
      return;
    }
    localStorage.setItem('remSnooze', JSON.stringify(snoozed));
    checkReminders();
  };
  box.onchange = (e) => {
    const s = e.target.dataset.rmsnooze;
    if (s == null || !e.target.value) return;
    const r = remList[+s];
    const v = e.target.value;
    snoozed[remKey(r)] = v === 'start' ? r.event.start - 60 : Date.now() / 1000 + +v * 60;
    localStorage.setItem('remSnooze', JSON.stringify(snoozed));
    checkReminders();
  };
}

// ================================================================== CONTACTOS
const bestName = (c) => (c.display_name || [c.given_name, c.surname].filter(Boolean).join(' ') || c.company || c.emails?.[0] || '').trim();
const contactAddress = (c) => { const n = bestName(c), e = c.emails?.[0] || ''; return n && n !== e ? `${n} <${e}>` : e; };
const letterOf = (s) => { const l = (s || '#').normalize('NFD').replace(/[̀-ͯ]/g, '')[0]?.toUpperCase() || '#'; return /[A-ZÑ]/.test(l) ? l : '#'; };

function ensureContactFolder() {
  const c = PM.con;
  if (c.acc && foldersOf(c.acc, 'contacts').some((f) => f.id === c.folder)) return true;
  for (const a of S.accounts) {
    const list = foldersOf(a.id, 'contacts');
    const f = list.find((x) => x.is_default) || list[0];
    if (f) { c.acc = a.id; c.folder = f.id; renderPimSide(); return true; }
  }
  return false;
}

async function loadContacts(keep = false) {
  const c = PM.con;
  if (!ensureContactFolder()) {
    $('#pimMain').innerHTML = `<div class="pane fillpane"><div class="empty">${icon('people')}<div class="big">No hay contactos</div><div>Todavía no se han sincronizado carpetas de contactos.</div></div></div>`;
    c.items = []; updatePimCommands(); return;
  }
  const token = ++c.token;
  const items = await invoke('list_contacts', { account: c.acc, folder: c.folder, query: c.query }).catch((e) => { toast(String(e), true); return []; });
  if (token !== c.token || PM.mod !== 'contacts') return;
  items.sort((a, b) => bestName(a).localeCompare(bestName(b), 'es', { sensitivity: 'base' }));
  c.items = items;
  c.sel = keep && c.sel ? items.find((x) => x.id === c.sel.id) || null : null;
  if (!c.sel && items.length && !c.query) c.sel = items[0];
  if (!c.sel && items.length === 1) c.sel = items[0];
  renderContacts();
}

function renderContacts() {
  const c = PM.con;
  const folder = foldersOf(c.acc, 'contacts').find((f) => f.id === c.folder);
  let last = null, rows = '';
  for (const ct of c.items) {
    const n = bestName(ct) || '(sin nombre)';
    const l = letterOf(n);
    if (l !== last) { rows += `<div class="group">${l}</div>`; last = l; }
    rows += `<div class="ct ${c.sel?.id === ct.id ? 'selected' : ''}" data-ct="${esc(ct.id)}">${avatarHtml({ name: n, email: ct.emails?.[0] })}
      <div class="ct-main"><div class="ct-name">${esc(n)}</div><div class="ct-sub">${esc(ct.emails?.[0] || ct.company || ct.mobile_phone || ct.business_phone || '')}</div></div></div>`;
  }
  $('#pimMain').innerHTML = `<div class="split2">
    <section class="pane side-list"><div class="list-head"><div class="title">${esc(folder?.name || 'Contactos')}</div>
      <button class="btn sm primary" data-act="newContact">${icon('plus')} Nuevo</button></div>
      <div class="scroll" tabindex="0">${rows || `<div class="list-foot">${c.query ? 'Ningún contacto coincide con la búsqueda.' : 'Esta carpeta está vacía.'}</div>`}</div></section>
    <section class="pane detail" id="ctCard"></section></div>`;
  renderContactCard();
  updatePimCommands();
}

function moveContactSel(dir) {
  const c = PM.con;
  if (!c.items.length) return;
  const i = c.items.findIndex((x) => x.id === c.sel?.id);
  c.sel = c.items[Math.max(0, Math.min(c.items.length - 1, i + dir))];
  $$('.ct').forEach((r) => r.classList.toggle('selected', r.dataset.ct === c.sel.id));
  $(`.ct[data-ct="${CSS.escape(c.sel.id)}"]`)?.scrollIntoView({ block: 'nearest' });
  renderContactCard();
  updatePimCommands();
}

function renderContactCard() {
  const box = $('#ctCard');
  if (!box) return;
  const ct = PM.con.sel;
  if (!ct) { box.innerHTML = `<div class="empty">${icon('people')}<div class="big">Seleccione un contacto</div></div>`; return; }
  const n = bestName(ct) || '(sin nombre)';
  const role = [ct.job_title, ct.department, ct.company].filter(Boolean).join(' · ');
  const addr = [ct.street, [ct.postal_code, ct.city].filter(Boolean).join(' '), ct.state, ct.country].filter(Boolean).join(', ');
  const row = (ic, label, value, attrs = '') => value ? `<div class="cc-row">${icon(ic)}<div><small>${label}</small><div ${attrs}>${esc(value)}</div></div></div>` : '';
  const bday = ct.birthday ? (() => { const d = fromYmd(ct.birthday); return `${d.getDate()} de ${MESES[d.getMonth()]}${d.getFullYear() > 1604 ? ` de ${d.getFullYear()}` : ''}`; })() : '';
  box.innerHTML = `<div class="cc">
    <div class="cc-head">${avatarHtml({ name: n, email: ct.emails?.[0] }, 'xl')}<div><h2>${esc(n)}</h2><div class="cc-role">${esc(role)}</div>
      <div class="cc-actions">
        ${ct.emails?.length ? `<button class="btn sm primary" data-act="mailContact">${icon('newmail')} Enviar correo</button>` : ''}
        <button class="btn sm" data-act="editContact">${icon('edit')} Editar</button>
        <button class="btn sm" data-act="deleteContact">${icon('trash')} Eliminar</button></div></div></div>
    <h4>Información de contacto</h4>
    ${(ct.emails || []).map((e, i) => row('mail', i ? `Correo electrónico ${i + 1}` : 'Correo electrónico', e, `class="link" data-mailto="${esc(e)}"`)).join('')}
    ${row('phone', 'Móvil', ct.mobile_phone)}${row('phone', 'Teléfono del trabajo', ct.business_phone)}${row('phone', 'Teléfono particular', ct.home_phone)}
    ${row('building', 'Dirección', addr)}${row('cake', 'Cumpleaños', bday)}
    ${ct.notes ? `<h4>Notas</h4><div class="cc-notes">${esc(ct.notes)}</div>` : ''}
  </div>`;
}

function onContactsClick(e) {
  const r = e.target.closest('[data-ct]');
  if (r) {
    PM.con.sel = PM.con.items.find((x) => x.id === r.dataset.ct) || null;
    $$('.ct').forEach((x) => x.classList.toggle('selected', x === r));
    renderContactCard();
    updatePimCommands();
    return;
  }
  const m = e.target.closest('[data-mailto]');
  if (m) {
    const n = bestName(PM.con.sel);
    compose('new', null, n ? `${n} <${m.dataset.mailto}>` : m.dataset.mailto);
  }
}

function editContact(ct) {
  if (!ct && !ensureContactFolder()) return toast('No hay ninguna carpeta de contactos.', true);
  const v = { emails: [], ...(ct || {}) };
  // Contactos con solo el nombre para mostrar: se reparte en nombre y apellidos para editarlo
  if (!v.given_name && !v.surname && v.display_name && !v.display_name.includes('@')) {
    const dn = v.display_name.trim();
    const m = dn.match(/^([^,]+),\s*(.+)$/); // «Apellidos, Nombre»
    if (m) { v.given_name = m[2]; v.surname = m[1]; } else { const i = dn.indexOf(' '); v.given_name = i > 0 ? dn.slice(0, i) : dn; v.surname = i > 0 ? dn.slice(i + 1) : ''; }
  }
  const f = (id, label, val, type = 'text') => `<div class="field"><label>${label}</label><input type="${type}" id="${id}" value="${esc(val || '')}" autocomplete="off"></div>`;
  const body = `<div class="cform">
    <div class="cgrid">${f('cGiven', 'Nombre', v.given_name)}${f('cSur', 'Apellidos', v.surname)}</div>
    <div class="cgrid">${f('cCompany', 'Empresa', v.company)}${f('cJob', 'Cargo', v.job_title)}</div>
    ${f('cDept', 'Departamento', v.department)}
    <div class="cgrid">${f('cMail1', 'Correo electrónico', v.emails[0])}${f('cMail2', 'Correo electrónico 2', v.emails[1])}</div>
    ${v.emails[2] ? f('cMail3', 'Correo electrónico 3', v.emails[2]) : '<input type="hidden" id="cMail3" value="">'}
    <div class="cgrid">${f('cMobile', 'Móvil', v.mobile_phone, 'tel')}${f('cWork', 'Teléfono del trabajo', v.business_phone, 'tel')}</div>
    ${f('cHome', 'Teléfono particular', v.home_phone, 'tel')}
    ${f('cStreet', 'Calle', v.street)}
    <div class="cgrid3">${f('cZip', 'Código postal', v.postal_code)}${f('cCity', 'Ciudad', v.city)}${f('cState', 'Provincia', v.state)}</div>
    <div class="cgrid">${f('cCountry', 'País o región', v.country)}<div class="field"><label>Cumpleaños</label><input type="date" id="cBday" value="${esc(v.birthday || '')}"></div></div>
    <div class="field"><label>Notas</label><textarea id="cNotes">${esc(v.notes || '')}</textarea></div>
    <div class="err-text" id="cErr"></div></div>`;
  dialog(ct ? 'Editar contacto' : 'Contacto nuevo', body, [
    {
      label: 'Guardar', primary: true, onClick: async (close, btn, ov) => {
        const g = (id) => $('#' + id, ov).value.trim();
        const contact = {
          ...v,
          id: v.id || '',
          folder_id: v.folder_id || PM.con.folder,
          display_name: '',
          given_name: g('cGiven'), surname: g('cSur'), company: g('cCompany'), job_title: g('cJob'), department: g('cDept'),
          emails: [g('cMail1'), g('cMail2'), g('cMail3')].filter(Boolean),
          mobile_phone: g('cMobile'), business_phone: g('cWork'), home_phone: g('cHome'),
          street: g('cStreet'), postal_code: g('cZip'), city: g('cCity'), state: g('cState'), country: g('cCountry'),
          birthday: g('cBday'), notes: $('#cNotes', ov).value,
        };
        if (!contact.display_name) contact.display_name = [contact.given_name, contact.surname].filter(Boolean).join(' ') || contact.company || contact.emails[0] || '';
        btn.disabled = true;
        try {
          const saved = await invoke('save_contact', { account: PM.con.acc, contact });
          close(true);
          toast('Contacto guardado.');
          PM.con.sel = saved;
          loadContacts(true);
        } catch (x) { btn.disabled = false; $('#cErr', ov).textContent = String(x); }
      },
    },
    { label: 'Cancelar', value: false },
  ], 640);
}

async function deleteContact(ct, hard = false) {
  const who = bestName(ct) || 'este contacto';
  if (!(await confirmDialog(hard ? 'Eliminar definitivamente' : 'Eliminar contacto',
    hard ? `¿Eliminar definitivamente a ${who}? No pasará por Elementos eliminados.` : `¿Eliminar a ${who}? Irá a Elementos eliminados.`,
    hard ? 'Eliminar definitivamente' : 'Eliminar'))) return;
  try {
    await invoke('delete_contact', { account: PM.con.acc, id: ct.id, hard });
    const i = PM.con.items.findIndex((x) => x.id === ct.id);
    PM.con.items.splice(i, 1);
    PM.con.sel = PM.con.items[Math.min(i, PM.con.items.length - 1)] || null;
    renderContacts();
    toast('Contacto eliminado.');
  } catch (e) { toast(String(e), true); }
}

// ================================================================== TAREAS
const STATUS = [['not_started', 'No iniciada'], ['in_progress', 'En curso'], ['waiting', 'Esperando a otra persona'], ['deferred', 'Aplazada'], ['completed', 'Completada']];

function ensureTaskList() {
  const t = PM.task;
  if (t.acc && foldersOf(t.acc, 'tasks').some((f) => f.id === t.list)) return true;
  for (const a of S.accounts) {
    const list = foldersOf(a.id, 'tasks');
    const f = list.find((x) => x.is_default) || list[0];
    if (f) { t.acc = a.id; t.list = f.id; renderPimSide(); return true; }
  }
  return false;
}

async function loadTasks(keep = false) {
  const t = PM.task;
  if (!ensureTaskList()) {
    $('#pimMain').innerHTML = `<div class="pane fillpane"><div class="empty">${icon('tasks')}<div class="big">No hay listas de tareas</div><div>Todavía no se han sincronizado carpetas de tareas.</div></div></div>`;
    t.items = []; updatePimCommands(); return;
  }
  const token = ++t.token;
  const items = await invoke('list_tasks', { account: t.acc, list: t.list }).catch((e) => { toast(String(e), true); return []; });
  if (token !== t.token || PM.mod !== 'tasks') return;
  t.items = items;
  t.sel = keep && t.sel ? items.find((x) => x.id === t.sel.id) || null : null;
  renderTasks();
}

function visibleTasks() {
  const t = PM.task;
  const q = t.query.toLowerCase().normalize('NFD').replace(/[̀-ͯ]/g, '');
  const norm = (s) => (s || '').toLowerCase().normalize('NFD').replace(/[̀-ͯ]/g, '');
  const imp = (x) => (x.importance === 'high' ? 0 : x.importance === 'low' ? 2 : 1);
  return t.items
    .filter((x) => t.filter === 'all' || (t.filter === 'completed') === (x.status === 'completed'))
    .filter((x) => !q || norm(x.subject).includes(q) || norm(x.notes).includes(q))
    .sort((a, b) => {
      if (t.filter === 'completed' || (a.status === 'completed' && b.status === 'completed')) return b.completed - a.completed;
      if ((a.status === 'completed') !== (b.status === 'completed')) return a.status === 'completed' ? 1 : -1;
      return (a.due || '9999') .localeCompare(b.due || '9999') || imp(a) - imp(b) || b.created - a.created;
    });
}

function dueLabel(t) {
  if (!t.due) return ['', ''];
  const d = fromYmd(t.due), today = startOfDay(new Date());
  const diff = Math.round((d - today) / 86400000);
  const late = diff < 0 && t.status !== 'completed';
  if (diff === 0) return ['Vence hoy', 'soon'];
  if (diff === 1) return ['Vence mañana', ''];
  if (diff < 0) return [`Venció el ${dayShort(d)}`, late ? 'late' : ''];
  return [`Vence el ${dayShort(d)}${d.getFullYear() !== today.getFullYear() ? ' ' + d.getFullYear() : ''}`, ''];
}

function renderTasks() {
  const t = PM.task;
  const list = foldersOf(t.acc, 'tasks').find((f) => f.id === t.list);
  const items = visibleTasks();
  const rows = items.map((x) => {
    const [due, cls] = dueLabel(x);
    const done = x.status === 'completed';
    return `<div class="task ${done ? 'done' : ''} ${t.sel?.id === x.id ? 'selected' : ''}" data-task="${esc(x.id)}">
      <button class="tchk" data-tdone="${esc(x.id)}" title="${done ? 'Marcar como no completada' : 'Marcar como completada'}">${icon(done ? 'checkcircle' : 'circle')}</button>
      <div class="tt"><div class="ts">${esc(x.subject)}</div>
        <div class="tm">${due ? `<span class="${cls}">${icon('calendar')}${esc(due)}</span>` : ''}${x.status === 'in_progress' ? '<span>En curso</span>' : ''}
        ${x.notes ? `<span>${icon('note')}</span>` : ''}</div></div>
      <button class="tstar ${x.importance === 'high' ? 'on' : ''}" data-tstar="${esc(x.id)}" title="Importante">${icon(x.importance === 'high' ? 'starfill' : 'star')}</button></div>`;
  }).join('');
  $('#pimMain').innerHTML = `<div class="split2">
    <section class="pane side-list wide"><div class="list-head"><div class="title">${esc(list?.name || 'Tareas')}</div>
      ${[['pending', 'Pendientes'], ['completed', 'Completadas'], ['all', 'Todas']].map(([f, l]) => `<button class="pivot ${t.filter === f ? 'active' : ''}" data-tfilter="${f}">${l}</button>`).join('')}</div>
      <div class="task-add">${icon('plus')}<input type="text" id="taskAdd" placeholder="Agregar una tarea (Intro para guardar)" autocomplete="off"></div>
      <div class="scroll">${rows || `<div class="list-foot">${t.query ? 'Ninguna tarea coincide con la búsqueda.' : t.filter === 'completed' ? 'No hay tareas completadas.' : 'No hay tareas pendientes. ¡Buen trabajo!'}</div>`}</div></section>
    <section class="pane detail" id="taskDetail"></section></div>`;
  renderTaskDetail();
  updatePimCommands();
}

function renderTaskDetail() {
  const box = $('#taskDetail');
  if (!box) return;
  const x = PM.task.sel;
  if (!x) { box.innerHTML = `<div class="empty">${icon('tasks')}<div class="big">Seleccione una tarea</div><div>o escriba una nueva arriba.</div></div>`; return; }
  box.innerHTML = `<div class="tdetail">
    <div class="field"><label>Asunto</label><input type="text" id="tSubj" value="${esc(x.subject)}"></div>
    <div class="cgrid">
      <div class="field"><label>Estado</label><select id="tStatus">${STATUS.map(([v, l]) => `<option value="${v}" ${x.status === v ? 'selected' : ''}>${l}</option>`).join('')}</select></div>
      <div class="field"><label>Importancia</label><select id="tImp">${[['low', 'Baja'], ['normal', 'Normal'], ['high', 'Alta']].map(([v, l]) => `<option value="${v}" ${(x.importance || 'normal') === v ? 'selected' : ''}>${l}</option>`).join('')}</select></div>
    </div>
    <div class="field"><label>Fecha de vencimiento</label><input type="date" id="tDue" value="${esc(x.due || '')}"></div>
    <div class="field"><label>Notas</label><textarea id="tNotes" rows="8">${esc(x.notes || '')}</textarea></div>
    <div class="tinfo">${x.created ? `Creada el ${esc(longDate(x.created))}` : ''}${x.completed && x.status === 'completed' ? `<br>Completada el ${esc(longDate(x.completed))}` : ''}</div>
    <div class="tbtns"><button class="btn primary" id="tSave">Guardar</button><button class="btn" data-act="deleteTask">Eliminar</button></div></div>`;
  $('#tSave').addEventListener('click', async () => {
    const subject = $('#tSubj').value.trim();
    if (!subject) return toast('La tarea necesita un asunto.', true);
    await saveTask({ ...x, subject, status: $('#tStatus').value, importance: $('#tImp').value, due: $('#tDue').value, notes: $('#tNotes').value }, 'Tarea guardada.');
  });
}

function onTasksClick(e) {
  const f = e.target.closest('[data-tfilter]');
  if (f) { PM.task.filter = f.dataset.tfilter; return renderTasks(); }
  const d = e.target.closest('[data-tdone]');
  if (d) return toggleTaskDone(PM.task.items.find((x) => x.id === d.dataset.tdone));
  const s = e.target.closest('[data-tstar]');
  if (s) return toggleTaskStar(PM.task.items.find((x) => x.id === s.dataset.tstar));
  const r = e.target.closest('[data-task]');
  if (r) {
    PM.task.sel = PM.task.items.find((x) => x.id === r.dataset.task) || null;
    $$('.task').forEach((x) => x.classList.toggle('selected', x === r));
    renderTaskDetail();
    updatePimCommands();
  }
}

async function saveTask(task, msg) {
  try {
    const saved = await invoke('save_task', { account: PM.task.acc, task });
    const i = PM.task.items.findIndex((x) => x.id === task.id && task.id);
    if (i >= 0) PM.task.items[i] = saved; else PM.task.items.push(saved);
    if (!PM.task.sel || PM.task.sel.id === task.id) PM.task.sel = saved;
    renderTasks();
    if (msg) toast(msg);
    return saved;
  } catch (e) { toast(String(e), true); return null; }
}

function quickAddTask(subject) {
  if (!ensureTaskList()) return toast('No hay ninguna lista de tareas.', true);
  if (PM.task.filter === 'completed') PM.task.filter = 'pending';
  PM.task.sel = null;
  saveTask({ id: '', list_id: PM.task.list, subject, notes: '', due: '', status: 'not_started', importance: 'normal' }).then((t) => {
    if (t) { PM.task.sel = t; renderTasks(); $('#taskAdd')?.focus(); }
  });
}

function toggleTaskDone(x) {
  if (!x) return;
  const done = x.status !== 'completed';
  saveTask({ ...x, status: done ? 'completed' : 'not_started' }, done ? `Completada: «${x.subject}»` : null);
}

function toggleTaskStar(x) {
  if (!x) return;
  saveTask({ ...x, importance: x.importance === 'high' ? 'normal' : 'high' });
}

async function deleteTask(x, hard = false) {
  if (!(await confirmDialog(hard ? 'Eliminar definitivamente' : 'Eliminar tarea',
    hard ? `¿Eliminar definitivamente «${x.subject}»?` : `¿Eliminar «${x.subject}»?`, hard ? 'Eliminar definitivamente' : 'Eliminar'))) return;
  try {
    await invoke('delete_task', { account: PM.task.acc, list: PM.task.list, id: x.id, hard });
    PM.task.items = PM.task.items.filter((t) => t.id !== x.id);
    PM.task.sel = null;
    renderTasks();
    toast('Tarea eliminada.');
  } catch (e) { toast(String(e), true); }
}
