// Reglas de la bandeja de entrada: se guardan en el servidor (Exchange las aplica al correo que
// llega aunque la aplicación esté cerrada) y se pueden ejecutar al momento sobre una carpeta.

/** Llamada a un comando de reglas con las confirmaciones que pueda pedir el servidor. */
async function ruleCall(cmd, args) {
  try {
    return await invoke(cmd, { force: false, ...args });
  } catch (err) {
    const s = String(err);
    if (s.includes('OUTLOOK_BLOB')) {
      const ok = await confirmDialog('Reglas de Outlook de escritorio',
        'Este buzón tiene reglas creadas en Outlook de escritorio que solo se ejecutan en ese programa (con sonidos, alertas, ' +
        'carpetas de archivos PST…). Exchange no permite cambiar las reglas desde otra aplicación sin quitar esas reglas solo de cliente. ' +
        'Las reglas que se ejecutan en el servidor no se ven afectadas. ¿Desea continuar?', 'Continuar');
      if (!ok) throw new Error('cancelado');
      return invoke(cmd, { ...args, force: true });
    }
    if (s.includes('NEED_CONSENT')) {
      const ok = await confirmDialog('Permiso necesario',
        'Para gestionar las reglas, Globex MailC necesita el permiso «MailboxSettings.ReadWrite» de Microsoft 365, que esta cuenta ' +
        'aún no ha concedido. Se abrirá el navegador para volver a iniciar sesión y concederlo.', 'Iniciar sesión');
      if (!ok) throw new Error('cancelado');
      toast('Complete el inicio de sesión en el navegador…');
      await invoke('reauthorize', { account: args.account });
      return invoke(cmd, { force: false, ...args });
    }
    throw err;
  }
}

const ruleErr = (e) => { if (!String(e).includes('cancelado')) toast(String(e).replace(/^Error: /, ''), true); };

// «Ana Ruiz <ana@x.es>; @acme.com» → direcciones
function parseAddrList(s) {
  // Con «Nombre <dirección>» se respeta la coma de «Apellido, Nombre»; si no, la coma también separa (dominios sueltos)
  const parts = /</.test(s || '') ? splitAddressList(s) : (s || '').split(/[;,]/).map((x) => x.trim()).filter(Boolean);
  return parts.map((x) => {
    const m = x.match(/^"?(.*?)"?\s*<([^>]+)>$/);
    return m ? { name: m[1].trim(), email: m[2].trim() } : { name: '', email: x };
  });
}
const addrListText = (list) => (list || []).map((a) => (a.name && a.name !== a.email ? `${a.name} <${a.email}>` : a.email)).join('; ');
const parseStrList = (s) => (s || '').split(';').map((x) => x.trim()).filter(Boolean);
const strListText = (list) => (list || []).join('; ');

function folderSelectOptions(acc, selected, { none } = {}) {
  const list = S.folders[acc] || [];
  const build = (parent, depth) => sortedChildren(list, parent).map((f) =>
    `<option value="${esc(f.id)}" ${f.id === selected ? 'selected' : ''}>${'   '.repeat(depth)}${esc(f.name)}</option>` + build(f.id, depth + 1)).join('');
  return (none ? `<option value="">${esc(none)}</option>` : '') + build(null, 0);
}

const inboxOf = (acc) => (S.folders[acc] || []).find((f) => f.kind === 'inbox')?.id || '';

