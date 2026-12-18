// Calendario como en Outlook y Teams: arrastrar citas para moverlas o cambiar su duración, arrastrar
// sobre un hueco para crear una, menú del botón derecho, duplicar, responder a todos, ir a una fecha,
// asistente para programación (disponibilidad de los asistentes) y crear citas o tareas desde un
// mensaje de WhatsApp o Teams.

// ------------------------------------------------------------------ utilidades
const SNAP_MIN = 15;
let calDragEndAt = 0;
/** ¿Se acaba de soltar una cita arrastrada? (para que ese clic no la abra) */
const calDragJustEnded = () => Date.now() - calDragEndAt < 250;

const isOrganizerOf = (ev) => ev.my_response === 'organizer' || !ev.is_meeting;
const accOf = (id) => S.accounts.find((a) => a.id === id);
const anyGraph = () => S.accounts.some((a) => a.kind === 'graph');

/** Evento con cuerpo y asistentes (para editar o duplicar). */
async function fullEvent(summary) {
  try {
    const ev = { ...summary, ...(await invoke('get_event', { account: summary._acc, id: summary.id })) };
    ev._acc = summary._acc;
    if (!ev.calendar_id) ev.calendar_id = summary.calendar_id;
    return ev;
  } catch (e) {
    toast(`Sin conexión: se usan los datos en caché (${e})`, true);
    return summary;
  }
}

/** «Ir a una fecha» (pulsando el título del calendario). */
function calGotoDate() {
  const inp = document.createElement('input');
  inp.type = 'date';
  inp.value = ymd(PM.cal.date);
  inp.style.cssText = 'position:fixed;opacity:0;pointer-events:none;left:50%;top:80px';
  document.body.appendChild(inp);
  const done = () => setTimeout(() => inp.remove(), 0);
  inp.addEventListener('change', () => {
    if (inp.value) { PM.cal.date = fromYmd(inp.value); PM.cal.mini = null; PM.cal.search = null; loadEvents(); }
    done();
  });
  inp.addEventListener('blur', done);
  try { inp.showPicker(); } catch { inp.focus(); }
}

/** Duplicar: el mismo evento como evento nuevo (Outlook: «Copiar»). */
async function duplicateEvent(summary) {
  const ev = summary.has_details ? summary : await fullEvent(summary);
  const list = (kind) => (ev.attendees || []).filter((a) => a.kind === kind).map((a) => full(a)).join('; ');
  const req = list('required'), opt = list('optional');
  editEvent(null, {
    start: tsDate(ev.start), end: tsDate(ev.end), allDay: ev.all_day, acc: ev._acc,
    subject: ev.subject || '', body_html: ev.body_html || '', location: ev.location || '',
    req: req ? req + '; ' : '', opt: opt ? opt + '; ' : '', show_as: ev.show_as, reminder: ev.reminder, private: ev.private,
  });
}

/** «Responder a todos»: correo nuevo al organizador y a los asistentes, con el asunto de la reunión. */
async function mailAttendees(summary) {
  const ev = summary.has_details ? summary : await fullEvent(summary);
  const me = (accOf(ev._acc)?.email || '').toLowerCase();
  const seen = new Set();
  const to = [ev.organizer, ...(ev.attendees || []).filter((a) => a.kind !== 'resource')]
    .filter((a) => a?.email && a.email.includes('@') && a.email.toLowerCase() !== me && !seen.has(a.email.toLowerCase()) && seen.add(a.email.toLowerCase()))
    .map((a) => full(a)).join('; ');
  invoke('open_compose', { mode: 'new', account: ev._acc, message: null, to, subject: `RE: ${ev.subject || ''}` }).catch((e) => toast(String(e), true));
}

// ------------------------------------------------------------------ mover / estirar arrastrando
/**
 * Guarda la nueva hora de un evento. Si es una reunión con asistentes que organiza el usuario, pide
 * confirmación (se les envía la actualización).
 */
