// «Crear cita / tarea» a partir de un correo: el asunto, quién lo envió y el texto pasan a una cita del
// calendario (con el día y la hora que se elijan) o a una tarea con fecha de vencimiento.

/** Texto del correo, sin formato y con un tope, para la descripción de la cita o las notas de la tarea. */
function mailPlainText(html, max = 6000) {
  const doc = new DOMParser().parseFromString(sanitizeHtml(html || ''), 'text/html');
  doc.querySelectorAll('br').forEach((b) => b.replaceWith('\n'));
  doc.querySelectorAll('p,div,li,tr,h1,h2,h3,h4,blockquote').forEach((b) => b.append('\n'));
  const t = (doc.body?.textContent || '').replace(/ /g, ' ').replace(/[ \t]+\n/g, '\n').replace(/\n{3,}/g, '\n\n').trim();
  return t.length > max ? t.slice(0, max) + '…' : t;
}

/** Próxima hora en punto, o mañana a las 9:00 si ya es tarde. */
function agendaDefaultStart() {
  const d = new Date();
  d.setMinutes(0, 0, 0);
  d.setHours(d.getHours() + 1);
  if (d.getHours() >= 20 || d.getHours() < 8) {
    if (d.getHours() >= 20) d.setDate(d.getDate() + 1);
    d.setHours(9);
  }
  return d;
}

async function mailToAgenda(acc, item) {
  const what = await dialog('Crear a partir del correo', `<p>¿Qué quiere crear con «${esc(item.subject || '(sin asunto)')}»?</p>
    <p class="help">La <b>cita</b> sale en el calendario el día y a la hora que elija, con aviso. La <b>tarea</b> sale en Tareas y en Hoy, con fecha de vencimiento.</p>`, [
    { label: 'Cita en el calendario', primary: true, value: 'event' },
    { label: 'Tarea', value: 'task' },
    { label: 'Cancelar', value: false },
  ], 480);
  if (!what) return;
  // Calendarios y listas de tareas: se cargan al abrir esos módulos; si aún no se ha hecho, ahora
  if (!PM.loaded.has('folders')) {
    await loadPimFolders();
    PM.loaded.add('folders');
  }
  let m;
  try { m = await invoke('get_message', { account: acc, id: item.id }); } catch (e) { return toast('No se pudo abrir el correo: ' + e, true); }
  const from = full(m.sender);
  const when = longDate(m.received);
  const text = mailPlainText(m.body_html);
  if (what === 'event') {
    const start = agendaDefaultStart();
    const end = new Date(start.getTime() + 3600e3);
    const body_html = `<p style="color:#605E5C;font-size:9pt">Del correo de ${esc(from)} · ${esc(when)}<br>Asunto: ${esc(m.subject || '')}</p><hr>`
      + `<div>${esc(text).replace(/\n/g, '<br>')}</div>`;
    return editEvent(null, { start, end, allDay: false, subject: m.subject || '', body_html, acc });
  }
  mailToTask(acc, m, `Del correo de ${from} · ${when}\nAsunto: ${m.subject || ''}\n\n${text}`);
}

/** Diálogo «Tarea nueva» con asunto y notas ya puestos (desde un correo o un mensaje de chat). */
function mailToTask(acc, m, notes, title = 'Tarea nueva desde el correo') {
  const lists = S.accounts.flatMap((a) => foldersOf(a.id, 'tasks').map((f) => ({ acc: a.id, f, label: a.label || a.email })));
  if (!lists.length) return toast('No hay ninguna lista de tareas sincronizada.', true);
  const pick = lists.find((l) => l.acc === acc && l.f.is_default) || lists.find((l) => l.acc === acc) || lists[0];
  const due = m.due || agendaDefaultStart();
  const body = `<div class="field"><label>Lista</label><select id="mtList">${lists.map((l, i) =>
      `<option value="${i}" ${l === pick ? 'selected' : ''}>${esc(l.f.name)}${S.accounts.length > 1 ? ' — ' + esc(l.label) : ''}</option>`).join('')}</select></div>
    <div class="field"><label>Asunto</label><input type="text" id="mtSubj" value="${esc(m.subject || '')}"></div>
    <div class="cgrid">
      <div class="field"><label>Fecha de vencimiento</label><input type="date" id="mtDue" value="${ymd(due)}"></div>
      <div class="field"><label>Importancia</label><select id="mtImp">${[['low', 'Baja'], ['normal', 'Normal'], ['high', 'Alta']].map(([v, l]) =>
        `<option value="${v}" ${(m.importance || 'normal') === v ? 'selected' : ''}>${l}</option>`).join('')}</select></div>
    </div>
    <div class="field"><label>Notas</label><textarea id="mtNotes" rows="8">${esc(notes)}</textarea></div>`;
  dialog(title, body, [
    {
      label: 'Guardar', primary: true, onClick: async (close, btn, ov) => {
        const subject = $('#mtSubj', ov).value.trim();
        if (!subject) return toast('La tarea necesita un asunto.', true);
        const l = lists[+$('#mtList', ov).value];
        btn.disabled = true;
        try {
          await invoke('save_task', { account: l.acc, task: {
            id: '', list_id: l.f.id, subject, notes: $('#mtNotes', ov).value, due: $('#mtDue', ov).value,
            status: 'not_started', importance: $('#mtImp', ov).value,
          } });
          close(true);
          toast('Tarea guardada.');
          if (PM.mod === 'tasks') loadTasks(true);
        } catch (e) { btn.disabled = false; toast(String(e), true); }
      },
    },
    { label: 'Cancelar', value: false },
  ], 560);
}