/** Descripción breve de una regla: «De ana@x · El asunto contiene «factura» → Mover a Facturas». */
function ruleSummary(acc, r) {
  const c = [];
  if (r.from?.length) c.push(`De ${addrListText(r.from)}`);
  if (r.sender_contains?.length) c.push(`El remitente contiene «${r.sender_contains.join('» o «')}»`);
  if (r.subject_contains?.length) c.push(`El asunto contiene «${r.subject_contains.join('» o «')}»`);
  if (r.body_contains?.length) c.push(`El cuerpo contiene «${r.body_contains.join('» o «')}»`);
  if (r.sent_to?.length) c.push(`Enviado a ${addrListText(r.sent_to)}`);
  if (r.has_attachments) c.push('Con datos adjuntos');
  const a = [];
  if (r.delete) a.push('Eliminar');
  else if (r.move_to) a.push(`Mover a «${folderOf(acc, r.move_to)?.name || 'carpeta'}»`);
  if (r.mark_read) a.push('Marcar como leído');
  if (r.stop) a.push('No aplicar más reglas');
  if (r.unsupported?.length) a.push(`Otras opciones: ${r.unsupported.join(', ')}`);
  return { cond: c.join(' · ') || 'Todos los mensajes', act: a.join(' · ') };
}

function ruleActionText(acc, r) {
  if (r.delete) return 'eliminados';
  if (r.move_to) return `movidos a «${folderOf(acc, r.move_to)?.name || 'carpeta'}»`;
  return 'marcados como leídos';
}

/** Ejecuta la regla en una carpeta y muestra el resultado. */
async function runRuleNow(acc, rule, folder, includeServer) {
  const fname = folderOf(acc, folder)?.name || 'la carpeta';
  toast(`Ejecutando la regla «${rule.name}» en «${fname}»…`);
  try {
    const r = await invoke('run_rule', { account: acc, rule, folder, includeServer });
    toast(r.matched
      ? `Regla «${rule.name}»: ${r.matched} mensaje(s) ${ruleActionText(acc, rule)} (de ${r.examined} examinados en «${fname}»).`
      : `Regla «${rule.name}»: ningún mensaje de «${fname}» cumple las condiciones (${r.examined} examinados).`);
    if (S.cur?.acc === acc) loadList(true);
  } catch (e) { ruleErr(e); }
}

/**
 * Crear o modificar una regla. opts.runFolder: carpeta propuesta para «Ejecutar ahora».
 * Devuelve true si se guardó.
 */
