// SpamCleaner: analiza la carpeta seleccionada y ordena sus mensajes por la probabilidad de ser
// spam (0–100), con colores y los motivos. Se marcan y se eliminan (o se mueven a No deseado) con un botón.
// El análisis se hace en este equipo con lo que hay en caché: no se envía nada a ningún servicio.

const SC = { acc: null, folder: null, report: null, sel: new Set(), min: 30, filter: '' };
const SC_LEVELS = [
  [70, 'sc-4', 'Muy probable'],
  [50, 'sc-3', 'Probable'],
  [30, 'sc-2', 'Sospechoso'],
  [0, 'sc-1', 'Poco probable'],
];
const scLevel = (s) => SC_LEVELS.find(([min]) => s >= min);

function scVisible() {
  const words = SC.filter.trim().toLowerCase().split(/\s+/).filter(Boolean);
  return (SC.report?.items || []).filter((m) => m.score >= SC.min &&
    (!words.length || words.every((w) => `${m.sender.name} ${m.sender.email} ${m.subject} ${m.preview}`.toLowerCase().includes(w))));
}

function scRender(box) {
  const r = SC.report;
  const host = $('.sc-list', box);
  if (!r) {
    $('.sc-info', box).textContent = 'Analizando la carpeta…';
    host.innerHTML = '<div class="rl-empty">Analizando…</div>';
    return scFoot(box);
  }
  const list = scVisible();
  const counts = SC_LEVELS.map(([min], i) => r.items.filter((m) => m.score >= min && (i === 0 || m.score < SC_LEVELS[i - 1][0])).length);
  $('.sc-info', box).innerHTML = `Analizados <b>${r.examined}</b> mensajes de <b>${esc(r.folder_name)}</b> guardados en este equipo:
    <span class="sc-pill sc-4">${counts[0]} muy probables</span><span class="sc-pill sc-3">${counts[1]} probables</span>
    <span class="sc-pill sc-2">${counts[2]} sospechosos</span>. Se muestran <b>${list.length}</b>.`;
  if (!list.length) {
    host.innerHTML = `<div class="rl-empty">${icon('checkcircle')}<div class="big">No hay mensajes sospechosos</div>
      <div>${r.items.length ? 'Baje la puntuación mínima para ver más.' : 'Ningún mensaje de esta carpeta parece spam.'}</div></div>`;
    return scFoot(box);
  }
  const allOn = list.every((m) => SC.sel.has(m.id));
  host.innerHTML = `<table class="pd-table sc-table"><thead><tr>
      <th class="sc-c"><input type="checkbox" data-scall ${allOn ? 'checked' : ''} title="Marcar todos los que se ven"></th>
      <th class="sc-p">Spam</th><th class="sc-w">Remitente</th><th>Asunto y motivos</th><th class="pd-d">Fecha</th></tr></thead><tbody>
    ${list.map((m) => {
      const [, cls, label] = scLevel(m.score);
      const bad = m.reasons.filter((x) => x.pts > 0);
      const good = m.reasons.filter((x) => x.pts < 0);
      const tip = m.reasons.map((x) => `${x.pts > 0 ? '+' : ''}${x.pts}  ${x.text}`).join('\n');
      return `<tr data-id="${esc(m.id)}" class="${cls} ${SC.sel.has(m.id) ? 'on' : ''}">
        <td class="sc-c"><input type="checkbox" data-sc ${SC.sel.has(m.id) ? 'checked' : ''}></td>
        <td class="sc-p" title="${esc(label)}"><div class="sc-score"><b>${m.score}</b><span class="sc-bar"><i style="width:${m.score}%"></i></span></div><small>${esc(label)}</small></td>
        <td class="sc-w"><div class="pd-who">${avatarHtml(m.sender, 'sm')}<div><b>${esc(m.sender.name || m.sender.email || '(sin remitente)')}</b>${m.sender.name ? `<span>${esc(m.sender.email)}</span>` : ''}</div></div></td>
        <td class="sc-s" title="${esc(tip)}"><div class="sc-subj ${m.is_read ? '' : 'unread'}">${m.has_attachments ? icon('attach') : ''}${esc(m.subject || '(sin asunto)')}</div>
          <div class="sc-why">${bad.slice(0, 3).map((x) => `<span class="sc-r">${esc(x.text)}</span>`).join('')}${bad.length > 3 ? `<span class="sc-more">+${bad.length - 3}</span>` : ''}${good.slice(0, 1).map((x) => `<span class="sc-r good">${esc(x.text)}</span>`).join('')}</div></td>
        <td class="pd-d">${esc(shortDate(m.received))}</td></tr>`;
    }).join('')}</tbody></table>`;
  scFoot(box);
}

function scFoot(box) {
  const ov = box.closest('.overlay');
  const n = SC.sel.size;
  const del = $('[data-scdel]', ov), junk = $('[data-scjunk]', ov);
  if (del) { del.disabled = !n; del.textContent = n ? `Eliminar ${n} seleccionado${n === 1 ? '' : 's'}` : 'Eliminar seleccionados'; }
  if (junk) { junk.disabled = !n || SC.report?.kind === 'junk'; junk.textContent = 'Mover a No deseado'; }
  const ham = $('[data-scham]', ov);
  if (ham) ham.disabled = !n;
  scLearnInfo(box);
  $('.sc-seln', box).textContent = n ? `${n} seleccionado${n === 1 ? '' : 's'}` : '';
}

