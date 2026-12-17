// Vista «Hoy»: el correo recibido hoy, la agenda del día y las tareas de hoy (y vencidas), todo operativo
// sin salir de la vista. Usa las funciones de pim.js (eventos y tareas) y common.js.

const TD = {
  day: null,          // fecha (medianoche local) que se muestra
  mail: [],           // resúmenes con _acc
  events: [],
  tasks: [],          // con _acc y _list
  sel: null,          // mensaje seleccionado { _acc, id, … }
  filter: 'all',      // all, unread
  query: '',
  token: 0,
  readTimer: null,
};

const tdRange = () => { const d = startOfDay(new Date()); return [d, addDays(d, 1)]; };
const tdNorm = (s) => (s || '').toLowerCase().normalize('NFD').replace(/[̀-ͯ]/g, '');
const tdMatch = (...vals) => !TD.query || vals.some((v) => tdNorm(v).includes(tdNorm(TD.query)));
const multiAcc = () => S.accounts.length > 1;

async function loadToday(keep = false) {
  if (PM.mod !== 'today') return;
  const token = ++TD.token;
  const [s, e] = tdRange();
  TD.day = s;
  const from = Math.floor(s / 1000), to = Math.floor(e / 1000);
  const accs = S.accounts.map((a) => a.id);
  const [mail, events, tasks] = await Promise.all([
    Promise.all(accs.map((account) => invoke('today_messages', { account, from, to })
      .then((l) => l.map((m) => ({ ...m, _acc: account }))).catch(() => []))),
    Promise.all(accs.map((account) => {
      const calendars = foldersOf(account, 'calendar').filter((f) => !PM.cal.hidden.has(f.id)).map((f) => f.id);
      if (!calendars.length) return [];
      return invoke('list_events', { account, calendars, from, to })
        .then((r) => r.events.map((ev) => ({ ...ev, _acc: account, _color: calColor(account, ev.calendar_id) }))).catch(() => []);
    })),
    Promise.all(accs.flatMap((account) => foldersOf(account, 'tasks').map((f) => invoke('list_tasks', { account, list: f.id })
      .then((l) => l.map((t) => ({ ...t, _acc: account, _list: f.id }))).catch(() => [])))),
  ]);
  if (token !== TD.token || PM.mod !== 'today') return;
  TD.mail = mail.flat().sort((a, b) => b.received - a.received);
  TD.events = events.flat().filter((ev) => !ev.is_cancelled || true).sort((a, b) => (isAllDayLike(b) - isAllDayLike(a)) || a.start - b.start);
  const today = ymd(s);
  TD.tasks = tasks.flat().filter((t) => t.status === 'completed'
    ? t.completed >= from
    : t.due && t.due <= today);
  if (TD.sel) {
    // Se conserva el mismo objeto del mensaje abierto (lo usan sus botones y el «marcar como leído»)
    const i = TD.mail.findIndex((m) => m.id === TD.sel.id && m._acc === TD.sel._acc);
    if (i >= 0) TD.mail[i] = Object.assign(TD.sel, TD.mail[i]); else TD.sel = null;
  }
  renderToday(keep);
}

function todayStatus() {
  const unread = TD.mail.filter((m) => !m.is_read).length;
  const pending = TD.tasks.filter((t) => t.status !== 'completed').length;
  return `Hoy: ${TD.mail.length} correos (${unread} sin leer) · ${TD.events.length} eventos · ${pending} tareas pendientes`;
}

function greeting() {
  const h = new Date().getHours();
  return h < 13 ? 'Buenos días' : h < 21 ? 'Buenas tardes' : 'Buenas noches';
}

