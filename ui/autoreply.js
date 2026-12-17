// Respuestas automáticas propuestas: Claude analiza los correos nuevos de clientes y propone una
// respuesta solo cuando es sencilla. Las propuestas se revisan en un panel: Enviar, editar o descartar.
// Nada se envía sin validación.

const AR_DEFAULT = { enabled: false, since: 0, business: '', tone: 'usted', externalOnly: true, accounts: [] };
const AR = { count: 0, timer: 0, lastError: '', notified: 0 };

function arSettings() {
  try { return { ...AR_DEFAULT, ...JSON.parse(localStorage.getItem('autoReply') || '{}') }; } catch { return { ...AR_DEFAULT }; }
}
function saveArSettings(patch) {
  const s = { ...arSettings(), ...patch };
  // Al activarlo, se analiza el correo que llegue desde ese momento (no todo el histórico)
  if (patch.enabled && !s.since) s.since = Math.floor(Date.now() / 1000) - 3600;
  localStorage.setItem('autoReply', JSON.stringify(s));
  return s;
}

/** Cuentas vigiladas: las elegidas o, si no se eligió ninguna, todas. */
function arAccounts() {
  const s = arSettings();
  const ids = S.accounts.map((a) => a.id);
  return s.accounts.length ? ids.filter((id) => s.accounts.includes(id)) : ids;
}

function arConfig() {
  const s = arSettings();
  const own = [...new Set(S.accounts.map((a) => domainOf(a.email || '')).filter(Boolean))];
  return { since: s.since, business: s.business, tone: s.tone, external_only: s.externalOnly, own_domains: own, replies: !!s.enabled, schedule: !!schSettings().enabled };
}

/** Respuestas propuestas o Autoagendar activados. */
const arActive = () => arSettings().enabled || schSettings().enabled;

/** Analiza el correo nuevo (con una pausa, para agrupar avisos seguidos). */
function arSchedule(delay = 4000) {
  if (!arActive()) return;
  clearTimeout(AR.timer);
  AR.timer = setTimeout(arScanAll, delay);
}

async function arScanAll() {
  if (!arActive() || !(await invoke('autoreply_key_status').catch(() => false))) return;
  let proposed = 0;
  const errors = new Set();
  for (const account of arAccounts()) {
    const acc = S.accounts.find((a) => a.id === account);
    if (!acc || acc.status !== 'connected') continue;
    try {
      const r = await invoke('autoreply_scan', { account, cfg: arConfig() });
      proposed += r.proposed;
      r.errors.forEach((e) => errors.add(e));
    } catch (e) { errors.add(String(e)); }
  }
  const err = [...errors].join(' ');
  if (err && err !== AR.lastError) toast(`Respuestas automáticas: ${err}`, true);
  AR.lastError = err;
  await arRefreshCount();
  if (proposed && prefs.notifyMail !== false) {
    invoke('show_notification', { title: 'Respuestas propuestas', body: `${proposed === 1 ? 'Hay 1 respuesta nueva' : `Hay ${proposed} respuestas nuevas`} para validar.`, data: { kind: 'autoreply' } }).catch(() => {});
  }
}

async function arRefreshCount() {
  const list = await invoke('autoreply_list', { sched: schConfig() }).catch(() => []);
  AR.count = list.length;
  const b = $('[data-cmd="autoreply"]');
  if (b) {
    b.querySelector('.rb-count')?.remove();
    if (AR.count) b.insertAdjacentHTML('beforeend', `<span class="rb-count">${AR.count}</span>`);
    b.classList.remove('hidden');
  }
  return list;
}

function arReplyHtml(text, account) {
  const paras = text.trim().split(/\n{2,}/).map((p) => `<p>${esc(p).replace(/\n/g, '<br>')}</p>`).join('');
  const sig = localStorage.getItem('sig:' + account);
  return `<div style="font-family:Calibri,Arial,sans-serif;font-size:11pt">${paras}${sig ? `<p>${esc(sig).replace(/\n/g, '<br>')}</p>` : ''}</div>`;
}

