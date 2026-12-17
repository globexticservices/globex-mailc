// PubliDetector: remitentes de la Bandeja de entrada a los que nunca se ha contestado (ni a ellos
// ni a nadie que fuera en copia). Permite moverlos a Correo no deseado y añadirlos a una regla
// del servidor («PubliDetector») que los envía siempre allí.

const PD = { acc: null, report: null, all: false, filter: '', mv: new Set(), rl: new Set(), del: new Set(), sort: { key: 'count', dir: -1 } };
// Ordenaciones: clave → [etiqueta, valor de comparación, sentido inicial]
const PD_SORTS = {
  count: ['Nº de mensajes', (s) => s.count, -1],
  last: ['Último mensaje', (s) => s.last, -1],
  name: ['Remitente', (s) => (s.name || s.email).toLowerCase(), 1],
  email: ['Dirección', (s) => s.email, 1],
  domain: ['Dominio', (s) => s.email.split('@')[1] || '', 1],
  subject: ['Asunto', (s) => (s.subjects[0] || '').toLowerCase(), 1],
  sel: ['Seleccionados primero', (s) => (PD.del.has(s.email) ? 3 : PD.mv.has(s.email) ? 2 : PD.rl.has(s.email) ? 1 : 0), -1],
};
const pdWords = () => PD.filter.trim().toLowerCase().split(/\s+/).filter(Boolean);
// Resalta las palabras buscadas en un texto (escapado)
function pdHl(text) {
  const words = pdWords();
  if (!words.length || !text) return esc(text || '');
  const low = text.toLowerCase();
  const marks = new Array(text.length).fill(false);
  for (const w of words) for (let i = low.indexOf(w); i >= 0; i = low.indexOf(w, i + 1)) for (let k = i; k < i + w.length; k++) marks[k] = true;
  let out = '', open = false;
  for (let i = 0; i < text.length; i++) {
    if (marks[i] !== open) { out += marks[i] ? '<mark>' : '</mark>'; open = marks[i]; }
    out += esc(text[i]);
  }
  return out + (open ? '</mark>' : '');
}
const pdSet = (k) => (k === 'mv' ? PD.mv : k === 'del' ? PD.del : PD.rl);
const pdOn = (em) => PD.mv.has(em) || PD.rl.has(em) || PD.del.has(em);

// Lista filtrada (todas las palabras buscadas deben aparecer en nombre, dirección o asuntos) y ordenada
function pdVisible() {
  const words = pdWords();
  const [, val] = PD_SORTS[PD.sort.key];
  const dir = PD.sort.dir;
  return (PD.report?.senders || [])
    .filter((s) => (PD.all || (!s.internal && !s.contact)) &&
      (!words.length || words.every((w) => `${s.name} ${s.email} ${s.subjects.join(' ')}`.toLowerCase().includes(w))))
    .sort((a, b) => {
      const x = val(a), y = val(b);
      const c = typeof x === 'number' ? x - y : String(x).localeCompare(String(y), 'es');
      return c * dir || b.count - a.count || a.email.localeCompare(b.email);
    });
}

function pdTh(key, label, cls = '') {
  const on = PD.sort.key === key;
  return `<th class="pd-sort ${cls} ${on ? 'sorted' : ''}" data-pdsort="${key}" title="Ordenar por ${esc(PD_SORTS[key][0].toLowerCase())}">${label}<span class="pd-arrow">${on ? (PD.sort.dir > 0 ? '▲' : '▼') : ''}</span></th>`;
}