function renderToday(keep = false) {
  const main = $('#pimMain');
  const mailScroll = keep ? $('.td-mail .scroll', main)?.scrollTop : 0;
  const unread = TD.mail.filter((m) => !m.is_read).length;
  const now = Date.now() / 1000;
  const meetingsLeft = TD.events.filter((ev) => !isAllDayLike(ev) && ev.end > now && ev.my_response !== 'declined').length;
  const pending = TD.tasks.filter((t) => t.status !== 'completed');
  const overdue = pending.filter((t) => t.due < ymd(TD.day)).length;
  const hero = `
      <div><div class="td-hello">${greeting()}</div><div class="td-date">${esc(dayLong(TD.day))}</div></div>
      <div class="td-stats">
        <div class="td-stat" data-tdgo="unread"><b>${unread}</b><span>sin leer</span></div>
        <div class="td-stat"><b>${meetingsLeft}</b><span>${meetingsLeft === 1 ? 'evento pendiente' : 'eventos pendientes'}</span></div>
        <div class="td-stat ${overdue ? 'warn' : ''}"><b>${pending.length}</b><span>${overdue ? `tareas (${overdue} vencidas)` : 'tareas'}</span></div>
      </div>`;
  // Actualización (sincronización, filtro…): solo se cambian las listas; el correo abierto, el campo
  // de tarea nueva y las posiciones de desplazamiento se quedan como están (sin parpadeo).
  const cur = keep && $('.today', main);
  if (cur) {
    $('.td-hero', cur).innerHTML = hero;
    $$('.td-mail [data-tdfilter]', cur).forEach((b) => b.classList.toggle('active', b.dataset.tdfilter === TD.filter));
    $('.td-mail .scroll', cur).innerHTML = tdMailRows();
    $('.td-agenda .scroll', cur).innerHTML = tdAgendaHtml();
    $('.td-tasks .scroll', cur).innerHTML = tdTasksHtml();
    const key = TD.sel ? `${TD.sel._acc}|${TD.sel.id}` : '';
    if (key !== TD.shown) { if (TD.sel) tdShowMessage(TD.sel, true); else tdEmptyReading(); }
    updatePimCommands();
    return;
  }
  main.innerHTML = `<div class="today">
    <div class="td-hero">${hero}
    </div>
    <div class="td-grid">
      <section class="pane td-mail">
        <div class="list-head"><div class="title">Correo de hoy</div>
          <button class="pivot ${TD.filter === 'all' ? 'active' : ''}" data-tdfilter="all">Todos</button>
          <button class="pivot ${TD.filter === 'unread' ? 'active' : ''}" data-tdfilter="unread">No leídos</button>
          <button class="ibtn" data-tdcmd="tdNewMail" title="Correo nuevo (Ctrl+N)">${icon('newmail')}</button></div>
        <div class="scroll" tabindex="0">${tdMailRows()}</div>
      </section>
      <section class="pane td-read" id="tdRead"></section>
      <div class="td-side">
        <section class="pane td-agenda">
          <div class="list-head"><div class="title">Agenda</div>
            <button class="ibtn" data-tdcmd="newEvent" title="Evento nuevo para hoy">${icon('plus')}</button>
            <button class="ibtn" data-tdcmd="openCalendar" title="Abrir el calendario">${icon('calendar')}</button></div>
          <div class="scroll">${tdAgendaHtml()}</div>
        </section>
        <section class="pane td-tasks">
          <div class="list-head"><div class="title">Tareas para hoy</div>
            <button class="ibtn" data-tdcmd="openTasks" title="Abrir todas las tareas">${icon('tasks')}</button></div>
          <div class="task-add">${icon('plus')}<input type="text" id="tdTaskAdd" placeholder="Agregar una tarea para hoy" autocomplete="off"></div>
          <div class="scroll">${tdTasksHtml()}</div>
        </section>
      </div>
    </div></div>`;
  const sc = $('.td-mail .scroll', main);
  if (sc && mailScroll) sc.scrollTop = mailScroll;
  if (TD.sel) tdShowMessage(TD.sel, true); else tdEmptyReading();
  updatePimCommands();
}