const AR_CATEGORY = { acuse: 'Acuse de recibo', agradecimiento: 'Agradecimiento', informacion: 'Información', confirmacion: 'Confirmación', agendar: 'Autoagendar' };

/** Lista de fechas tal como va en el texto (igual que la pone el programa). */
const arSlotList = (slots) => slots.length ? slots.map((s) => `• ${s.label}`).join('\n')
  : '(No hay fechas libres en el horario de Autoagendar: escríbalas usted o amplíe el horario en Configuración.)';

function arSlotsHtml(x) {
  const n = schSettings().count;
  if (!x.slots.length) return `<div class="ar-why warn">${icon('calendar')} No hay fechas libres en su calendario dentro del horario de Autoagendar (${esc(schSummary())}).</div>`;
  return `<div class="ar-slots"><div class="ar-lbl">${icon('calendar')} Fechas libres de su calendario que se proponen (marque o desmarque):</div>
    ${x.slots.map((s, i) => `<label class="st-check sch-slot"><input type="checkbox" data-arslot="${i}" ${i < n ? 'checked' : ''}><span>${esc(s.label)}</span></label>`).join('')}</div>`;
}

/** Panel de validación. */
async function showAutoReplies() {
  // Autoagendar: calendario al día antes de proponer fechas (si se actualizó hace más de 5 minutos)
  if (schSettings().enabled) invoke('sync_pim', { account: null, kind: 'calendar', maxAge: 300 }).catch(() => {});
  let list = await arRefreshCount();
  if (!list.length) {
    toast(arActive() ? 'No hay respuestas propuestas pendientes de validar.' : 'Active las respuestas automáticas o Autoagendar en Configuración.');
    if (!arActive()) showSettings('autoreply');
    return;
  }
  let cur = 0;
  const p = dialog('Respuestas propuestas', `<div class="ar-wrap"><div class="ar-list"></div><div class="ar-detail"></div></div>`,
    [{ label: 'Cerrar', value: null }], 1100);
  const ov = $$('.overlay').pop();
  const listEl = $('.ar-list', ov);
  const det = $('.ar-detail', ov);
  const drawList = () => {
    listEl.innerHTML = list.map((x, i) => `<div class="ar-item ${i === cur ? 'sel' : ''}" data-ari="${i}">
      <b>${esc(x.sender_name || x.sender_email)}</b><span>${esc(x.subject || '(sin asunto)')}</span>
      <small>${esc(AR_CATEGORY[x.category] || 'Respuesta')} · ${esc(shortDate(x.received))}${multiAcc() ? ` · ${esc(accLabel(x.account))}` : ''}</small></div>`).join('');
  };
  const drawDetail = () => {
    const x = list[cur];
    if (!x) { det.innerHTML = '<div class="mb-note">No quedan propuestas por validar.</div>'; return; }
    det.innerHTML = `
      <div class="ar-orig"><div class="ar-h">${icon('mail')} <b>${esc(x.sender_name || '')}</b> &lt;${esc(x.sender_email)}&gt; · ${esc(longDate(x.received))}</div>
        <div class="ar-subj">${esc(x.subject || '(sin asunto)')}</div><pre class="ar-text">${esc(x.original.trim())}</pre></div>
      <div class="ar-why">${icon('help')} ${esc(x.reason)}</div>
      ${x.category === 'agendar' ? arSlotsHtml(x) : ''}
      <label class="ar-lbl">Respuesta propuesta (puede editarla antes de enviar)</label>
      <textarea class="ar-reply" spellcheck="true">${esc(x.reply)}</textarea>
      ${localStorage.getItem('sig:' + x.account) ? '<div class="hint">Se añadirá la firma de la cuenta. El mensaje original se incluye debajo, como en cualquier respuesta.</div>' : '<div class="hint">El mensaje original se incluye debajo, como en cualquier respuesta. La cuenta no tiene firma (Configuración → Cuentas).</div>'}
      <div class="ar-actions">
        <button class="btn primary" data-ara="send">${icon('send')} Enviar</button>
        <button class="btn" data-ara="discard">Descartar</button>
        <span class="spacer"></span>
        <button class="btn" data-ara="open">Abrir el correo</button>
      </div>`;
    $('.ar-reply', det).focus();
  };
  // Autoagendar: al marcar o desmarcar fechas, la lista del texto cambia (lo demás que se haya
  // editado se respeta)
  det.addEventListener('change', (e) => {
    if (!e.target.closest('[data-arslot]')) return;
    const x = list[cur];
    const ta = $('.ar-reply', det);
    const pick = $$('[data-arslot]', det).filter((c) => c.checked).map((c) => x.slots[+c.dataset.arslot]);
    const prev = x._list ?? arSlotList(x.slots.slice(0, schSettings().count));
    const now = arSlotList(pick);
    ta.value = ta.value.includes(prev) ? ta.value.replace(prev, now) : x.template.replace('[HUECOS]', now);
    x._list = now;
  });
  const next = () => { list.splice(cur, 1); cur = Math.min(cur, list.length - 1); drawList(); drawDetail(); arRefreshCount(); };
  listEl.addEventListener('click', (e) => { const it = e.target.closest('[data-ari]'); if (it) { cur = +it.dataset.ari; drawList(); drawDetail(); } });
  det.addEventListener('click', async (e) => {
    const b = e.target.closest('[data-ara]');
    if (!b) return;
    const x = list[cur];
    if (b.dataset.ara === 'discard') {
      await invoke('autoreply_set_status', { account: x.account, id: x.id, status: 'discarded' }).catch((err) => toast(String(err), true));
      return next();
    }
    if (b.dataset.ara === 'open') {
      ov._close(null);
      return openWindowFor(x.account, x.id, x.subject);
    }
    const text = $('.ar-reply', det).value.trim();
    if (!text) return toast('La respuesta está vacía.', true);
    b.disabled = true;
    const subject = /^(re|rv)\s*:/i.test(x.subject || '') ? x.subject : `RE: ${x.subject || ''}`;
    const message = { subject, body_html: arReplyHtml(text, x.account), to: [x.sender_email], cc: [], bcc: [], attachments: [], importance: 'normal', mode: 'reply', reference_id: x.id };
    try {
      await invoke('send_message', { account: x.account, message });
      await invoke('autoreply_set_status', { account: x.account, id: x.id, status: 'sent' }).catch(() => {});
      toast(`Respuesta enviada a ${x.sender_email}.`);
      next();
    } catch (err) {
      b.disabled = false;
      toast(`No se pudo enviar: ${err}`, true);
    }
  });
  drawList();
  drawDetail();
  await p;
  arRefreshCount();
}