async function ruleDialog(acc, rule, opts = {}) {
  const r = { enabled: true, stop: true, from: [], sender_contains: [], subject_contains: [], body_contains: [], sent_to: [], editable: true, ...rule };
  const isNew = !r.id;
  const runFolder = opts.runFolder || inboxOf(acc);
  if (!r.editable) {
    const s = ruleSummary(acc, r);
    await dialog(`Regla «${r.name}»`, `<p>Esta regla usa opciones que Globex MailC no puede editar (<b>${esc(r.unsupported.join(', '))}</b>).
      Puede activarla, desactivarla o eliminarla desde el administrador de reglas; para modificarla use Outlook o Outlook en la Web.</p>
      <div class="rl-desc"><div>${esc(s.cond)}</div><div>→ ${esc(s.act)}</div></div>`, [{ label: 'Cerrar', primary: true }], 520);
    return false;
  }
  const row = (key, label, value, ph, ac) => `<label class="check rl-c"><input type="checkbox" data-on="${key}" ${value ? 'checked' : ''}> ${label}</label>
    <div class="${ac ? 'sf-ac' : ''}"><input type="text" data-val="${key}" value="${esc(value)}" placeholder="${esc(ph)}" autocomplete="off"></div>`;
  const body = `
    <div class="field"><label>Nombre de la regla</label><input type="text" id="rlName" value="${esc(r.name || '')}" placeholder="Por ejemplo: Facturas de ACME"></div>
    <div class="rl-sec">Cuando llegue un mensaje que cumpla <b>todas</b> las condiciones marcadas</div>
    <div class="rl-grid">
      ${row('from', 'De', addrListText(r.from), 'Remitentes (separados por ;)', true)}
      ${row('sender', 'El remitente contiene', strListText(r.sender_contains), 'Por ejemplo: @acme.com; boletín')}
      ${row('subject', 'El asunto contiene', strListText(r.subject_contains), 'Palabras o frases (separadas por ;)')}
      ${row('body', 'El cuerpo contiene', strListText(r.body_contains), 'Palabras o frases (separadas por ;)')}
      ${row('to', 'Enviado a', addrListText(r.sent_to), 'Destinatarios (Para o CC)', true)}
      <label class="check rl-c"><input type="checkbox" id="rlAtt" ${r.has_attachments ? 'checked' : ''}> Tiene datos adjuntos</label><span></span>
    </div>
    <div class="rl-sec">Hacer lo siguiente</div>
    <div class="rl-grid">
      <label class="check rl-c"><input type="checkbox" id="rlMove" ${r.move_to && !r.delete ? 'checked' : ''}> Mover a la carpeta</label>
      <div class="rl-fsel"><select id="rlFolder">${folderSelectOptions(acc, r.move_to, { none: 'Seleccione una carpeta…' })}</select>
        <button type="button" class="btn" id="rlNewFolder" data-acc="${esc(acc)}" title="Crear una carpeta o subcarpeta nueva">${icon('plus')} Nueva carpeta…</button></div>
      <label class="check rl-c"><input type="checkbox" id="rlRead" ${r.mark_read ? 'checked' : ''}> Marcar como leído</label><span></span>
      <label class="check rl-c"><input type="checkbox" id="rlDel" ${r.delete ? 'checked' : ''}> Eliminar (mover a Elementos eliminados)</label><span></span>
      <label class="check rl-c"><input type="checkbox" id="rlStop" ${r.stop ? 'checked' : ''}> No aplicar más reglas</label><span></span>
    </div>
    <label class="check"><input type="checkbox" id="rlEnabled" ${r.enabled ? 'checked' : ''}> Regla activada (el servidor la aplica al correo que llega)</label>
    <div class="rl-run">
      <label class="check"><input type="checkbox" id="rlRun" ${opts.run !== false ? 'checked' : ''}> <b>Ejecutar esta regla ahora</b> en la carpeta</label>
      <select id="rlRunFolder">${folderSelectOptions(acc, runFolder)}</select>
      <label class="check rl-sub"><input type="checkbox" id="rlRunSrv" checked> Incluir también el correo antiguo que solo está en el servidor</label>
    </div>`;
  let saved = false;
  await dialog(isNew ? 'Nueva regla' : 'Modificar regla', body, [
    { label: isNew ? 'Crear regla' : 'Guardar', primary: true, onClick: async (close, btn, ov) => {
      const on = (k) => $(`[data-on="${k}"]`, ov).checked;
      const val = (k) => $(`[data-val="${k}"]`, ov).value;
      const nr = {
        ...r,
        name: $('#rlName', ov).value.trim(),
        from: on('from') ? parseAddrList(val('from')) : [],
        sender_contains: on('sender') ? parseStrList(val('sender')) : [],
        subject_contains: on('subject') ? parseStrList(val('subject')) : [],
        body_contains: on('body') ? parseStrList(val('body')) : [],
        sent_to: on('to') ? parseAddrList(val('to')) : [],
        has_attachments: $('#rlAtt', ov).checked,
        delete: $('#rlDel', ov).checked,
        move_to: $('#rlMove', ov).checked && !$('#rlDel', ov).checked ? $('#rlFolder', ov).value : '',
        mark_read: $('#rlRead', ov).checked,
        stop: $('#rlStop', ov).checked,
        enabled: $('#rlEnabled', ov).checked,
      };
      if ($('#rlMove', ov).checked && !nr.delete && !nr.move_to) return toast('Seleccione la carpeta de destino.', true);
      const run = $('#rlRun', ov).checked;
      const runIn = $('#rlRunFolder', ov).value;
      const srv = $('#rlRunSrv', ov).checked;
      if (run && !nr.delete && nr.move_to === runIn && !nr.mark_read) return toast('La carpeta de destino es la misma en la que se va a ejecutar la regla.', true);
      btn.disabled = true;
      try {
        await ruleCall('save_rule', { account: acc, rule: nr });
      } catch (e) { btn.disabled = false; return ruleErr(e); }
      saved = true;
      close(true);
      // Los correos desde los que se creó la regla: en el momento, sin esperar a recorrer la carpeta
      let applied = [];
      if (opts.applyTo?.length) {
        try { applied = await invoke('rule_apply_ids', { account: acc, rule: nr, ids: opts.applyTo }); } catch (e) { toast(String(e), true); }
        if (applied.length && S.cur?.acc === acc && (nr.delete || nr.move_to)) {
          const gone = new Set(applied);
          removeFromList(S.items.filter((x) => gone.has(x.id)));
        } else if (applied.length && nr.mark_read && S.cur?.acc === acc) {
          for (const x of S.items) if (applied.includes(x.id)) x.is_read = true;
          renderList();
        }
      }
      const what = nr.delete ? 'movido(s) a Elementos eliminados' : nr.move_to ? `movido(s) a «${folderOf(acc, nr.move_to)?.name || 'la carpeta'}»` : 'marcado(s) como leído(s)';
      toast(`${isNew ? `Regla «${nr.name}» creada.` : `Regla «${nr.name}» guardada.`}${applied.length ? ` ${applied.length} correo(s) ${what}.` : ''}`);
      // El resto de la carpeta, después (que se lea antes el aviso de lo ya movido)
      if (run) setTimeout(() => runRuleNow(acc, nr, runIn, srv), applied.length ? 2500 : 0);
    } },
    { label: 'Cancelar', value: false },
  ], 640).catch(() => {});
  // (el diálogo ya está en el DOM cuando se resuelve la promesa anterior; los manejadores se enlazan abajo)
  return saved;
}