function tdVisibleMail() {
  return TD.mail.filter((m) => (TD.filter !== 'unread' || !m.is_read) && tdMatch(m.subject, m.sender?.name, m.sender?.email, m.preview));
}

function tdMailRows() {
  const list = tdVisibleMail();
  if (!list.length) {
    return `<div class="list-foot">${TD.query ? 'Ningún correo de hoy coincide con la búsqueda.' : TD.filter === 'unread' ? 'No hay correo sin leer de hoy.' : 'Todavía no ha llegado correo hoy.'}</div>`;
  }
  return list.map((m) => {
    const i = TD.mail.indexOf(m);
    const d = tsDate(m.received);
    const accTag = multiAcc() ? `<span class="td-acc">${esc(accLabel(m._acc))}</span>` : '';
    const sel = TD.sel && TD.sel.id === m.id && TD.sel._acc === m._acc;
    return `<div class="msg ${m.is_read ? '' : 'unread'} ${m.flagged ? 'flagged' : ''} ${sel ? 'selected' : ''}" data-tdm="${i}">
      ${avatarHtml(m.sender)}
      <div class="m-body">
        <div class="m-line"><span class="m-from">${esc(display(m.sender) || '(sin remitente)')}</span><span class="m-date">${hm(d)}</span></div>
        <div class="m-line"><span class="m-subj">${esc(m.subject || '(sin asunto)')}</span>
          <span class="m-icons">${verbIcon(m)}${m.importance === 'high' ? `<span class="red">${icon('important')}</span>` : ''}${m.has_attachments ? icon('attach') : ''}${m.flagged ? `<span class="red">${icon('flagfill')}</span>` : ''}</span></div>
        <div class="m-prev">${accTag}${esc(m.preview || '')}</div>
      </div>
      <div class="hover-actions">
        <button data-tdact="read" title="${m.is_read ? 'Marcar como no leído' : 'Marcar como leído'}">${icon('read')}</button>
        <button data-tdact="flag" title="Marcar">${icon('flag')}</button>
        <button data-tdact="delete" title="Eliminar">${icon('trash')}</button>
      </div></div>`;
  }).join('');
}

function tdAgendaHtml() {
  const now = Date.now() / 1000;
  const list = TD.events.filter((ev) => tdMatch(ev.subject, ev.location));
  if (!list.length) return `<div class="list-foot">${TD.query ? 'Ningún evento coincide.' : 'No tiene nada en el calendario hoy.'}</div>`;
  let nextMarked = false;
  return list.map((ev) => {
    const i = TD.events.indexOf(ev);
    const all = isAllDayLike(ev);
    const live = !all && ev.start <= now && ev.end > now;
    const past = !all && ev.end <= now;
    const next = !all && !live && !past && !nextMarked && (nextMarked = true);
    const when = all ? 'Todo el día' : `${hm(tsDate(ev.start))}<small>${hm(tsDate(ev.end))}</small>`;
    const badge = live ? '<span class="td-badge live">Ahora</span>' : next ? `<span class="td-badge">En ${tdIn(ev.start - now)}</span>` : '';
    const resp = ev.is_meeting && ev.my_response === 'none' ? '<span class="td-badge ask">Sin responder</span>' : '';
    return `<div class="td-ev ${past ? 'past' : ''} ${evClasses(ev)}" data-tdev="${i}" style="--c:${ev._color}">
      <div class="td-when">${when}</div><div class="td-bar"></div>
      <div class="td-evmain"><b>${esc(ev.subject || '(sin asunto)')}</b>
        <span>${ev.location ? esc(ev.location) : ''}${badge}${resp}</span></div>
      ${ev.online_url && !past ? `<button class="btn sm ${live || next ? 'primary' : ''}" data-tdjoin="${i}">Unirse</button>` : ''}</div>`;
  }).join('');
}

function tdIn(secs) {
  const m = Math.round(secs / 60);
  return m < 60 ? `${m} min` : `${Math.floor(m / 60)} h${m % 60 ? ` ${m % 60} min` : ''}`;
}