/** Abre un mensaje concreto en su propia ventana. */
function openWindowFor(account, id, subject) {
  invoke('open_message_window', { account, message: id, subject: subject || '' }).catch((e) => toast(String(e), true));
}

function setupAutoReply() {
  // Tras cada sincronización con cambios (si no hay correo nuevo sin analizar no se llama a la API)
  listen('messages-changed', () => arSchedule());
  listen('autoreply-changed', () => arRefreshCount());
  setInterval(() => arSchedule(0), 10 * 60 * 1000);
  setTimeout(() => { arRefreshCount(); arSchedule(0); }, 8000);
}

// ===================================================================== Configuración
function stAutoReply(body) {
  const s = arSettings();
  body.innerHTML = `<div class="st-head"><h3>Respuestas automáticas a clientes</h3></div>
    <p class="hint" style="margin-top:0">Claude (IA de Anthropic) lee los correos nuevos de clientes y, solo cuando la respuesta es sencilla y segura
      (acuse de recibo, agradecimiento, datos que figuran abajo…), redacta una propuesta. Usted la valida en <b>Inicio → Respuestas propuestas</b>:
      la envía tal cual, la corrige o la descarta. <b>Nada se envía sin su validación.</b></p>
    <div class="st-group">${stCheck('enabled', s.enabled, 'Proponer respuestas a los correos nuevos', 'Se analizan los correos que lleguen a la Bandeja de entrada a partir de ahora (no los antiguos).')}</div>
    ${stRow('Clave de la API de Anthropic', `<div class="ar-key"><input type="password" id="arKey" class="st-input" style="width:300px" placeholder="sk-ant-…" autocomplete="off"><button class="btn" id="arKeySave">Guardar</button><button class="btn" id="arTest">Probar</button></div><div class="hint" id="arKeyState"></div>`,
      'Se obtiene en console.anthropic.com (API Keys). Se guarda cifrada en este equipo. Coste orientativo: unos 2 céntimos por correo analizado.')}
    ${stRow('Trato', stSeg('tone', s.tone, [['usted', 'De usted'], ['tu', 'De tú']]))}
    <div class="st-group">${stCheck('externalOnly', s.externalOnly, 'Solo correos de fuera de la organización', 'No se analizan los de su mismo dominio ni los automáticos (no-reply, notificaciones…).')}</div>
    <div class="field"><label>Información de la empresa para responder</label>
      <textarea id="arBusiness" rows="8" placeholder="Horario de atención: de lunes a viernes, de 8:00 a 15:00.&#10;Dirección: …&#10;Teléfono de soporte: …&#10;Plazo habitual de respuesta a presupuestos: 48 horas.&#10;Documentación: enviarla a … en PDF.">${esc(s.business)}</textarea>
      <div class="hint">Solo se responde con lo que pone aquí o en el propio correo; el resto se deja para usted. La firma es la de cada cuenta (Configuración → Cuentas).</div></div>
    <div class="field"><label>Cuentas y buzones vigilados</label><div class="ar-accs">${S.accounts.map((a) => `<label class="st-check"><input type="checkbox" data-aracc="${esc(a.id)}" ${!s.accounts.length || s.accounts.includes(a.id) ? 'checked' : ''}><span>${esc(a.label || a.email)}</span></label>`).join('')}</div></div>
    <p class="hint">Se envía a Anthropic el remitente, el asunto y el texto de cada correo analizado (no los demás destinatarios). Anthropic no usa los datos de la API para entrenar sus modelos.</p>`;
  stWire(body, (k, v) => {
    saveArSettings({ [k]: v });
    arRefreshCount();
    if (k === 'enabled' && v) arSchedule(500);
  });
  $('#arBusiness', body).addEventListener('change', (e) => saveArSettings({ business: e.target.value }));
  $$('[data-aracc]', body).forEach((c) => c.addEventListener('change', () => {
    const ids = $$('[data-aracc]', body).filter((x) => x.checked).map((x) => x.dataset.aracc);
    saveArSettings({ accounts: ids.length === S.accounts.length ? [] : ids.length ? ids : ['-'] });
  }));
  const state = $('#arKeyState', body);
  const refresh = () => invoke('autoreply_key_status').then((ok) => { state.textContent = ok ? 'Clave guardada.' : 'Sin clave: las respuestas automáticas no funcionarán hasta que la guarde.'; });
  $('#arKeySave', body).addEventListener('click', async () => {
    const k = $('#arKey', body).value.trim();
    await invoke('autoreply_set_key', { key: k }).catch((e) => toast(String(e), true));
    $('#arKey', body).value = '';
    toast(k ? 'Clave guardada.' : 'Clave eliminada.');
    refresh();
  });
  $('#arTest', body).addEventListener('click', async (e) => {
    e.target.disabled = true;
    state.textContent = 'Probando…';
    saveArSettings({ business: $('#arBusiness', body).value });
    try { state.textContent = await invoke('autoreply_test', { cfg: arConfig() }); } catch (err) { state.textContent = String(err); }
    e.target.disabled = false;
  });
  refresh();
}