/** Enlaza los controles del diálogo de regla (se llama justo después de abrirlo). */
function wireRuleDialog(ov) {
  $$('[data-val]', ov).forEach((i) => i.addEventListener('input', () => ($(`[data-on="${i.dataset.val}"]`, ov).checked = !!i.value.trim())));
  ['from', 'to'].forEach((k) => { const i = $(`[data-val="${k}"]`, ov); attachAutocomplete(i, i.parentNode); });
  $('#rlFolder', ov).addEventListener('change', (e) => { if (e.target.value) { $('#rlMove', ov).checked = true; $('#rlDel', ov).checked = false; } });
  $('#rlDel', ov).addEventListener('change', (e) => { if (e.target.checked) $('#rlMove', ov).checked = false; });
  $('#rlMove', ov).addEventListener('change', (e) => { if (e.target.checked) $('#rlDel', ov).checked = false; });
  // Carpeta de destino nueva sin salir de la regla: se crea (por defecto dentro de la elegida o de
  // la Bandeja de entrada) y queda seleccionada
  $('#rlNewFolder', ov).addEventListener('click', async (e) => {
    const acc = e.currentTarget.dataset.acc;
    const id = await newFolderDialog(acc, $('#rlFolder', ov).value || inboxOf(acc));
    if (!id) return;
    const run = $('#rlRunFolder', ov).value;
    $('#rlFolder', ov).innerHTML = folderSelectOptions(acc, id, { none: 'Seleccione una carpeta…' });
    $('#rlRunFolder', ov).innerHTML = folderSelectOptions(acc, run);
    $('#rlMove', ov).checked = true;
    $('#rlDel', ov).checked = false;
  });
  const sync = () => { $('#rlRunFolder', ov).disabled = $('#rlRunSrv', ov).disabled = !$('#rlRun', ov).checked; };
  $('#rlRun', ov).addEventListener('change', sync);
  sync();
}

// El diálogo se crea dentro de dialog(); se enlaza en cuanto aparece en el DOM.
new MutationObserver((muts) => {
  for (const m of muts) for (const n of m.addedNodes) {
    if (n.nodeType === 1 && n.classList.contains('overlay') && n.querySelector('#rlName')) wireRuleDialog(n);
  }
}).observe(document.body, { childList: true });