async function scLoad(box) {
  SC.report = null;
  SC.sel.clear();
  scRender(box);
  try {
    SC.report = await invoke('spam_scan', { account: SC.acc, folder: SC.folder });
    SC.report.kind = folderOf(SC.acc, SC.folder)?.kind || '';
  } catch (e) {
    $('.sc-list', box).innerHTML = `<div class="rl-empty err">${esc(String(e))}</div>`;
    return;
  }
  scRender(box);
}

/** Quita de la lista los mensajes ya tratados y refresca la carpeta. */
function scDone(box, ids) {
  const gone = new Set(ids);
  SC.report.items = SC.report.items.filter((m) => !gone.has(m.id));
  SC.report.examined -= ids.length;
  SC.sel.clear();
  scRender(box);
  if (S.cur?.acc === SC.acc && S.cur?.folder === SC.folder) {
    if (typeof removeFromList === 'function') removeFromList(S.items.filter((m) => gone.has(m.id)));
    setTimeout(() => loadList(false, true), 1200);
  }
}

async function scDelete(box, btn) {
  const ids = [...SC.sel];
  if (!ids.length) return;
  const ok = await confirmDialog('SpamCleaner', `¿Eliminar ${ids.length} mensaje${ids.length === 1 ? '' : 's'}? Irán a Elementos eliminados, desde donde aún se pueden recuperar.`, 'Eliminar');
  if (!ok) return;
  btn.disabled = true;
  try {
    await scLearn(ids, true);
    await invoke('delete_messages', { account: SC.acc, ids, folder: SC.folder, hard: false });
    toast(`SpamCleaner: ${ids.length} mensaje${ids.length === 1 ? '' : 's'} eliminado${ids.length === 1 ? '' : 's'}.`);
    scDone(box, ids);
  } catch (e) { toast(String(e), true); scFoot(box); }
}

async function scJunk(box, btn) {
  const ids = [...SC.sel];
  if (!ids.length) return;
  btn.disabled = true;
  try {
    await scLearn(ids, true);
    await invoke('junk_messages', { account: SC.acc, ids });
    toast(`SpamCleaner: ${ids.length} mensaje${ids.length === 1 ? '' : 's'} movido${ids.length === 1 ? '' : 's'} a Correo no deseado.`);
    scDone(box, ids);
  } catch (e) { toast(String(e), true); scFoot(box); }
}

// ---------------------------------------------------------------- aprendizaje
/** SpamCleaner aprende de lo marcado (si falla, no impide eliminar o mover). */
async function scLearn(ids, spam) {
  try {
    const l = await invoke('spam_learn', { account: SC.acc, ids, spam });
    if (SC.report) SC.report.learned = l;
  } catch (e) { console.warn('spam_learn', e); }
}

/** «No es spam»: quita los marcados de la lista y aprende que son correo bueno. */
async function scHam(box, btn) {
  const ids = [...SC.sel];
  if (!ids.length) return;
  btn.disabled = true;
  await scLearn(ids, false);
  toast(`SpamCleaner: aprendido que ${ids.length === 1 ? 'ese mensaje no es spam' : `esos ${ids.length} mensajes no son spam`}.`);
  const gone = new Set(ids);
  SC.report.items = SC.report.items.filter((m) => !gone.has(m.id));
  SC.sel.clear();
  scRender(box);
}

function scLearnInfo(box) {
  const el = $('.sc-learn', box);
  const l = SC.report?.learned;
  if (!el || !l) return;
  const n = l.spam + l.ham;
  const p = (k, s, pl) => `${k} ${k === 1 ? s : pl}`;
  el.innerHTML = `${icon('sparkle')}<span>${n || l.auto_ham
    ? `Aprendido de ${p(l.spam, 'mensaje marcado como spam', 'mensajes marcados como spam')} y ${p(l.ham + l.auto_ham, 'mensaje bueno', 'mensajes buenos')}${l.auto_ham ? ` (${l.auto_ham} de ellos, porque los respondió o reenvió)` : ''}. Cuanto más marque, mejor acierta.`
    : 'SpamCleaner aprende de usted: lo que elimine o mueva a No deseado desde aquí cuenta como spam, y lo que marque «No es spam», como correo bueno.'}</span>
    ${n || l.auto_ham ? '<button class="link" data-scforget>Olvidar lo aprendido</button>' : ''}`;
}

async function scForget(box) {
  if (!(await confirmDialog('SpamCleaner', '¿Olvidar todo lo que SpamCleaner ha aprendido en esta cuenta? Las puntuaciones volverán a ser solo las de las reglas fijas.', 'Olvidar'))) return;
  try {
    await invoke('spam_forget', { account: SC.acc });
    toast('SpamCleaner ha olvidado lo aprendido.');
    scLoad(box);
  } catch (e) { toast(String(e), true); }
}

