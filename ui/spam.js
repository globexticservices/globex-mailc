// Puntuación de spam a partir de la cabecera (Ver cabecera) y remitentes no deseados.
//
// La puntuación (0–10) combina lo que ya decidió el servidor (SCL y BCL de Exchange / Microsoft 365,
// X-Spam-* de SpamAssassin y similares) con comprobaciones propias: autenticación SPF/DKIM/DMARC,
// dominios que no coinciden, nombre que imita otra dirección, palabras típicas de fraude…
// Es orientativa: la decisión final es del usuario.

/** Llamada a un comando de reglas con las confirmaciones del servidor (en ventanas sin rules.js, sin ellas). */
const blockedCall = (cmd, args) => (typeof ruleCall === 'function' ? ruleCall(cmd, args) : invoke(cmd, { force: false, ...args }));

/** «Ana <ana@acme.com>» → «ana@acme.com». */
const addrOf = (v) => ((v || '').match(/<([^>]+)>/)?.[1] || (v || '').match(/[^\s<>"']+@[^\s<>"']+/)?.[0] || '').trim().toLowerCase();
const domOf = (a) => (a.split('@')[1] || '').replace(/[>\s]/g, '').toLowerCase();
/** Dominio base («mail.news.acme.com» → «acme.com»; tiene en cuenta .co.uk, .com.es…). */
function baseDomain(d) {
  const p = (d || '').split('.').filter(Boolean);
  if (p.length <= 2) return p.join('.');
  const two = p.slice(-2).join('.');
  return /^(co|com|org|net|gob|edu|ac)\.[a-z]{2}$/.test(two) ? p.slice(-3).join('.') : two;
}

const SPAM_WORDS = /\b(ganador|has ganado|premio|loter[ií]a|herencia|bitcoin|cripto|urgente|verifi(ca|que) su cuenta|cuenta (suspendida|bloqueada)|contraseña caduca|confirme sus datos|factura pendiente de pago|winner|lottery|verify your account|account (suspended|locked)|password expires|wire transfer|viagra|casino)\b/i;

/**
 * Puntuación de spam de una cabecera ya separada en [nombre, valor]. uth: SPF/DKIM/DMARC ya
 * combinados (authMerge); si falta, solo lo que diga la cabecera.
 * Devuelve { score 0–10, level: 'ok' | 'warn' | 'spam', label, reasons: [{ pts, text }] }.
 */
function spamScore(list, auth = null) {
  const get = (n) => list.filter(([k]) => k.toLowerCase() === n).map(([, v]) => v);
  const first = (n) => get(n)[0] || '';
  const reasons = [];
  const add = (pts, text) => reasons.push({ pts, text });
  let serverSaid = false;

  // --- Lo que ya decidió el servidor
  const fop = get('x-forefront-antispam-report').join(';') + ';' + get('x-microsoft-antispam').join(';');
  const sclRaw = first('x-ms-exchange-organization-scl') || (fop.match(/\bSCL:(-?\d+)/i) || [])[1];
  const scl = sclRaw === undefined || sclRaw === '' ? null : parseInt(sclRaw, 10);
  if (scl !== null && !isNaN(scl)) {
    serverSaid = true;
    if (scl >= 7) add(6, `Exchange lo clasifica como spam con alta confianza (SCL ${scl}).`);
    else if (scl >= 5) add(5, `Exchange lo clasifica como spam (SCL ${scl}).`);
    else if (scl >= 1) add(1, `Exchange le da una nota de spam baja (SCL ${scl}).`);
    else if (scl === -1) add(-3, 'Exchange lo trata como correo de confianza o interno (SCL -1).');
    else add(-1, 'Exchange no lo considera spam (SCL 0).');
  }
  const bcl = parseInt((fop.match(/\bBCL:(\d+)/i) || [])[1] ?? '', 10);
  if (!isNaN(bcl)) {
    if (bcl >= 7) add(2, `Correo masivo con muchas quejas (BCL ${bcl}).`);
    else if (bcl >= 4) add(1, `Correo masivo, tipo boletín o publicidad (BCL ${bcl}).`);
  }
  if (/\bSFV:SPM\b/i.test(fop)) add(2, 'El filtro de Microsoft lo marcó como spam (SFV:SPM).');
  if (/\bSFV:(SKS|SKB)\b/i.test(fop)) add(2, 'Microsoft lo marcó como spam por una regla o lista de bloqueo.');
  if (/\bCAT:(PHSH|HPHISH|SPOOF|HSPM)\b/i.test(fop)) add(4, `Microsoft lo detectó como ${/(PHSH|HPHISH)/i.test(fop) ? 'suplantación (phishing)' : /SPOOF/i.test(fop) ? 'suplantación de remitente' : 'spam'}.`);
  const sFlag = first('x-spam-flag');
  if (/^yes/i.test(sFlag)) { serverSaid = true; add(5, 'El filtro antispam del servidor lo marcó como spam (X-Spam-Flag).'); }
  const sScore = parseFloat((first('x-spam-score') || (first('x-spam-status').match(/score=(-?[\d.]+)/i) || [])[1] || ''));
  if (!isNaN(sScore)) {
    serverSaid = true;
    if (sScore >= 5) add(4, `Puntuación de SpamAssassin alta (${sScore}).`);
    else if (sScore >= 2) add(1, `Puntuación de SpamAssassin moderada (${sScore}).`);
  }
  if (/internal/i.test(first('x-ms-exchange-organization-authas'))) add(-3, 'Enviado desde dentro de la organización.');

  // --- ESET Mail Security (en el servidor Exchange)
  const esetAs = first('x-eset-as'), esetAntispam = first('x-eset-antispam').trim(), esetResult = first('x-esetresult');
  const esetR = (esetAs.match(/(?:^|;)\s*R=([^;]+)/i) || [])[1]?.trim() || '';
  if (esetResult && !/^clean\b/i.test(esetResult.trim())) { serverSaid = true; add(6, `ESET detectó una amenaza en el mensaje (${esetResult.trim()}).`); }
  if ((esetAntispam && !/^ok$/i.test(esetAntispam)) || (esetR && !/^ok$/i.test(esetR))) { serverSaid = true; add(5, `ESET Mail Security lo marcó como spam (${esetAntispam || 'R=' + esetR}).`); }
  else if (/^ok$/i.test(esetAntispam) || /^ok$/i.test(esetR)) { serverSaid = true; add(-1, 'ESET Mail Security no lo considera spam.'); }

  // --- Autenticación del remitente: lo mismo que las tarjetas SPF / DKIM / DMARC de «Ver cabecera»
  const a = auth || authCheck(list);
  const spf = a.spf.res, dkim = a.dkim.res, dmarc = a.dmarc.res;
  const by = (k) => (a[k].from === 'local' ? ' (comprobado por Globex MailC)' : '');
  if (dmarc === 'fail') add(3, `Falla DMARC: el dominio del remitente no respalda este envío${by('dmarc')}.`);
  if (spf === 'fail' || spf === 'hardfail') add(2, `Falla SPF: el servidor que lo entregó no está autorizado por el dominio${by('spf')}.`);
  else if (spf === 'softfail') add(1, `SPF dudoso (softfail)${by('spf')}.`);
  if (dkim === 'fail') add(2, `Falla DKIM: la firma del mensaje no es válida${by('dkim')}.`);
  if (spf === 'pass' && dkim === 'pass' && (dmarc === 'pass' || dmarc === 'bestguesspass')) add(-2, 'SPF, DKIM y DMARC correctos.');
  else if (spf === 'pass' && dmarc === 'pass') add(-1, 'SPF y DMARC correctos.');
  else if (spf === 'pass' && dkim === 'pass' && dmarc === 'none') add(-1, 'SPF y DKIM correctos (el dominio no publica DMARC).');
  const internal = /internal/i.test(first('x-ms-exchange-organization-authas'));
  if (!internal && spf === 'none' && dkim === 'none') add(1, 'Ni SPF ni firma DKIM: no hay forma de saber si el remitente es quien dice.');
  else if (!spf && !dkim && !dmarc) add(0, 'Sin datos de autenticación.');

  // --- Remitente
  const fromRaw = first('from');
  const from = addrOf(fromRaw);
  const fromDom = baseDomain(domOf(from));
  const display = fromRaw.replace(/<[^>]*>/, '').replace(/"/g, '').trim();
  const shown = (display.match(/[^\s@]+@[^\s@]+\.[a-z]{2,}/i) || [])[0]?.toLowerCase();
  if (shown && shown !== from) add(3, `El nombre del remitente muestra otra dirección (${shown}) distinta de la real (${from}).`);
  const reply = addrOf(first('reply-to'));
  if (reply && fromDom && baseDomain(domOf(reply)) !== fromDom) add(2, `Las respuestas irían a otro dominio (${domOf(reply)}).`);
  const ret = addrOf(first('return-path'));
  if (ret && fromDom && baseDomain(domOf(ret)) !== fromDom) add(1, `El remitente técnico (Return-Path) es de otro dominio (${domOf(ret)}); habitual en envíos masivos.`);
  if (!first('message-id')) add(1, 'No tiene identificador de mensaje (Message-ID).');
  if (!first('date')) add(1, 'No tiene fecha de envío.');

  // --- Contenido de la cabecera
  const subj = first('subject');
  if (SPAM_WORDS.test(subj)) add(2, 'El asunto contiene expresiones típicas de fraude o spam.');
  const letters = subj.replace(/[^a-záéíóúñü]/gi, '');
  if (letters.length >= 12 && letters === letters.toUpperCase()) add(1, 'El asunto está todo en mayúsculas.');
  if (/[!$€]{3,}/.test(subj)) add(1, 'El asunto tiene muchos signos de exclamación o símbolos de dinero.');
  if (first('list-unsubscribe') && !serverSaid) add(1, 'Es un envío masivo (boletín o publicidad con enlace para darse de baja).');

  const raw = reasons.reduce((s, r) => s + r.pts, 0);
  const score = Math.max(0, Math.min(10, Math.round(raw)));
  const level = score >= 6 ? 'spam' : score >= 3 ? 'warn' : 'ok';
  const label = { spam: 'Probable spam', warn: 'Sospechoso', ok: 'Probablemente legítimo' }[level];
  return { score, level, label, reasons: reasons.filter((r) => r.pts !== 0 || r.text.startsWith('Sin')), from, fromDomain: domOf(from) };
}

/** Nota, etiqueta, recomendación y motivos (la parte que cambia al terminar la comprobación SPF/DKIM/DMARC). */
function spamHeadHtml(sp) {
  const rec = sp.level === 'spam' ? 'Recomendación: moverlo a Correo no deseado y agregar el remitente a remitentes no deseados.'
    : sp.level === 'warn' ? 'Recomendación: revíselo con cuidado antes de abrir enlaces o adjuntos.'
      : 'No parece spam.';
  const reasons = sp.reasons.sort((a, b) => b.pts - a.pts).map((r) => `<li class="${r.pts > 0 ? 'bad' : r.pts < 0 ? 'good' : ''}"><span>${r.pts > 0 ? '+' : ''}${r.pts}</span>${esc(r.text)}</li>`).join('');
  return `<div class="sp-top"><div class="sp-score"><b>${sp.score}</b><small>/10</small></div>
      <div><div class="sp-label">${esc(sp.label)}</div><div class="sp-rec">${esc(rec)}</div></div></div>
    ${reasons ? `<ul class="sp-reasons">${reasons}</ul>` : ''}`;
}

/** Actualiza la puntuación del panel ya abierto; la acción propuesta solo si el usuario no la ha tocado. */
function spamPanelUpdate(ov, sp) {
  const box = $('.sp-box', ov);
  if (!box) return;
  box.className = `sp-box sp-${sp.level}`;
  $('.sp-head', box).innerHTML = spamHeadHtml(sp);
  if (ov._spTouched) return;
  const r = $(`input[name=spAct][value=${sp.level === 'spam' ? 'junk' : 'none'}]`, box);
  if (r) r.checked = true;
  const b = $('#spBlock', box);
  if (b) b.checked = sp.level === 'spam';
}

/** Bloque «Puntuación de spam» con la recomendación y las acciones, para la ventana de cabecera. */
function spamPanelHtml(sp) {
  const rec = sp.level === 'spam' ? 'Recomendación: moverlo a Correo no deseado y agregar el remitente a remitentes no deseados.'
    : sp.level === 'warn' ? 'Recomendación: revíselo con cuidado antes de abrir enlaces o adjuntos.'
      : 'No parece spam.';
  const reasons = sp.reasons.sort((a, b) => b.pts - a.pts).map((r) => `<li class="${r.pts > 0 ? 'bad' : r.pts < 0 ? 'good' : ''}"><span>${r.pts > 0 ? '+' : ''}${r.pts}</span>${esc(r.text)}</li>`).join('');
  const canBlock = !!sp.from;
  return `<div class="sp-box sp-${sp.level}">
    <div class="sp-head">${spamHeadHtml(sp)}</div>
    <div class="sp-actions">
      <div class="sp-sub">¿Qué quiere hacer con este correo?</div>
      <label class="st-check"><input type="radio" name="spAct" value="none" ${sp.level !== 'spam' ? 'checked' : ''}><span>Dejarlo donde está</span></label>
      <label class="st-check"><input type="radio" name="spAct" value="junk" ${sp.level === 'spam' ? 'checked' : ''}><span>Moverlo a Correo no deseado</span></label>
      <label class="st-check"><input type="radio" name="spAct" value="delete"><span>Eliminarlo (a Elementos eliminados)</span></label>
      ${canBlock ? `<label class="st-check"><input type="checkbox" id="spBlock" ${sp.level === 'spam' ? 'checked' : ''}><span>Agregar a remitentes no deseados:
        <select id="spBlockWhat"><option value="${esc(sp.from)}">esta dirección (${esc(sp.from)})</option>${sp.fromDomain ? `<option value="@${esc(sp.fromDomain)}">todo el dominio (@${esc(sp.fromDomain)})</option>` : ''}</select></span></label>
      <div class="hint sp-note">Lo que llegue de ahí irá directamente a Correo no deseado (regla del servidor: funciona aunque la aplicación esté cerrada). También se mueve lo que ya hay en la Bandeja de entrada, incluido este correo.</div>` : ''}
    </div></div>`;
}

/**
 * Aplica lo elegido en el panel. ctx: { account, id, folder, onDone(kind) }.
 * Devuelve true si se hizo algo.
 */
async function applySpamChoice(ov, ctx) {
  const act = $('input[name=spAct]:checked', ov)?.value || 'none';
  const block = $('#spBlock', ov)?.checked;
  const entry = $('#spBlockWhat', ov)?.value;
  if (act === 'none' && !block) { toast('No ha elegido ninguna acción.'); return false; }
  let did = false;
  try {
    // Eliminar primero: al bloquear, la regla mueve los mensajes y cambiaría su identificador
    // Este correo, en el momento; la regla y el resto de la Bandeja de entrada, después
    if (act === 'delete') await invoke('delete_messages', { account: ctx.account, ids: [ctx.id], folder: ctx.folder, hard: false });
    if (act === 'junk') await invoke('junk_messages', { account: ctx.account, ids: [ctx.id] });
    did = act !== 'none';
    if (block) {
      toast(`${act === 'junk' ? 'Movido a Correo no deseado. ' : act === 'delete' ? 'Movido a Elementos eliminados. ' : ''}Agregando ${entry} a remitentes no deseados…`);
      ctx.onDone?.(act === 'none' ? 'block' : act);
      ctx.onDone = null;
      const r = await blockedCall('blocked_add', { account: ctx.account, entries: [entry], ids: [] });
      toast(`${entry} agregado a remitentes no deseados.${r.moved ? ` ${r.moved} correo(s) más de la Bandeja de entrada movidos a Correo no deseado.` : ''}`);
    } else if (act === 'junk') {
      toast('Movido a Correo no deseado.');
    } else if (act === 'delete') {
      toast('Movido a Elementos eliminados.');
    }
  } catch (e) {
    if (String(e).includes('cancelado')) return did;
    toast(String(e), true);
    return did;
  }
  ctx.onDone?.(act === 'none' ? 'block' : act);
  return true;
}

// ===================================================================== Configuración
function stBlocked(body) {
  const accs = S.accounts;
  let acc = (S.cur?.acc && accs.some((a) => a.id === S.cur.acc)) ? S.cur.acc : accs[0]?.id;
  body.innerHTML = `<div class="st-head"><h3>Remitentes no deseados</h3></div>
    <p class="hint" style="margin-top:0">El correo de estas direcciones o dominios va directamente a <b>Correo no deseado</b>. Se guarda como una regla del servidor
      («${esc('Remitentes no deseados')}»), así que funciona aunque la aplicación esté cerrada y también en Outlook y en el móvil. Cada buzón tiene su propia lista.</p>
    ${accs.length > 1 ? stRow('Buzón', `<select id="blAcc" class="st-input">${accs.map((a) => `<option value="${esc(a.id)}" ${a.id === acc ? 'selected' : ''}>${esc(a.label || a.email)}</option>`).join('')}</select>`) : ''}
    <div class="st-safe-head"><b>Remitentes y dominios no deseados</b><span class="st-safe-n"></span></div>
    <div class="st-safe-add">
      <input type="text" id="blNew" placeholder="spam@ejemplo.com o @ejemplo.com (todo el dominio)" autocomplete="off">
      <button class="btn primary" id="blAdd">Agregar</button>
    </div>
    <div class="st-safe-tools"><div class="pd-search">${icon('search')}<input type="text" id="blFilter" placeholder="Buscar en la lista"></div>
      <button class="btn sm" id="blReload">${icon('sync')} Actualizar</button></div>
    <div class="st-safe-list" id="blList"><div class="mb-note">Cargando…</div></div>
    <p class="hint">También puede agregarlos desde un mensaje: botón derecho → «Ver cabecera» (con la puntuación de spam) o «Agregar a remitentes no deseados».
      Al agregar uno, lo que ya hay suyo en la Bandeja de entrada se mueve a Correo no deseado.</p>`;
  let entries = [];
  const list = $('#blList', body);
  const draw = () => {
    const f = $('#blFilter', body).value.trim().toLowerCase();
    const shown = entries.filter((x) => !f || x.includes(f));
    $('.st-safe-n', body).textContent = entries.length ? `${entries.length} ${entries.length === 1 ? 'entrada' : 'entradas'}` : '';
    list.innerHTML = shown.length
      ? shown.map((x) => `<div class="st-safe-row">${icon(x.startsWith('@') ? 'globe' : 'account')}<span>${esc(x)}</span>
          <small>${x.startsWith('@') ? 'Todo el dominio' : 'Remitente'}</small><button class="btn sm" data-bldel="${esc(x)}">Quitar</button></div>`).join('')
      : `<div class="mb-note">${entries.length ? 'Ninguna entrada coincide con la búsqueda.' : 'La lista está vacía.'}</div>`;
  };
  const load = async () => {
    list.innerHTML = '<div class="mb-note">Cargando…</div>';
    try {
      const r = await invoke('blocked_list', { account: acc });
      entries = r.entries;
      draw();
      if (r.not_editable) list.insertAdjacentHTML('afterbegin', `<div class="mb-note">${icon('warning')} La regla del servidor tiene opciones que esta aplicación no sabe modificar: edítela en Outlook.</div>`);
    } catch (e) {
      entries = [];
      list.innerHTML = `<div class="mb-note">${esc(String(e).includes('NEED_CONSENT') ? 'Hace falta conceder el permiso de reglas: abra «Reglas» en la pestaña Inicio.' : `No se pudo leer la lista del servidor: ${e}`)}</div>`;
    }
  };
  const busy = (on) => { $('#blAdd', body).disabled = on; $('#blNew', body).disabled = on; };
  const add = async () => {
    const parts = $('#blNew', body).value.split(/[;,\s]+/).filter(Boolean);
    if (!parts.length) return;
    busy(true);
    try {
      const r = await blockedCall('blocked_add', { account: acc, entries: parts, ids: [] });
      $('#blNew', body).value = '';
      toast(`${r.added.length ? `Agregado: ${r.added.join(', ')}.` : 'Ya estaba en la lista.'}${r.moved ? ` ${r.moved} correo(s) movidos a Correo no deseado.` : ''}`);
      if (typeof loadList === 'function' && S.cur?.acc === acc) loadList(false, true);
      await load();
    } catch (e) { if (!String(e).includes('cancelado')) toast(String(e), true); }
    busy(false);
  };
  $('#blAdd', body).addEventListener('click', add);
  $('#blNew', body).addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); add(); } });
  $('#blFilter', body).addEventListener('input', draw);
  $('#blReload', body).addEventListener('click', load);
  $('#blAcc', body)?.addEventListener('change', (e) => { acc = e.target.value; load(); });
  list.addEventListener('click', async (e) => {
    const b = e.target.closest('[data-bldel]');
    if (!b) return;
    b.disabled = true;
    try {
      await blockedCall('blocked_remove', { account: acc, entry: b.dataset.bldel });
      toast(`${b.dataset.bldel} ya no es un remitente no deseado.`);
      await load();
    } catch (err) { b.disabled = false; if (!String(err).includes('cancelado')) toast(String(err), true); }
  });
  if (acc) load(); else list.innerHTML = '<div class="mb-note">No hay cuentas.</div>';
}