/** Botón derecho sobre un mensaje → «Crear regla…» con el remitente y el asunto ya puestos. */
function createRuleFromMessage(m, items = [m]) {
  const acc = S.cur.acc;
  const who = m.sender?.name || m.sender?.email || '';
  // Con varios seleccionados, todos sus remitentes (sin repetir)
  const from = [];
  for (const x of items) {
    const em = (x.sender?.email || '').toLowerCase();
    if (em && !from.some((f) => f.email.toLowerCase() === em)) from.push({ name: x.sender.name || '', email: x.sender.email });
  }
  const rule = {
    name: from.length > 1 ? `Correo de ${who} y ${from.length - 1} más` : who ? `Correo de ${who}` : 'Regla nueva',
    from,
    move_to: '',
  };
  return ruleDialog(acc, rule, { runFolder: m.folder_id || S.cur.folder, applyTo: items.map((x) => x.id) }).then((ok) => {
    if (ok && $('.rules-mgr')) loadRulesInto($('.rules-mgr'));
  });
}

// ================================================================== administrador de reglas
let RULES = { acc: null, list: [] };

async function loadRulesInto(box) {
  const host = $('.rl-list', box);
  host.innerHTML = `<div class="rl-empty">Cargando las reglas del servidor…</div>`;
  try {
    RULES.list = await ruleCall('list_rules', { account: RULES.acc });
  } catch (e) {
    host.innerHTML = `<div class="rl-empty err">${esc(String(e).includes('cancelado') ? 'No se han podido leer las reglas.' : String(e))}</div>`;
    return;
  }
  renderRules(box);
}

function renderRules(box) {
  const host = $('.rl-list', box);
  if (!RULES.list.length) {
    host.innerHTML = `<div class="rl-empty">${icon('rules')}<div class="big">No hay reglas</div>
      <div>Cree una con «Nueva regla» o haga clic con el botón derecho en un mensaje y elija «Crear regla…».</div></div>`;
    return;
  }
  host.innerHTML = RULES.list.map((r, i) => {
    const s = ruleSummary(RULES.acc, r);
    return `<div class="rl-row ${r.enabled ? '' : 'off'}" data-i="${i}">
      <input type="checkbox" class="rl-toggle" ${r.enabled ? 'checked' : ''} title="Activar o desactivar">
      <div class="rl-main"><div class="rl-name"><b>${esc(r.name || '(sin nombre)')}</b>${r.in_error ? ' <span class="td-badge ask">Con errores</span>' : ''}${r.editable ? '' : ' <span class="td-badge" title="Usa opciones que solo se pueden editar en Outlook">Solo en Outlook</span>'}</div>
        <span>${esc(s.cond)}</span><span class="rl-act">→ ${esc(s.act)}</span></div>
      <div class="rl-btns">
        <button class="ibtn" data-rl="up" title="Subir" ${i === 0 ? 'disabled' : ''}>${icon('arrowup')}</button>
        <button class="ibtn" data-rl="down" title="Bajar" ${i === RULES.list.length - 1 ? 'disabled' : ''}>${icon('arrowdown')}</button>
        <button class="btn" data-rl="run" ${r.editable ? '' : 'disabled'}>Ejecutar ahora</button>
        <button class="ibtn" data-rl="edit" title="Modificar">${icon('edit')}</button>
        <button class="ibtn" data-rl="del" title="Eliminar">${icon('trash')}</button>
      </div></div>`;
  }).join('');
}