function showSpamCleaner() {
  if (!S.cur?.acc || !S.cur?.folder) return toast('Seleccione primero una carpeta.', true);
  SC.acc = S.cur.acc; SC.folder = S.cur.folder; SC.min = 30; SC.filter = ''; SC.sel.clear();
  const fname = folderOf(SC.acc, SC.folder)?.name || 'la carpeta';
  dialog(`SpamCleaner — ${fname}`, `<div class="pd sc">
      <p class="pd-intro">Puntúa de <b>0 a 100</b> la probabilidad de que cada mensaje sea <b>spam o fraude</b>: remitentes que imitan a un banco o a una empresa,
        enlaces engañosos, adjuntos peligrosos, palabras típicas… y descuenta lo que da confianza (su dominio, sus contactos, a quien ha escrito).
        Marque los que quiera quitar y pulse <b>Eliminar</b>. Pase el ratón sobre el asunto para ver todos los motivos; doble clic para abrir el mensaje.</p>
      <div class="pd-bar"><div class="pd-search">${icon('search')}<input type="search" id="scFilter" placeholder="Buscar remitente, asunto o texto…" autocomplete="off"></div>
        <label class="pd-sortsel">Mostrar <select id="scMin">
          <option value="70">solo muy probables (70 o más)</option><option value="50">desde probables (50 o más)</option>
          <option value="30" selected>desde sospechosos (30 o más)</option><option value="10">todos los puntuados (10 o más)</option></select></label>
        <button class="btn sm" id="scPick" title="Marcar los de 70 puntos o más que se ven">Marcar muy probables</button>
        <button class="btn sm" id="scNone">Desmarcar</button>
        <span class="spacer"></span><span class="sc-seln"></span>
        <button class="ibtn" data-screload title="Volver a analizar">${icon('sync')}</button></div>
      <div class="pd-info sc-info"></div>
      <div class="sc-learn"></div>
      <div class="pd-list sc-list"></div>
      <p class="hint">Solo se analiza el correo guardado en este equipo (según la caché configurada). Es una estimación: revise la lista antes de eliminar.</p></div>`,
  [{ label: 'Eliminar seleccionados', primary: true, onClick: (close, btn, ov) => scDelete($('.sc', ov), btn) },
    { label: 'Mover a No deseado', onClick: (close, btn, ov) => scJunk($('.sc', ov), btn) },
    { label: 'No es spam', onClick: (close, btn, ov) => scHam($('.sc', ov), btn) },
    { label: 'Cerrar', value: null }], 1100);
  const ov = $$('.overlay').pop();
  const box = $('.sc', ov);
  const [bDel, bJunk, bHam] = $$('.dfoot .btn', ov);
  bHam.dataset.scham = '1';
  bHam.title = 'Quita los marcados de la lista y SpamCleaner aprende que ese correo es bueno';
  bDel.dataset.scdel = '1';
  bDel.classList.add('danger');
  bJunk.dataset.scjunk = '1';
  box.addEventListener('change', (e) => {
    const t = e.target;
    if (t.matches('[data-sc]')) {
      const tr = t.closest('tr');
      t.checked ? SC.sel.add(tr.dataset.id) : SC.sel.delete(tr.dataset.id);
      tr.classList.toggle('on', t.checked);
      const all = $('[data-scall]', box);
      if (all) all.checked = scVisible().every((m) => SC.sel.has(m.id));
      return scFoot(box);
    }
    if (t.matches('[data-scall]')) {
      scVisible().forEach((m) => (t.checked ? SC.sel.add(m.id) : SC.sel.delete(m.id)));
      return scRender(box);
    }
    if (t.id === 'scMin') { SC.min = +t.value; return scRender(box); }
  });
  let typing;
  $('#scFilter', box).addEventListener('input', (e) => { clearTimeout(typing); typing = setTimeout(() => { SC.filter = e.target.value; scRender(box); }, 120); });
  $('#scFilter', box).addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); } });
  $('#scPick', box).addEventListener('click', () => { scVisible().filter((m) => m.score >= 70).forEach((m) => SC.sel.add(m.id)); scRender(box); });
  $('#scNone', box).addEventListener('click', () => { SC.sel.clear(); scRender(box); });
  box.addEventListener('click', (e) => {
    if (e.target.closest('[data-screload]')) return scLoad(box);
    if (e.target.closest('[data-scforget]')) return scForget(box);
    const tr = e.target.closest('tbody tr');
    if (tr && !e.target.closest('input')) { const c = $('[data-sc]', tr); c.checked = !c.checked; c.dispatchEvent(new Event('change', { bubbles: true })); }
  });
  box.addEventListener('dblclick', (e) => {
    const tr = e.target.closest('tbody tr');
    if (!tr) return;
    const m = SC.report?.items.find((x) => x.id === tr.dataset.id);
    invoke('open_message_window', { account: SC.acc, message: tr.dataset.id, subject: m?.subject || '' }).catch((x) => toast(String(x), true));
  });
  scLoad(box);
}