async function moveEventTo(ev, ns, ne) {
  if (ns.getTime() === ev.start * 1000 && ne.getTime() === ev.end * 1000) return renderCalendar();
  if (!isOrganizerOf(ev)) { toast('Es una reunión de otra persona: solo el organizador puede cambiar la hora.', true); return renderCalendar(); }
  let notify = false;
  if (ev.is_meeting) {
    const when = ev.all_day ? dayLong(ns) : `${dayLong(ns)}, ${hm(ns)} – ${hm(ne)}`;
    const ok = await dialog('Mover la reunión', `<p>«${esc(ev.subject || '(sin asunto)')}» pasará a <b>${esc(when)}</b> y se enviará la nueva hora a los asistentes.</p>`, [
      { label: 'Enviar actualización', primary: true, value: true }, { label: 'Cancelar', value: false }], 480);
    if (!ok) return renderCalendar();
    notify = true;
  }
  const old = { start: ev.start, end: ev.end };
  ev.start = Math.floor(ns / 1000);
  ev.end = Math.floor(ne / 1000);
  renderCalendar();
  try {
    await invoke('move_event', {
      account: ev._acc,
      event: { id: ev.id, calendar_id: ev.calendar_id, subject: '', start_local: localStr(ns), end_local: localStr(ne), start: ev.start, end: ev.end, all_day: ev.all_day, tz: TZ },
      notifyAttendees: notify,
    });
    toast(notify ? 'Hora cambiada. Se ha enviado la actualización a los asistentes.' : ev.is_recurring ? 'Hora cambiada (solo esta repetición).' : 'Hora cambiada.');
  } catch (e) {
    ev.start = old.start; ev.end = old.end;
    if (PM.mod === 'calendar') renderCalendar();
    toast(`No se pudo cambiar la hora: ${e}`, true);
  }
}

/** Minutos desde medianoche en la columna, ajustados a la rejilla. */
function colMinutes(col, clientY, snap = SNAP_MIN) {
  const r = col.getBoundingClientRect();
  const m = ((clientY - r.top) / HOUR_PX) * 60;
  return Math.max(0, Math.min(24 * 60, Math.round(m / snap) * snap));
}
const colAt = (x, y) => document.elementFromPoint(x, y)?.closest('.tg-col');
const fmtRange = (s, e) => `${hm(s)} – ${hm(e)}`;

/** Arrastrar en las vistas Día y Semana: mover o estirar una cita, o marcar un hueco para crearla. */
function setupCalDrag() {
  // En el móvil el dedo desplaza el calendario: no se arrastran citas
  if (IS_MOBILE) return;
  const main = $('#pimMain');
  main.addEventListener('pointerdown', (e) => {
    if (PM.mod !== 'calendar' || PM.cal.search || e.button !== 0 || e.target.closest('[data-join]')) return;
    const block = e.target.closest('.tg-col .ev');
    const col = e.target.closest('.tg-col');
    if (block) return startMove(e, block);
    if (col) return startSelect(e, col);
    const chip = e.target.closest('.ev-chip');
    if (chip) return startChipMove(e, chip);
  });
}