async function onRulesClick(box, e) {
  const row = e.target.closest('.rl-row');
  const r = row && RULES.list[+row.dataset.i];
  const acc = RULES.acc;
  const btn = e.target.closest('[data-rl]');
  if (e.target.closest('.rl-toggle') && r) {
    const nr = { ...r, enabled: e.target.checked };
    try { await ruleCall('update_rule_state', { account: acc, rule: nr }); Object.assign(r, nr); renderRules(box); }
    catch (err) { e.target.checked = r.enabled; ruleErr(err); }
    return;
  }
  if (!btn) return;
  const a = btn.dataset.rl;
  if (a === 'new') {
    if (await ruleDialog(acc, {}, { run: false })) loadRulesInto(box);
  } else if (a === 'newfolder') {
    newFolderDialog(acc, inboxOf(acc));
  } else if (a === 'reload') {
    loadRulesInto(box);
  } else if (a === 'edit' && r) {
    if (await ruleDialog(acc, r, { run: false })) loadRulesInto(box);
  } else if (a === 'del' && r) {
    if (!(await confirmDialog('Eliminar regla', `¿Eliminar la regla «${r.name}»? Dejará de aplicarse en todos los programas de correo.`, 'Eliminar'))) return;
    try { await ruleCall('delete_rule', { account: acc, id: r.id }); toast('Regla eliminada.'); loadRulesInto(box); } catch (err) { ruleErr(err); }
  } else if ((a === 'up' || a === 'down') && r) {
    const i = +row.dataset.i, j = a === 'up' ? i - 1 : i + 1;
    const o = RULES.list[j];
    if (!o) return;
    // Se intercambian las posiciones (las prioridades se renumeran 1..n para evitar empates)
    const pi = j + 1, pj = i + 1;
    try {
      await ruleCall('update_rule_state', { account: acc, rule: { ...r, priority: pi } });
      await ruleCall('update_rule_state', { account: acc, rule: { ...o, priority: pj } });
      loadRulesInto(box);
    } catch (err) { ruleErr(err); loadRulesInto(box); }
  } else if (a === 'run' && r) {
    const res = await dialog(`Ejecutar «${r.name}»`, `
      <div class="field"><label>Carpeta</label><select id="rrFolder">${folderSelectOptions(acc, S.cur?.acc === acc ? S.cur.folder : inboxOf(acc))}</select></div>
      <label class="check"><input type="checkbox" id="rrSrv" checked> Incluir también el correo antiguo que solo está en el servidor</label>
      <p class="hint">${esc(ruleSummary(acc, r).cond)} → ${esc(ruleSummary(acc, r).act)}</p>`,
    [{ label: 'Ejecutar', primary: true, onClick: (close, b, ov) => close({ folder: $('#rrFolder', ov).value, srv: $('#rrSrv', ov).checked }) },
      { label: 'Cancelar', value: null }], 480);
    if (res) runRuleNow(acc, r, res.folder, res.srv);
  }
}

function showRules(acc) {
  RULES.acc = acc || S.cur?.acc || S.accounts[0]?.id;
  if (!RULES.acc) return toast('Agregue primero una cuenta.', true);
  const accs = S.accounts.length > 1
    ? `<select id="rlAcc">${S.accounts.map((a) => `<option value="${esc(a.id)}" ${a.id === RULES.acc ? 'selected' : ''}>${esc(a.label || a.email)}</option>`).join('')}</select>`
    : '';
  dialog('Reglas', `<div class="rules-mgr">
      <div class="rl-top"><button class="btn" data-rl="new">${icon('plus')} Nueva regla</button>
        <button class="btn" data-rl="newfolder">${icon('plus')} Nueva carpeta…</button>
        <button class="btn" data-rl="reload">${icon('sync')} Actualizar</button><span class="spacer"></span>${accs}</div>
      <div class="rl-list"></div>
      <p class="hint">Las reglas se guardan en el servidor de Exchange: se aplican al correo que llega aunque Globex MailC esté cerrado,
        en el orden de la lista, y son las mismas que en Outlook y Outlook en la Web.</p></div>`,
  [{ label: 'Cerrar', primary: true }], 820);
  const box = $$('.overlay').pop();
  box.addEventListener('click', (e) => onRulesClick(box, e));
  $('#rlAcc', box)?.addEventListener('change', (e) => { RULES.acc = e.target.value; loadRulesInto(box); });
  loadRulesInto(box);
}