function pdRender(box) {
  const list = pdVisible();
  const host = $('.pd-list', box);
  const r = PD.report;
  $('.pd-info', box).innerHTML = r
    ? `Se han analizado <b>${r.examined}</b> mensajes de la Bandeja de entrada y <b>${r.replied_addresses}</b> direcciones a las que ha escrito.
       <b>${list.length}</b> remitentes nunca han recibido respuesta${PD.all ? '' : ' (sin contar contactos ni remitentes de su dominio)'}${pdWords().length ? ' que coinciden con la búsqueda' : ''}.`
    : 'Analizando la Bandeja de entrada y Elementos enviados…';
  if (!r) { host.innerHTML = `<div class="rl-empty">Analizando…</div>`; return pdFoot(box); }
  if (!list.length) {
    host.innerHTML = `<div class="rl-empty">${icon('checkcircle')}<div class="big">No hay remitentes sin contestar</div><div>Ha contestado a todos los remitentes de la Bandeja de entrada${PD.filter ? ' que coinciden con la búsqueda' : ''}.</div></div>`;
    return pdFoot(box);
  }
  const allMv = list.every((s) => PD.mv.has(s.email)), allRl = list.every((s) => PD.rl.has(s.email)), allDel = list.every((s) => PD.del.has(s.email));
  host.innerHTML = `<table class="pd-table"><thead><tr>
      <th class="pd-c" title="Mover su correo a Correo no deseado"><label><input type="checkbox" data-pdall="mv" ${allMv ? 'checked' : ''}> Mover</label></th>
      <th class="pd-c" title="Eliminar su correo (a Elementos eliminados)"><label><input type="checkbox" data-pdall="del" ${allDel ? 'checked' : ''}> Borrar</label></th>
      <th class="pd-c" title="Crear regla: mover siempre a Correo no deseado"><label><input type="checkbox" data-pdall="rl" ${allRl ? 'checked' : ''}> Regla</label></th>
      ${pdTh('name', 'Remitente', 'pd-wh')}${pdTh('count', 'Mensajes', 'pd-n')}${pdTh('last', 'Último', 'pd-d')}${pdTh('subject', 'Asuntos recientes')}</tr></thead><tbody>
    ${list.map((s) => `<tr data-e="${esc(s.email)}" class="${pdOn(s.email) ? 'on' : ''} ${PD.del.has(s.email) ? 'del' : ''}">
      <td class="pd-c"><input type="checkbox" data-pd="mv" ${PD.mv.has(s.email) ? 'checked' : ''}></td>
      <td class="pd-c"><input type="checkbox" data-pd="del" ${PD.del.has(s.email) ? 'checked' : ''}></td>
      <td class="pd-c"><input type="checkbox" data-pd="rl" ${PD.rl.has(s.email) ? 'checked' : ''}></td>
      <td class="pd-who">${avatarHtml(s, 'sm')}<div><b>${pdHl(s.name || s.email)}</b>${s.name ? `<span>${pdHl(s.email)}</span>` : ''}
        ${s.contact ? '<span class="td-badge">Contacto</span>' : ''}${s.internal ? '<span class="td-badge">Mi dominio</span>' : ''}</div></td>
      <td class="pd-n">${s.count}</td>
      <td class="pd-d">${esc(shortDate(s.last))}</td>
      <td class="pd-s" title="${esc(s.subjects.join('\n'))}">${pdHl(s.subjects.join(' · '))}</td></tr>`).join('')}
    </tbody></table>`;
  pdFoot(box);
}

function pdFoot(box) {
  const mv = PD.mv.size, rl = PD.rl.size, del = PD.del.size;
  const btn = $('[data-pdgo]', box.closest('.overlay'));
  if (!btn) return;
  btn.disabled = !mv && !rl && !del;
  btn.classList.toggle('danger', del > 0);
  btn.textContent = !mv && !rl && !del ? 'Aplicar'
    : [mv ? `Mover ${mv}` : '', del ? `Borrar ${del}` : '', rl ? `Regla para ${rl}` : ''].filter(Boolean).join(' · ');
}

async function pdLoad(box) {
  PD.report = null; pdRender(box);
  try {
    PD.report = await invoke('publi_detect', { account: PD.acc });
    if (!PD.report.has_junk) toast('Esta cuenta no tiene carpeta de Correo no deseado: no se podrá mover el correo.', true);
  } catch (e) {
    $('.pd-list', box).innerHTML = `<div class="rl-empty err">${esc(String(e))}</div>`;
    return;
  }
  pdRender(box);
}