function startMove(e, block) {
  const ev = PM.cal.events[+block.dataset.ev];
  if (!ev) return;
  const resize = !!e.target.closest('.ev-grip');
  const col0 = block.closest('.tg-col');
  const day0 = fromYmd(col0.dataset.date);
  const y0 = e.clientY, x0 = e.clientX;
  const s0 = tsDate(ev.start), e0 = tsDate(ev.end);
  // Punto de la cita por el que se ha cogido (para que no «salte» al moverla)
  const grabMin = colMinutes(col0, y0, 1) - ((s0 - day0) / 60000);
  let ghost = null, started = false, ns = s0, ne = e0;
  const move = (m) => {
    if (!started) {
      if (Math.abs(m.clientX - x0) < 4 && Math.abs(m.clientY - y0) < 4) return;
      if (!isOrganizerOf(ev)) { stop(); toast('Es una reunión de otra persona: solo el organizador puede cambiar la hora.', true); return; }
      started = true;
      block.classList.add('dragging');
      ghost = document.createElement('div');
      ghost.className = 'ev ev-ghost';
      ghost.style.setProperty('--c', ev._color);
    }
    const col = resize ? col0 : colAt(m.clientX, m.clientY) || col0;
    const day = fromYmd(col.dataset.date);
    if (resize) {
      // El final se desplaza lo que se ha arrastrado, en pasos de 15 minutos
      const delta = Math.round(((m.clientY - y0) / HOUR_PX) * 60 / SNAP_MIN) * SNAP_MIN;
      ns = s0;
      ne = new Date(Math.max(e0.getTime() + delta * 60000, s0.getTime() + SNAP_MIN * 60000));
    } else {
      const startMin = Math.round((colMinutes(col, m.clientY, 1) - grabMin) / SNAP_MIN) * SNAP_MIN;
      ns = new Date(day.getTime() + startMin * 60000);
      ne = new Date(ns.getTime() + (e0 - s0));
    }
    const ds = fromYmd(col.dataset.date);
    const top = Math.max(0, (ns - ds) / 3600000 * HOUR_PX);
    const bottom = Math.min(24 * HOUR_PX, (ne - ds) / 3600000 * HOUR_PX);
    ghost.style.cssText += `;top:${top}px;height:${Math.max(bottom - top - 2, 16)}px;left:1px;width:calc(100% - 4px)`;
    ghost.innerHTML = `<b>${esc(ev.subject || '(sin asunto)')}</b><span>${fmtRange(ns, ne)}</span>`;
    if (ghost.parentNode !== col) col.appendChild(ghost);
  };
  const stop = () => {
    removeEventListener('pointermove', move);
    removeEventListener('pointerup', up);
    removeEventListener('keydown', esc_);
    ghost?.remove();
    block.classList.remove('dragging');
  };
  const up = () => {
    stop();
    if (!started) return;
    calDragEndAt = Date.now();
    moveEventTo(ev, ns, ne);
  };
  const esc_ = (k) => { if (k.key === 'Escape') { started = false; stop(); } };
  addEventListener('pointermove', move);
  addEventListener('pointerup', up);
  addEventListener('keydown', esc_);
}

/** Arrastrar sobre un hueco: marca el intervalo y, al soltar, abre «Evento nuevo» con esas horas. */
function startSelect(e, col) {
  const day = fromYmd(col.dataset.date);
  const startMin = Math.max(0, Math.floor(colMinutes(col, e.clientY, 1) / 30) * 30);
  let sel = null, started = false, s = null, en = null;
  const y0 = e.clientY;
  const move = (m) => {
    if (!started) {
      if (Math.abs(m.clientY - y0) < 6) return;
      started = true;
      sel = document.createElement('div');
      sel.className = 'tg-sel';
      col.appendChild(sel);
    }
    const cur = colMinutes(col, m.clientY, 30);
    const lo = Math.min(startMin, cur), hi = Math.max(startMin + 30, cur);
    s = new Date(day.getTime() + lo * 60000);
    en = new Date(day.getTime() + hi * 60000);
    sel.style.top = (lo / 60) * HOUR_PX + 'px';
    sel.style.height = ((hi - lo) / 60) * HOUR_PX + 'px';
    sel.textContent = fmtRange(s, en);
  };
  const up = () => {
    removeEventListener('pointermove', move);
    removeEventListener('pointerup', up);
    sel?.remove();
    if (!started || !s) return;
    calDragEndAt = Date.now();
    editEvent(null, { start: s, end: en, allDay: false });
  };
  addEventListener('pointermove', move);
  addEventListener('pointerup', up);
}