function tdTasksHtml() {
  const today = ymd(TD.day);
  const list = TD.tasks.filter((t) => tdMatch(t.subject, t.notes));
  const groups = [
    ['Vencidas', list.filter((t) => t.status !== 'completed' && t.due < today)],
    ['Hoy', list.filter((t) => t.status !== 'completed' && t.due === today)],
    ['Completadas hoy', list.filter((t) => t.status === 'completed')],
  ];
  if (!list.length) return `<div class="list-foot">${TD.query ? 'Ninguna tarea coincide.' : 'No hay tareas para hoy.'}</div>`;
  return groups.filter(([, l]) => l.length).map(([title, l]) => `<div class="group">${title}</div>` + l.map((t) => {
    const i = TD.tasks.indexOf(t);
    const done = t.status === 'completed';
    const [due, cls] = dueLabel(t);
    return `<div class="task ${done ? 'done' : ''}" data-tdtask="${i}">
      <button class="tchk" data-tdtdone="${i}" title="${done ? 'Marcar como no completada' : 'Marcar como completada'}">${icon(done ? 'checkcircle' : 'circle')}</button>
      <div class="tt"><div class="ts">${esc(t.subject)}</div><div class="tm">${due && !done ? `<span class="${cls}">${esc(due)}</span>` : ''}${multiAcc() ? `<span>${esc(accLabel(t._acc))}</span>` : ''}</div></div>
      <button class="tstar ${t.importance === 'high' ? 'on' : ''}" data-tdtstar="${i}" title="Importante">${icon(t.importance === 'high' ? 'starfill' : 'star')}</button></div>`;
  }).join('')).join('');
}

function tdEmptyReading() {
  const r = $('#tdRead');
  TD.shown = '';
  if (r) r.innerHTML = `<div class="empty">${icon('mail')}<div class="big">Seleccione un correo para leerlo</div><div>Solo se muestra el correo recibido hoy.</div></div>`;
}

// ---------------------------------------------------------------- correo
async function tdShowMessage(m, quiet = false) {
  TD.sel = m;
  clearTimeout(TD.readTimer);
  $$('.td-mail .msg').forEach((r) => r.classList.toggle('selected', TD.mail[+r.dataset.tdm] === m));
  const box = $('#tdRead');
  if (!box) return;
  TD.shown = `${m._acc}|${m.id}`;
  if (!quiet) box.innerHTML = '<div class="loading-bar"></div>';
  try {
    const msg = await invoke('get_message', { account: m._acc, id: m.id });
    if (TD.sel !== m) return;
    if (msg.verb && m.verb !== msg.verb) m.verb = msg.verb;
    renderMessage(box, msg, {
      account: m._acc,
      canPopout: true,
      onReply: (mode) => tdCompose(mode, m),
      onAction: (a) => tdAction(a, m),
      onAttachment: (att, save) => handleAttachment(m._acc, msg, att, save),
      onRespond: async (r) => { const ok = await respondMeeting(m._acc, msg, r); if (ok) setTimeout(() => loadToday(true), 2500); return ok; },
    });
    if (!m.is_read && prefs.markReadDelay >= 0) {
      TD.readTimer = setTimeout(() => { if (TD.sel === m && !m.is_read) tdSetRead(m, true); }, prefs.markReadDelay * 1000);
    }
  } catch (e) {
    box.innerHTML = `<div class="empty">${icon('mail')}<div class="big">No se pudo abrir el mensaje</div><div>${esc(String(e))}</div></div>`;
  }
  updatePimCommands();
}

function tdCompose(mode, m) {
  invoke('open_compose', { mode, account: m._acc, message: m.id, to: null }).catch((e) => toast(String(e), true));
}

function tdPatchRow(m) {
  const i = TD.mail.indexOf(m);
  const row = $(`.td-mail [data-tdm="${i}"]`);
  if (!row) return;
  row.classList.toggle('unread', !m.is_read);
  row.classList.toggle('flagged', m.flagged);
}