async function pdApply(box, btn) {
  const byEmail = new Map(PD.report.senders.map((s) => [s.email, s]));
  const addr = (set) => [...set].map((e) => ({ name: byEmail.get(e)?.name || '', email: e }));
  const mv = addr(PD.mv), rl = addr(PD.rl), del = addr(PD.del);
  const parts = [];
  if (mv.length) parts.push(`mover a Correo no deseado todo el correo de ${mv.length} remitente(s) que hay en la Bandeja de entrada (también el antiguo que solo está en el servidor)`);
  if (del.length) parts.push(`ELIMINAR todo el correo de ${del.length} remitente(s) que hay en la Bandeja de entrada, también el antiguo del servidor (irá a Elementos eliminados, desde donde aún se puede recuperar)`);
  if (rl.length) parts.push(`añadir ${rl.length} remitente(s) a la regla «PubliDetector», que moverá siempre su correo a Correo no deseado`);
  if (!(await confirmDialog('PubliDetector', `Se va a ${parts.join(' y ')}. ¿Continuar?`, 'Aplicar'))) return;
  btn.disabled = true;
  btn.textContent = 'Aplicando…';
  try {
    const r = await ruleCall('publi_apply', { account: PD.acc, moveSenders: mv, ruleSenders: rl, deleteSenders: del });
    const msg = [];
    if (mv.length) msg.push(`${r.moved} mensaje(s) movidos a Correo no deseado`);
    if (del.length) msg.push(`${r.deleted} mensaje(s) eliminados`);
    if (rl.length) msg.push(r.ruled ? `${r.ruled} remitente(s) añadidos a la regla «PubliDetector»` : 'los remitentes ya estaban en la regla «PubliDetector»');
    toast(`PubliDetector: ${msg.join('; ')}.`);
    // Los remitentes movidos desaparecen de la lista
    const done = new Set([...PD.mv, ...PD.del]);
    PD.report.senders = PD.report.senders.filter((s) => !done.has(s.email));
    PD.mv.clear(); PD.rl.clear(); PD.del.clear();
    pdRender(box);
    if (S.cur?.acc === PD.acc) loadList(true);
  } catch (e) {
    ruleErr(e);
    pdFoot(box);
  }
}