/** Vista Mes y fila «Todo el día»: arrastrar una cita a otro día (conserva la hora). */
function startChipMove(e, chip) {
  const ev = PM.cal.events[+chip.dataset.ev];
  if (!ev) return;
  const cellSel = '.m-cell, .ad-cell';
  const cell0 = chip.closest(cellSel);
  if (!cell0) return;
  const dateOf = (cell) => {
    if (cell.dataset.date) return fromYmd(cell.dataset.date);
    const i = [...cell.parentNode.querySelectorAll('.ad-cell')].indexOf(cell);
    return addDays(calRange()[0], i);
  };
  const d0 = dateOf(cell0);
  const x0 = e.clientX, y0 = e.clientY;
  let started = false, target = null;
  const move = (m) => {
    if (!started) {
      if (Math.abs(m.clientX - x0) < 5 && Math.abs(m.clientY - y0) < 5) return;
      if (!isOrganizerOf(ev)) { stop(); toast('Es una reunión de otra persona: solo el organizador puede cambiar la hora.', true); return; }
      started = true;
      chip.classList.add('dragging');
    }
    const c = document.elementFromPoint(m.clientX, m.clientY)?.closest(cellSel);
    if (c !== target) { target?.classList.remove('drop-on'); target = c; target?.classList.add('drop-on'); }
  };
  const stop = () => {
    removeEventListener('pointermove', move);
    removeEventListener('pointerup', up);
    chip.classList.remove('dragging');
    target?.classList.remove('drop-on');
  };
  const up = () => {
    stop();
    if (!started || !target) return;
    calDragEndAt = Date.now();
    const days = Math.round((dateOf(target) - d0) / 86400000);
    if (!days) return;
    const s = tsDate(ev.start), en = tsDate(ev.end);
    moveEventTo(ev, new Date(s.getFullYear(), s.getMonth(), s.getDate() + days, s.getHours(), s.getMinutes()),
      new Date(en.getFullYear(), en.getMonth(), en.getDate() + days, en.getHours(), en.getMinutes()));
  };
  addEventListener('pointermove', move);
  addEventListener('pointerup', up);
}

// ------------------------------------------------------------------ menú del botón derecho
function setupCalMenu() {
  $('#pimMain').addEventListener('contextmenu', (e) => {
    if (PM.mod !== 'calendar') return;
    const evEl = e.target.closest('[data-ev]');
    if (evEl) { e.preventDefault(); return eventMenu(e, PM.cal.events[+evEl.dataset.ev]); }
    if (PM.cal.search) return;
    const col = e.target.closest('.tg-col');
    if (col) {
      e.preventDefault();
      const day = fromYmd(col.dataset.date);
      const s = new Date(day.getTime() + Math.floor(colMinutes(col, e.clientY, 1) / 30) * 30 * 60000);
      return slotMenu(e, day, s);
    }
    const cell = e.target.closest('.m-cell, .ad-cell, .tg-dh');
    if (cell) {
      e.preventDefault();
      let day;
      if (cell.dataset.date || cell.dataset.goto) day = fromYmd(cell.dataset.date || cell.dataset.goto);
      else { const i = [...cell.parentNode.querySelectorAll('.ad-cell')].indexOf(cell); day = addDays(calRange()[0], i); }
      const nine = new Date(day.getTime() + 9 * 3600000);
      return slotMenu(e, day, nine);
    }
  });
}

/** Menú sobre un hueco del calendario o un día. */
function slotMenu(e, day, s) {
  const items = [
    { icon: 'plus', label: `Nuevo evento a las ${hm(s)}`, bold: true, action: () => editEvent(null, { start: s, end: new Date(s.getTime() + 3600000), allDay: false }) },
    { icon: 'calendar', label: 'Nuevo evento de todo el día', action: () => editEvent(null, { start: day, end: addDays(day, 1), allDay: true }) },
  ];
  if (anyGraph()) items.push({ icon: 'teams', label: `Nueva reunión de Teams a las ${hm(s)}`, action: () => editEvent(null, { start: s, end: new Date(s.getTime() + 3600000), allDay: false, teams: true, acc: S.accounts.find((a) => a.kind === 'graph')?.id }) });
  items.push('-');
  if (PM.cal.view !== 'day') items.push({ icon: 'dayview', label: `Ver el ${dayShort(day)}`, action: () => { PM.cal.date = day; PM.cal.view = 'day'; localStorage.setItem('calView', 'day'); loadEvents(); } });
  items.push({ icon: 'today', label: 'Ir a hoy', action: () => pimCommand('today') });
  showMenu(e.clientX, e.clientY, items);
}