function tdSetRead(m, read) {
  if (m.is_read === read) return;
  m.is_read = read;
  tdPatchRow(m);
  invoke('set_read', { account: m._acc, ids: [m.id], read }).catch((e) => toast(String(e), true));
  updateStatus();
  const s = $('.td-stat[data-tdgo] b');
  if (s) s.textContent = TD.mail.filter((x) => !x.is_read).length;
}

function tdRemove(m) {
  const vis = tdVisibleMail();
  const at = vis.indexOf(m);
  TD.mail = TD.mail.filter((x) => x !== m);
  const nextVis = tdVisibleMail();
  const next = nextVis[Math.min(at, nextVis.length - 1)] || null;
  TD.sel = null;
  $('.td-mail .scroll').innerHTML = tdMailRows();
  if (next) tdShowMessage(next); else { tdEmptyReading(); updatePimCommands(); }
}

function tdAction(a, m) {
  if (!m) return;
  switch (a) {
    case 'delete':
      tdRemove(m);
      invoke('delete_messages', { account: m._acc, ids: [m.id], folder: m.folder_id })
        .then(() => toast('Mensaje movido a Elementos eliminados.')).catch((e) => { toast(String(e), true); loadToday(true); });
      return;
    case 'deleteHard':
      confirmDialog('Eliminar definitivamente', '¿Eliminar definitivamente este mensaje? No pasará por Elementos eliminados.', 'Eliminar definitivamente').then((ok) => {
        if (!ok) return;
        tdRemove(m);
        invoke('delete_messages', { account: m._acc, ids: [m.id], folder: m.folder_id, hard: true })
          .then(() => toast('Mensaje eliminado definitivamente.')).catch((e) => { toast(String(e), true); loadToday(true); });
      });
      return;
    case 'archive':
      tdRemove(m);
      invoke('archive_messages', { account: m._acc, ids: [m.id] })
        .then(() => toast('Mensaje archivado.')).catch((e) => { toast(String(e), true); loadToday(true); });
      return;
    case 'unread': return tdSetRead(m, false);
    case 'read': return tdSetRead(m, !m.is_read);
    case 'flag':
      m.flagged = !m.flagged;
      tdPatchRow(m);
      invoke('set_flag', { account: m._acc, ids: [m.id], flagged: m.flagged }).catch((e) => toast(String(e), true));
      return;
    case 'window':
      invoke('open_message_window', { account: m._acc, message: m.id, subject: m.subject || '' }).catch((e) => toast(String(e), true));
      return tdSetRead(m, true);
  }
}

// ---------------------------------------------------------------- tareas
async function tdSaveTask(t, msg) {
  const { _acc, _list, ...task } = t;
  try {
    const saved = await invoke('save_task', { account: _acc, task: { ...task, list_id: task.list_id || _list } });
    Object.assign(t, saved);
    $('.td-tasks .scroll').innerHTML = tdTasksHtml();
    if (msg) toast(msg);
    updateStatus();
    return true;
  } catch (e) { toast(String(e), true); return false; }
}

function tdDefaultList() {
  for (const a of S.accounts) {
    const l = foldersOf(a.id, 'tasks');
    const f = l.find((x) => x.is_default) || l[0];
    if (f) return [a.id, f.id];
  }
  return [null, null];
}

async function tdQuickTask(subject) {
  const [acc, list] = tdDefaultList();
  if (!acc) return toast('No hay ninguna lista de tareas sincronizada.', true);
  const t = { _acc: acc, _list: list, id: '', list_id: list, subject, notes: '', due: ymd(TD.day), status: 'not_started', importance: 'normal' };
  TD.tasks.push(t);
  if (!(await tdSaveTask(t))) TD.tasks = TD.tasks.filter((x) => x !== t);
  $('#tdTaskAdd')?.focus();
}