/** Desde la lista de mensajes: agrega los remitentes a no deseados y mueve sus correos. */
async function blockSenders(items) {
  const emails = [...new Set(items.map((m) => (m.sender?.email || '').toLowerCase()).filter((e) => e.includes('@')))];
  if (!emails.length) return toast('Los mensajes seleccionados no tienen remitente.', true);
  const ok = await confirmDialog('Remitentes no deseados',
    `¿Agregar ${emails.length === 1 ? emails[0] : `${emails.length} remitentes`} a remitentes no deseados? Su correo irá directamente a Correo no deseado, y el que ya hay en la Bandeja de entrada se moverá allí.`, 'Agregar');
  if (!ok) return;
  const acc = S.cur.acc;
  // Los correos seleccionados van a Correo no deseado en el momento; la regla del servidor y el
  // repaso del resto de la Bandeja de entrada se hacen después
  const inJunk = folderOf(acc, S.cur.folder)?.kind === 'junk';
  if (!inJunk) {
    try {
      await invoke('junk_messages', { account: acc, ids: items.map((m) => m.id) });
      removeFromList(items);
      toast(`${items.length === 1 ? 'Correo movido' : `${items.length} correos movidos`} a Correo no deseado. Agregando a remitentes no deseados…`);
    } catch (e) { return toast(String(e), true); }
  }
  try {
    const r = await blockedCall('blocked_add', { account: acc, entries: emails, ids: [] });
    toast(`Agregado a remitentes no deseados: ${emails.join(', ')}.${r.moved ? ` Otros ${r.moved} correo(s) suyos movidos a Correo no deseado.` : ''}`);
    if (S.cur?.acc === acc) setTimeout(() => loadList(false, true), 1500);
  } catch (e) { if (!String(e).includes('cancelado')) toast(String(e), true); }
}