/** Menú sobre una cita. */
function eventMenu(e, ev) {
  if (!ev) return;
  const org = isOrganizerOf(ev);
  const items = [
    { icon: 'open', label: 'Abrir', bold: true, action: () => showEvent(ev) },
    { icon: 'edit', label: org ? 'Editar' : 'Opciones de la reunión', action: async () => editEvent(await fullEvent(ev)) },
    { icon: 'note', label: 'Duplicar', action: () => duplicateEvent(ev) },
  ];
  if (ev.online_url) items.push({ icon: 'video', label: 'Unirse a la reunión', action: () => invoke('open_url', { url: ev.online_url }).catch((x) => toast(String(x), true)) });
  if (ev.is_meeting) items.push({ icon: 'replyall', label: 'Responder a todos con un correo', action: () => mailAttendees(ev) });
  if (ev.is_meeting && !org && !ev.is_cancelled) {
    items.push('-');
    items.push({ icon: 'check', label: 'Aceptar', action: () => respondEvent(ev, 'accept') });
    items.push({ icon: 'tentative', label: 'Aceptar provisionalmente', action: () => respondEvent(ev, 'tentative') });
    items.push({ icon: 'close', label: 'Rechazar', action: () => respondEvent(ev, 'decline') });
  }
  items.push('-');
  items.push({ icon: 'trash', label: 'Eliminar', action: () => deleteEvent(ev) });
  showMenu(e.clientX, e.clientY, items);
}

// ------------------------------------------------------------------ asistente para programación
/**
 * Disponibilidad del organizador y los asistentes para el día de `start`, en una rejilla de media
 * hora. Pulsar una franja la elige (onPick). «Siguiente hueco libre» busca el primero en que están
 * libres todos.
 */