function tdEditTask(t) {
  const body = `<div class="field"><label>Asunto</label><input type="text" id="dtSubj" value="${esc(t.subject)}"></div>
    <div class="cgrid">
      <div class="field"><label>Estado</label><select id="dtStatus">${STATUS.map(([v, l]) => `<option value="${v}" ${t.status === v ? 'selected' : ''}>${l}</option>`).join('')}</select></div>
      <div class="field"><label>Importancia</label><select id="dtImp">${[['low', 'Baja'], ['normal', 'Normal'], ['high', 'Alta']].map(([v, l]) => `<option value="${v}" ${(t.importance || 'normal') === v ? 'selected' : ''}>${l}</option>`).join('')}</select></div>
    </div>
    <div class="field"><label>Fecha de vencimiento</label><input type="date" id="dtDue" value="${esc(t.due || '')}"></div>
    <div class="field"><label>Notas</label><textarea id="dtNotes" rows="6">${esc(t.notes || '')}</textarea></div>`;
  dialog('Tarea', body, [
    {
      label: 'Guardar', primary: true, onClick: async (close, btn, ov) => {
        const subject = $('#dtSubj', ov).value.trim();
        if (!subject) return toast('La tarea necesita un asunto.', true);
        btn.disabled = true;
        Object.assign(t, { subject, status: $('#dtStatus', ov).value, importance: $('#dtImp', ov).value, due: $('#dtDue', ov).value, notes: $('#dtNotes', ov).value });
        if (await tdSaveTask(t, 'Tarea guardada.')) { close(true); loadToday(true); } else btn.disabled = false;
      },
    },
    {
      label: 'Eliminar', onClick: async (close) => {
        if (!(await confirmDialog('Eliminar tarea', `¿Eliminar «${t.subject}»?`, 'Eliminar'))) return;
        try {
          await invoke('delete_task', { account: t._acc, list: t._list, id: t.id });
          close(true);
          TD.tasks = TD.tasks.filter((x) => x !== t);
          $('.td-tasks .scroll').innerHTML = tdTasksHtml();
          toast('Tarea eliminada.');
        } catch (e) { toast(String(e), true); }
      },
    },
    { label: 'Cancelar', value: false },
  ], 520);
}

// ---------------------------------------------------------------- interacción
function onTodayClick(e) {
  const cmd = e.target.closest('[data-tdcmd]');
  if (cmd) return todayCommand(cmd.dataset.tdcmd);
  const f = e.target.closest('[data-tdfilter]');
  if (f) { TD.filter = f.dataset.tdfilter; return renderToday(true); }
  if (e.target.closest('[data-tdgo]')) { TD.filter = 'unread'; return renderToday(true); }
  const act = e.target.closest('[data-tdact]');
  if (act) { e.stopPropagation(); return tdAction(act.dataset.tdact, TD.mail[+act.closest('[data-tdm]').dataset.tdm]); }
  const row = e.target.closest('[data-tdm]');
  if (row) return tdShowMessage(TD.mail[+row.dataset.tdm]);
  const join = e.target.closest('[data-tdjoin]');
  if (join) return invoke('open_url', { url: TD.events[+join.dataset.tdjoin].online_url }).catch((x) => toast(String(x), true));
  const ev = e.target.closest('[data-tdev]');
  if (ev) return showEvent(TD.events[+ev.dataset.tdev]);
  const done = e.target.closest('[data-tdtdone]');
  if (done) {
    const t = TD.tasks[+done.dataset.tdtdone];
    const was = t.status;
    t.status = was === 'completed' ? 'not_started' : 'completed';
    if (t.status === 'completed') t.completed = Math.floor(Date.now() / 1000);
    return tdSaveTask(t, t.status === 'completed' ? `Completada: «${t.subject}»` : null).then((ok) => { if (!ok) t.status = was; });
  }
  const star = e.target.closest('[data-tdtstar]');
  if (star) { const t = TD.tasks[+star.dataset.tdtstar]; t.importance = t.importance === 'high' ? 'normal' : 'high'; return tdSaveTask(t); }
  const task = e.target.closest('[data-tdtask]');
  if (task) return tdEditTask(TD.tasks[+task.dataset.tdtask]);
}