function showPubliDetector(acc) {
  PD.acc = acc || S.cur?.acc || S.accounts[0]?.id;
  if (!PD.acc) return toast('Agregue primero una cuenta.', true);
  PD.mv.clear(); PD.rl.clear(); PD.del.clear(); PD.filter = ''; PD.all = false; PD.sort = { key: 'count', dir: -1 };
  const accs = S.accounts.length > 1
    ? `<select id="pdAcc">${S.accounts.map((a) => `<option value="${esc(a.id)}" ${a.id === PD.acc ? 'selected' : ''}>${esc(a.label || a.email)}</option>`).join('')}</select>`
    : '';
  dialog('PubliDetector', `<div class="pd">
      <p class="pd-intro">Remitentes de la <b>Bandeja de entrada</b> a los que <b>nunca ha contestado</b>, ni a ellos ni a ninguna de las personas que iban
        en copia (CC). Suelen ser publicidad, boletines y notificaciones automáticas. Marque <b>Mover</b> para llevar su correo a Correo no deseado,
        <b>Borrar</b> para eliminarlo y <b>Regla</b> para que el servidor envíe siempre su correo a No deseado.</p>
      <div class="pd-bar"><div class="pd-search">${icon('search')}<input type="search" id="pdFilter" placeholder="Buscar remitente, dirección, dominio o asunto…" autocomplete="off" title="Varias palabras: deben aparecer todas (Ctrl+F)"></div>
        <label class="pd-sortsel">Ordenar por <select id="pdSort">${Object.entries(PD_SORTS).map(([k, [l]]) => `<option value="${k}">${esc(l)}</option>`).join('')}</select></label>
        <button class="ibtn" id="pdDir" title="Invertir el orden">${icon('arrowdown')}</button>
        <label class="check" title="Mostrar también los remitentes que están en sus contactos o son de su dominio"><input type="checkbox" id="pdAll"> Incluir contactos y mi dominio</label>
        <span class="spacer"></span>${accs}<button class="ibtn" data-pdreload title="Volver a analizar">${icon('sync')}</button></div>
      <div class="pd-info"></div>
      <div class="pd-list"></div></div>`,
  [{ label: 'Aplicar', primary: true, onClick: (close, btn, ov) => pdApply($('.pd', ov), btn) },
    { label: 'Cerrar', value: null }], 980);
  const ov = $$('.overlay').pop();
  const box = $('.pd', ov);
  $('.dfoot .btn.primary', ov).dataset.pdgo = '1';
  box.addEventListener('change', (e) => {
    const t = e.target;
    if (t.dataset.pd) {
      const tr = t.closest('tr'), em = tr.dataset.e;
      const set = pdSet(t.dataset.pd);
      t.checked ? set.add(em) : set.delete(em);
      // Mover y Borrar se excluyen
      const other = t.dataset.pd === 'mv' ? 'del' : t.dataset.pd === 'del' ? 'mv' : null;
      if (other && t.checked) { pdSet(other).delete(em); $(`[data-pd="${other}"]`, tr).checked = false; const oa = $(`[data-pdall="${other}"]`, box); if (oa) oa.checked = false; }
      tr.classList.toggle('on', pdOn(em));
      tr.classList.toggle('del', PD.del.has(em));
      const all = $(`[data-pdall="${t.dataset.pd}"]`, box);
      if (all) all.checked = pdVisible().every((s) => set.has(s.email));
      return pdFoot(box);
    }
    if (t.dataset.pdall) {
      const set = pdSet(t.dataset.pdall);
      const other = t.dataset.pdall === 'mv' ? PD.del : t.dataset.pdall === 'del' ? PD.mv : null;
      pdVisible().forEach((s) => { if (t.checked) { set.add(s.email); other?.delete(s.email); } else set.delete(s.email); });
      return pdRender(box);
    }
    if (t.id === 'pdAll') { PD.all = t.checked; return pdRender(box); }
    if (t.id === 'pdAcc') { PD.acc = t.value; PD.mv.clear(); PD.rl.clear(); PD.del.clear(); return pdLoad(box); }
  });
  const syncSort = () => {
    $('#pdSort', box).value = PD.sort.key;
    $('#pdDir', box).innerHTML = icon(PD.sort.dir > 0 ? 'arrowup' : 'arrowdown');
    $('#pdDir', box).title = PD.sort.dir > 0 ? 'Orden ascendente (clic para invertir)' : 'Orden descendente (clic para invertir)';
  };
  const setSort = (key, dir) => { PD.sort = { key, dir: dir ?? PD_SORTS[key][2] }; syncSort(); pdRender(box); };
  $('#pdSort', box).addEventListener('change', (e) => { e.stopPropagation(); setSort(e.target.value); });
  $('#pdDir', box).addEventListener('click', () => setSort(PD.sort.key, -PD.sort.dir));
  syncSort();
  // Clic en la cabecera de una columna: ordena por ella; otro clic invierte el orden
  $('.pd-list', box).addEventListener('click', (e) => {
    const th = e.target.closest('[data-pdsort]');
    if (th) setSort(th.dataset.pdsort, PD.sort.key === th.dataset.pdsort ? -PD.sort.dir : undefined);
  });
  let typing;
  $('#pdFilter', box).addEventListener('input', (e) => { clearTimeout(typing); typing = setTimeout(() => { PD.filter = e.target.value; pdRender(box); }, 120); });
  ov.addEventListener('keydown', (e) => { if (e.ctrlKey && e.key.toLowerCase() === 'f') { e.preventDefault(); $('#pdFilter', box).select(); } });
  // Enter en el filtro no debe aplicar
  $('#pdFilter', box).addEventListener('keydown', (e) => {
    if (e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); }
    if (e.key === 'Escape' && e.target.value) { e.preventDefault(); e.stopPropagation(); e.target.value = ''; PD.filter = ''; pdRender(box); }
  });
  box.addEventListener('click', (e) => {
    if (e.target.closest('[data-pdreload]')) return pdLoad(box);
    // Clic en la fila (fuera de las casillas) marca «Mover»
    const tr = e.target.closest('tbody tr');
    if (tr && !e.target.closest('input')) { const c = $('[data-pd="mv"]', tr); c.checked = !c.checked; c.dispatchEvent(new Event('change', { bubbles: true })); }
  });
  pdLoad(box);
}