async function showAvailability(ov, account, emails, start, onPick) {
  const box = $('#eAvailBox', ov);
  if (!box) return;
  const me = accOf(account)?.email || '';
  const people = [me, ...emails.filter((x) => x.toLowerCase() !== me.toLowerCase())].filter(Boolean);
  let day = startOfDay(start);
  let picked = start;
  const [ws, we] = calWorkHours();
  const h0 = Math.max(0, ws - 1), h1 = Math.min(24, we + 1);
  box.classList.remove('hidden');
  const dur = () => {
    const s = fromYmd($('#eSD', ov).value); const [sh, sm] = ($('#eST', ov).value || '0:0').split(':').map(Number); s.setHours(sh, sm);
    const e = fromYmd($('#eED', ov).value); const [eh, em] = ($('#eET', ov).value || '0:0').split(':').map(Number); e.setHours(eh, em);
    return Math.max(e - s, 1800000);
  };
  let data = [];
  const load = async () => {
    box.innerHTML = `<div class="av-head"><b>Disponibilidad</b><span class="hint">Consultando…</span></div>`;
    try {
      data = await invoke('free_busy', { account, emails: people, from: Math.floor(day / 1000), to: Math.floor(addDays(day, 1) / 1000) });
    } catch (e) { box.innerHTML = `<div class="av-head"><b>Disponibilidad</b></div><div class="err-text">No se pudo consultar: ${esc(String(e))}</div>`; return; }
    render();
  };
  const busyAt = (p, t) => (p.busy || []).find(([s, e]) => t >= s && t < e)?.[2] || '';
  const render = () => {
    const slots = [];
    for (let m = h0 * 60; m < h1 * 60; m += 30) slots.push(new Date(day.getTime() + m * 60000));
    const selS = picked.getTime(), selE = selS + dur();
    const head = slots.map((t) => `<div class="av-h">${t.getMinutes() ? '' : t.getHours()}</div>`).join('');
    const rows = data.map((p, i) => `<div class="av-name" title="${esc(p.error || p.email)}">${i === 0 ? 'Usted' : esc(p.email)}${p.error ? ' <span class="hint">(sin datos)</span>' : ''}</div>`
      + slots.map((t) => { const st = busyAt(p, t / 1000); return `<div class="av-c ${st} ${t >= selS && t < selE ? 'sel' : ''}" data-t="${t.getTime()}"></div>`; }).join('')).join('');
    box.innerHTML = `<div class="av-head"><b>Disponibilidad</b>
        <button class="ibtn" data-avday="-1" type="button" title="Día anterior">${icon('chevleft')}</button><span>${esc(dayLong(day))}</span>
        <button class="ibtn" data-avday="1" type="button" title="Día siguiente">${icon('chevright')}</button>
        <button class="btn sm" data-avnext type="button">Siguiente hueco libre</button></div>
      <div class="av-grid" style="grid-template-columns: 160px repeat(${slots.length}, 1fr)"><div></div>${head}${rows}</div>
      <div class="av-legend"><span class="av-c busy"></span>Ocupado <span class="av-c tentative"></span>Provisional <span class="av-c oof"></span>Fuera de la oficina <span class="av-c elsewhere"></span>En otro lugar <span class="av-c sel"></span>Hora elegida · Pulse una franja para elegirla</div>`;
  };
  box.onclick = (e) => {
    const c = e.target.closest('[data-t]');
    if (c) { picked = new Date(+c.dataset.t); onPick(picked); return render(); }
    const d = e.target.closest('[data-avday]');
    if (d) { day = addDays(day, +d.dataset.avday); picked = new Date(day.getTime() + (picked - startOfDay(picked))); return load(); }
    if (e.target.closest('[data-avnext]')) {
      // Primer hueco (dentro del horario laboral, desde la hora elegida) en que todos están libres
      const need = dur();
      for (let t = picked.getTime() + 1800000; t < addDays(day, 1).getTime(); t += 1800000) {
        const d0 = new Date(t);
        if (d0.getHours() < ws || d0.getHours() * 60 + d0.getMinutes() + need / 60000 > we * 60) continue;
        const free = data.every((p) => !(p.busy || []).some(([s, en]) => s * 1000 < t + need && en * 1000 > t));
        if (free) { picked = d0; onPick(picked); return render(); }
      }
      toast('No hay ningún hueco libre para todos el resto del día. Pruebe con el día siguiente.', true);
    }
  };
  load();
}

// ------------------------------------------------------------------ cita o tarea desde un chat
const DIAS_SEM = ['domingo', 'lunes', 'martes', 'miércoles', 'jueves', 'viernes', 'sábado'];

/**
 * Fecha y hora que menciona un mensaje («mañana a las 10», «el lunes 9:30», «15/01 a las 17h»…).
 * Devuelve { date, time } (time = null si solo hay día) o null si no menciona ninguna.
 */