function onTodayDblClick(e) {
  const row = e.target.closest('[data-tdm]');
  if (row) tdAction('window', TD.mail[+row.dataset.tdm]);
}

function onTodayKey(e) {
  if (e.target.id === 'tdTaskAdd' && e.key === 'Enter') {
    e.preventDefault();
    const v = e.target.value.trim();
    if (v) { e.target.value = ''; tdQuickTask(v); }
  }
}

function todayCommand(c) {
  const m = TD.sel;
  switch (c) {
    case 'tdNewMail': return compose('new');
    case 'newEvent': {
      const s = new Date(); s.setMinutes(s.getMinutes() < 30 ? 30 : 60, 0, 0);
      return editEvent(null, { start: s, end: new Date(s.getTime() + 3600000), allDay: false });
    }
    case 'tdNewTask': return $('#tdTaskAdd')?.focus();
    case 'tdReply': return m && tdCompose('reply', m);
    case 'tdReplyAll': return m && tdCompose('reply_all', m);
    case 'tdForward': return m && tdCompose('forward', m);
    case 'tdDelete': return tdAction('delete', m);
    case 'tdRead': return tdAction('read', m);
    case 'tdFlag': return tdAction('flag', m);
    case 'tdArchive': return tdAction('archive', m);
    case 'tdSync':
      invoke('sync_now', { id: null }).catch(() => {});
      invoke('sync_pim', { account: null, kind: null, maxAge: null }).catch(() => {});
      toast('Actualizando correo, calendario y tareas…');
      return;
    case 'openCalendar': PM.cal.date = startOfDay(new Date()); PM.cal.view = 'day'; return setModule('calendar');
    case 'openTasks': return setModule('tasks');
  }
}

function todayKey(e, run) {
  const ctrl = e.ctrlKey || e.metaKey;
  const k = e.key.toLowerCase();
  const m = TD.sel;
  if (ctrl && k === 'n') return run(() => todayCommand('tdNewMail'));
  if (ctrl && e.shiftKey && k === 'r') return run(() => todayCommand('tdReplyAll'));
  if (ctrl && k === 'r') return run(() => todayCommand('tdReply'));
  if (ctrl && k === 'f') return run(() => todayCommand('tdForward'));
  if (ctrl && k === 'q') return run(() => m && tdSetRead(m, true));
  if (ctrl && k === 'u') return run(() => m && tdSetRead(m, false));
  if (e.key === 'Insert') return run(() => tdAction('flag', m));
  if (e.key === 'Delete') return run(() => tdAction(e.shiftKey ? 'deleteHard' : 'delete', m));
  if (e.key === 'F9' || e.key === 'F5') return run(() => todayCommand('tdSync'));
  if (e.key === 'Escape' && $('#search').value) return run(clearSearch);
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    return run(() => {
      const vis = tdVisibleMail();
      if (!vis.length) return;
      const i = vis.indexOf(m);
      const n = vis[Math.max(0, Math.min(vis.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)))];
      if (n && n !== m) { tdShowMessage(n); $(`.td-mail [data-tdm="${TD.mail.indexOf(n)}"]`)?.scrollIntoView({ block: 'nearest' }); }
    });
  }
  if (e.key === 'Enter' && m) return run(() => tdAction('window', m));
}

function todaySearch(q) {
  TD.query = q;
  renderToday(true);
  updateStatus();
}

// Cambio de día con la aplicación abierta
setInterval(() => {
  if (PM.mod === 'today' && TD.day && !sameDay(TD.day, new Date())) { TD.sel = null; loadToday(); }
}, 60000);