function guessWhen(text, base = new Date()) {
  const t = ' ' + text.toLowerCase().normalize('NFD').replace(/[̀-ͯ]/g, '') + ' ';
  let date = null;
  // «mañana» como día, no «por la mañana» / «de la mañana»
  const sinFranja = t.replace(/\b(por|de) la manana\b/g, ' ');
  if (/\bpasado manana\b/.test(t)) date = addDays(startOfDay(base), 2);
  else if (/\bmanana\b/.test(sinFranja)) date = addDays(startOfDay(base), 1);
  else if (/\bhoy\b|\besta tarde\b|\besta noche\b/.test(t)) date = startOfDay(base);
  if (!date) {
    const m = t.match(/\b(\d{1,2})[/.-](\d{1,2})(?:[/.-](\d{2,4}))?\b/);
    if (m) {
      let y = m[3] ? +m[3] : base.getFullYear();
      if (y < 100) y += 2000;
      const d = new Date(y, +m[2] - 1, +m[1]);
      if (!m[3] && d < startOfDay(base)) d.setFullYear(y + 1);
      if (d.getDate() === +m[1]) date = d;
    }
  }
  if (!date) {
    const meses = MESES.map((x) => x.toLowerCase().normalize('NFD').replace(/[̀-ͯ]/g, ''));
    const m = t.match(new RegExp(`\\b(\\d{1,2}) de (${meses.join('|')})\\b`));
    if (m) {
      const d = new Date(base.getFullYear(), meses.indexOf(m[2]), +m[1]);
      if (d < startOfDay(base)) d.setFullYear(d.getFullYear() + 1);
      date = d;
    }
  }
  if (!date) {
    const dias = DIAS_SEM.map((x) => x.normalize('NFD').replace(/[̀-ͯ]/g, ''));
    const m = t.match(new RegExp(`\\b(${dias.join('|')})\\b`));
    if (m) {
      const want = dias.indexOf(m[1]);
      let n = (want - base.getDay() + 7) % 7;
      if (n === 0) n = 7;
      date = addDays(startOfDay(base), n);
    }
  }
  // Hora: «a las 10», «10:30», «17h», «a las 5 de la tarde»
  let time = null;
  const hm2 = t.match(/\b(\d{1,2})[:.h](\d{2})\b/) || t.match(/\ba las? (\d{1,2})(?:[:.](\d{2}))?\b/) || t.match(/\b(\d{1,2}) ?h(?:oras?)?\b/);
  if (hm2) {
    let h = +hm2[1];
    const mi = hm2[2] ? +hm2[2] : 0;
    if (/\bde la tarde\b|\bpor la tarde\b|\bde la noche\b|\bpm\b/.test(t) && h < 12) h += 12;
    else if (h >= 1 && h <= 7 && !/\bde la manana\b|\bam\b/.test(t)) h += 12; // «a las 5»: de la tarde
    if (h < 24 && mi < 60) time = [h, mi];
  }
  if (!date && !time) return null;
  if (!date) date = startOfDay(base);
  return { date, time };
}

/** Primera línea útil del mensaje, como asunto. */
function chatSubject(text) {
  const line = text.split('\n').map((x) => x.trim()).find(Boolean) || '';
  return line.length > 90 ? line.slice(0, 87) + '…' : line;
}

/**
 * «Crear cita» / «Crear tarea» desde un mensaje de WhatsApp o Teams (botón derecho en la conversación).
 * payload: { app, kind: event|task, text, from, when }
 */
async function chatToAgenda(p) {
  if (!S.accounts.length) return toast('Agregue primero una cuenta de correo.', true);
  if (!PM.loaded.has('folders')) { await loadPimFolders(); PM.loaded.add('folders'); }
  const appName = p.app === 'teams' ? 'Teams' : 'WhatsApp';
  const origin = `Mensaje de ${appName}${p.from ? ` de ${p.from}` : ''}${p.when ? ` · ${p.when}` : ''}`;
  const subject = chatSubject(p.text);
  const guess = guessWhen(p.text);
  if (p.kind === 'task') {
    const due = guess?.date || agendaDefaultStart();
    return mailToTask(S.cur?.acc || S.accounts[0].id, { subject, importance: 'normal', due }, `${origin}\n\n${p.text}`, `Tarea nueva desde ${appName}`);
  }
  let start;
  if (guess) {
    start = new Date(guess.date);
    if (guess.time) start.setHours(guess.time[0], guess.time[1], 0, 0); else start.setHours(9, 0, 0, 0);
  } else start = agendaDefaultStart();
  const body_html = `<p style="color:#605E5C;font-size:9pt">${esc(origin)}</p><hr><div>${esc(p.text).replace(/\n/g, '<br>')}</div>`;
  editEvent(null, { start, end: new Date(start.getTime() + 3600000), allDay: false, subject, body_html });
  if (guess) toast(`Fecha tomada del mensaje: ${dayLong(start)}${guess.time ? ' a las ' + hm(start) : ''}. Revísela antes de guardar.`);
}

function setupCalPlus() {
  setupCalDrag();
  setupCalMenu();
  listen('webapp-agenda', ({ payload }) => chatToAgenda(payload));
}
