// Conversaciones habituales: las personas con las que más se escribe (detectadas solas con el correo
// del equipo, o añadidas a mano), con un resumen de las últimas conversaciones y aviso en rojo de lo
// que se ha quedado sin contestar. El cálculo se hace en el equipo (habitual.rs); el resumen, si se
// quiere, con Claude (misma clave que las respuestas propuestas).

const HB_DEFAULT = { accounts: [], added: [], ignored: [], max: 25, days: 120, replyHours: 24, waitDays: 5, ai: true };
const HB = { people: [], sel: null, filter: 'all', query: '', token: 0, busy: new Set(), errors: {}, autoRunning: false, badgeTimer: 0 };

function hbSettings() {
  try { return { ...HB_DEFAULT, ...JSON.parse(localStorage.getItem('habitual') || '{}') }; } catch { return { ...HB_DEFAULT }; }
}
function saveHbSettings(patch) {
  const s = { ...hbSettings(), ...patch };
  localStorage.setItem('habitual', JSON.stringify(s));
  return s;
}
function hbConfig() {
  const s = hbSettings();
  return { accounts: s.accounts, added: s.added, ignored: s.ignored, max: +s.max, days: +s.days, reply_hours: +s.replyHours, wait_days: +s.waitDays, alert_days: 30 };
}

// ---------------------------------------------------------------- resúmenes guardados
function hbSums() { try { return JSON.parse(localStorage.getItem('habitSum') || '{}'); } catch { return {}; } }
function hbSaveSum(email, sig, data) {
  const all = hbSums();
  all[email] = { sig, at: Date.now(), data };
  // Solo los de las personas que siguen en la lista (y como mucho 200)
  const keep = Object.entries(all).sort((a, b) => b[1].at - a[1].at).slice(0, 200);
  localStorage.setItem('habitSum', JSON.stringify(Object.fromEntries(keep)));
}
/** Resumen de la persona: { data, fresh } (fresh: hecho con su último correo). */
function hbSum(p) {
  const s = hbSums()[p.email];
  return s ? { data: s.data, fresh: s.sig === p.signature, at: s.at } : null;
}

/** Estado que se muestra: el calculado, corregido por el resumen de la IA si es del último correo. */
function hbState(p) {
  const s = hbSum(p);
  if (s?.fresh && (p.alert === 'reply' || p.alert === 'new') && !s.data.needs_reply) return '';
  return p.alert;
}
const HB_STATE = {
  reply: ['red', 'Sin contestar'],
  new: ['blue', 'Correo nuevo sin contestar'],
  wait: ['amber', 'Esperando su respuesta'],
};
const hbSelected = () => HB.people.find((p) => p.email === HB.sel) || null;
const hbName = (p) => p.name || p.email;

function hbAgo(ts) {
  const s = Date.now() / 1000 - ts;
  if (s < 3600) return `hace ${Math.max(1, Math.round(s / 60))} min`;
  if (s < 86400) return `hace ${Math.round(s / 3600)} h`;
  const d = Math.round(s / 86400);
  return d === 1 ? 'hace 1 día' : `hace ${d} días`;
}

// ---------------------------------------------------------------- carga
async function loadHabitual(keep = false) {
  if (PM.mod !== 'habit') return;
  const token = ++HB.token;
  if (!keep || !$('.habit', $('#pimMain'))) $('#pimMain').innerHTML = '<div class="loading-bar"></div>';
  let people;
  try { people = await invoke('habitual_list', { cfg: hbConfig() }); } catch (e) {
    if (token === HB.token) $('#pimMain').innerHTML = `<div class="empty">${icon('people')}<div class="big">No se pudo calcular</div><div>${esc(String(e))}</div></div>`;
    return;
  }
  if (token !== HB.token || PM.mod !== 'habit') return;
  HB.people = hbSort(people);
  if (HB.sel && !hbSelected()) HB.sel = null;
  if (!HB.sel) HB.sel = (HB.people.find((p) => hbState(p) === 'reply') || HB.people[0])?.email || null;
  renderHabitual(keep);
  hbBadge(HB.people);
  hbAutoSummaries();
}

/** Primero lo que está sin contestar (lo más antiguo antes), luego lo demás por actividad. */
function hbSort(list) {
  const rank = { reply: 0, new: 1, wait: 2, '': 3 };
  return list.slice().sort((a, b) => (rank[hbState(a)] - rank[hbState(b)])
    || (hbState(a) === 'reply' ? a.alert_since - b.alert_since : b.last - a.last));
}

function habitStatus() {
  const red = HB.people.filter((p) => hbState(p) === 'reply').length;
  const wait = HB.people.filter((p) => hbState(p) === 'wait').length;
  return `Conversaciones habituales: ${HB.people.length} personas · ${red} sin contestar · ${wait} esperando respuesta`;
}

function hbVisible() {
  const q = tdNorm(HB.query);
  return HB.people.filter((p) => (HB.filter === 'all' || hbState(p)) && (!q
    || tdNorm(`${p.name} ${p.email} ${p.threads.map((t) => t.subject).join(' ')}`).includes(q)));
}

// ---------------------------------------------------------------- pintado
function renderHabitual(keep = false) {
  const main = $('#pimMain');
  const red = HB.people.filter((p) => hbState(p) === 'reply').length;
  const fresh = HB.people.filter((p) => hbState(p) === 'new').length;
  const wait = HB.people.filter((p) => hbState(p) === 'wait').length;
  const hero = `<div><div class="td-hello">Conversaciones habituales</div><div class="td-date">Las ${HB.people.length} personas con las que más se escribe y lo que queda pendiente con cada una</div></div>
    <div class="td-stats">
      <div class="td-stat ${red ? 'hb-red' : ''}" data-hbgo="pending"><b>${red}</b><span>sin contestar</span></div>
      <div class="td-stat" data-hbgo="pending"><b>${fresh}</b><span>nuevos por contestar</span></div>
      <div class="td-stat" data-hbgo="pending"><b>${wait}</b><span>esperando su respuesta</span></div>
    </div>`;
  const cur = keep && $('.habit', main);
  const listScroll = cur ? $('.hb-list .scroll', cur).scrollTop : 0;
  if (!cur) {
    main.innerHTML = `<div class="habit">
      <div class="td-hero hb-hero"></div>
      <div class="hb-grid">
        <section class="pane hb-list">
          <div class="list-head"><div class="title">Personas</div>
            <button class="pivot" data-hbfilter="all">Todas</button>
            <button class="pivot" data-hbfilter="pending">Pendientes</button>
            <button class="ibtn" data-hbcmd="hbAdd" title="Agregar una persona">${icon('plus')}</button></div>
          <div class="scroll" tabindex="0"></div>
        </section>
        <section class="pane hb-detail" id="hbDetail"></section>
      </div></div>`;
  }
  $('.hb-hero', main).innerHTML = hero;
  $$('[data-hbfilter]', main).forEach((b) => b.classList.toggle('active', b.dataset.hbfilter === HB.filter));
  $('.hb-list .scroll', main).innerHTML = hbRows();
  if (listScroll) $('.hb-list .scroll', main).scrollTop = listScroll;
  hbRenderDetail();
  updatePimCommands();
}

function hbRows() {
  const list = hbVisible();
  if (!HB.people.length) {
    return `<div class="list-foot">Todavía no hay conversaciones habituales: aparecen las personas a las que ha escrito y que le han escrito
      al menos dos veces en los últimos meses. También puede agregarlas a mano (botón +).</div>`;
  }
  if (!list.length) return `<div class="list-foot">${HB.query ? 'Nadie coincide con la búsqueda.' : 'No hay nada pendiente con nadie. 👍'}</div>`;
  return list.map((p) => {
    const st = hbState(p);
    const [cls, label] = HB_STATE[st] || ['', ''];
    const sum = hbSum(p);
    const mine = sum?.fresh ? sum.data.pending.filter((x) => x.who === 'yo').length : 0;
    return `<div class="hb-row ${cls ? 'hb-' + cls : ''} ${HB.sel === p.email ? 'selected' : ''}" data-hbp="${esc(p.email)}">
      ${avatarHtml({ name: p.name, email: p.email })}
      <div class="hb-main">
        <div class="m-line"><b>${esc(hbName(p))}</b><span class="m-date">${p.last ? esc(shortDate(p.last)) : ''}</span></div>
        <div class="hb-sub">${label ? `<span class="hb-badge ${cls}">${st === 'reply' ? icon('important') : ''}${esc(label)}${st === 'reply' || st === 'wait' ? ` · ${esc(hbAgo(p.alert_since))}` : ''}</span>` : `<span class="hb-ok">${icon('check')} Al día</span>`}
          ${mine ? `<span class="hb-badge pend" title="Cosas pendientes por su parte, según el resumen">${mine} pendiente${mine > 1 ? 's' : ''}</span>` : ''}
          ${p.manual ? '<span class="hb-tag">añadida</span>' : ''}</div>
        <div class="m-prev">${esc(p.threads[0]?.subject || p.email)}</div>
      </div></div>`;
  }).join('');
}

function hbRenderDetail() {
  const box = $('#hbDetail');
  if (!box) return;
  const p = hbSelected();
  if (!p) { box.innerHTML = `<div class="empty">${icon('people')}<div class="big">Seleccione una persona</div></div>`; return; }
  const st = hbState(p);
  const sum = hbSum(p);
  const busy = HB.busy.has(p.email);
  const pendingThreads = p.threads.filter((t) => t.state === 'reply' || t.state === 'new');
  let alert = '';
  if (st === 'reply' || st === 'new') {
    alert = `<div class="hb-alert ${st === 'reply' ? 'red' : 'blue'}">${icon('important')}<div><b>${st === 'reply' ? 'Se le ha quedado sin contestar' : 'Tiene correo suyo sin contestar'}</b>
      ${pendingThreads.map((t) => `<div class="hb-alert-item" data-hbmsg="${esc(t.last.account)}|${esc(t.last.id)}">«${esc(t.last.subject || '(sin asunto)')}» · ${esc(hbAgo(t.last.received))}</div>`).join('')}</div>
      <button class="btn primary sm" data-hbcmd="hbReply">${icon('reply')} Responder</button></div>`;
  } else if (st === 'wait') {
    const t = p.threads.find((x) => x.state === 'wait');
    alert = `<div class="hb-alert amber">${icon('clock')}<div><b>Espera su respuesta</b><div>Le escribió «${esc(t?.last.subject || '')}» ${esc(hbAgo(p.alert_since))} y no ha contestado.</div></div>
      <button class="btn sm" data-hbcmd="hbFollow">${icon('newmail')} Recordárselo</button></div>`;
  } else if (p.alert && sum?.fresh) {
    alert = `<div class="hb-alert green">${icon('check')}<div><b>Al día</b><div>Su último correo no necesita respuesta, según el resumen: ${esc(sum.data.reason)}</div></div></div>`;
  }
  let summary;
  if (busy) summary = `<div class="hb-sum"><div class="hb-sum-h">${icon('sparkle')} Resumen</div><div class="hint"><span class="spin">${icon('sync')}</span> Resumiendo las últimas conversaciones…</div></div>`;
  else if (sum) {
    const pend = sum.data.pending;
    summary = `<div class="hb-sum"><div class="hb-sum-h">${icon('sparkle')} Resumen <span class="hint">${sum.fresh ? '' : '· anterior a su último correo'}</span>
        <button class="link" data-hbcmd="hbSummarize">${sum.fresh ? 'Volver a resumir' : 'Actualizar'}</button></div>
      <p>${esc(sum.data.summary)}</p>
      ${pend.length ? `<ul class="hb-pend">${pend.map((x) => `<li class="${x.who === 'yo' ? 'me' : 'them'}"><b>${x.who === 'yo' ? 'Usted' : esc(p.name ? p.name.split(' ')[0] : 'Ellos')}:</b> ${esc(x.text)}</li>`).join('')}</ul>` : '<div class="hint">Nada pendiente por ninguna de las dos partes.</div>'}</div>`;
  } else {
    summary = `<div class="hb-sum"><div class="hb-sum-h">${icon('sparkle')} Resumen</div>
      ${HB.errors[p.email] ? `<div class="hint err-text">${esc(HB.errors[p.email])}</div>` : '<div class="hint">Aún no hay resumen de las últimas conversaciones con esta persona.</div>'}
      <button class="btn sm" data-hbcmd="hbSummarize">${icon('sparkle')} Resumir con IA</button></div>`;
  }
  const badge = (t) => { const [c, l] = HB_STATE[t.state] || []; return c ? `<span class="hb-badge ${c}">${esc(l)}</span>` : ''; };
  box.innerHTML = `<div class="hb-d">
    <div class="hb-head">${avatarHtml({ name: p.name, email: p.email }, 'big')}
      <div class="hb-who"><b>${esc(hbName(p))}</b><span>${esc(p.email)}</span>
        <small>${p.received} recibidos · ${p.sent} enviados${p.last ? ` · último ${esc(hbAgo(p.last))}` : ''}${p.manual ? ' · añadida a mano' : ''}</small></div>
      <div class="hb-acts"><button class="btn" data-hbcmd="hbNewMail">${icon('newmail')} Correo nuevo</button>
        <button class="ibtn" data-hbcmd="hbMore" title="Más">${icon('more')}</button></div></div>
    ${alert}${summary}
    <div class="hb-sec">Conversaciones recientes</div>
    ${p.threads.length ? p.threads.map((t) => `<div class="hb-th ${t.state === 'reply' ? 'hb-red' : ''}" data-hbmsg="${esc(t.last.account)}|${esc(t.last.id)}">
      <span class="hb-dir" title="${t.last.out ? 'El último correo es suyo (enviado)' : 'El último correo es de esta persona'}">${icon(t.last.out ? 'send' : 'inbox')}</span>
      <div class="hb-thm"><div class="m-line"><b>${esc(t.subject || '(sin asunto)')}</b><span class="m-date">${esc(shortDate(t.last.received))}</span></div>
        <div class="m-prev">${t.count > 1 ? `<span class="hb-n">${t.count} correos</span>` : ''}${badge(t)}${esc(t.last.preview)}</div></div></div>`).join('')
      : '<div class="hint">No hay correos con esta persona en el equipo.</div>'}
    <div class="hb-sec">Últimos correos</div>
    ${p.messages.map((m) => `<div class="hb-msg" data-hbmsg="${esc(m.account)}|${esc(m.id)}">
      <span class="hb-dir ${m.out ? 'out' : ''}">${m.out ? '→' : '←'}</span><span class="hb-ms">${esc(m.subject || '(sin asunto)')}</span>
      <span class="m-date">${esc(shortDate(m.received))}</span></div>`).join('')}
  </div>`;
}

// ---------------------------------------------------------------- aviso en la barra lateral
function hbBadge(people) {
  const n = people.filter((p) => hbState(p) === 'reply').length;
  const b = $('#railHabit');
  if (!b) return;
  b.querySelector('.rail-badge')?.remove();
  if (n) b.insertAdjacentHTML('beforeend', `<span class="rail-badge" title="${n} sin contestar">${n}</span>`);
  b.title = `Conversaciones habituales${n ? `: ${n} sin contestar` : ''} (Ctrl+8)`;
}

/** Recalcula el aviso de la barra (solo en el equipo, sin preguntar al servidor). */
async function hbRefreshBadge() {
  const people = await invoke('habitual_list', { cfg: hbConfig() }).catch(() => null);
  if (people) hbBadge(people);
}

function habitMessagesChanged() {
  clearTimeout(HB.badgeTimer);
  HB.badgeTimer = setTimeout(() => (PM.mod === 'habit' ? loadHabitual(true) : hbRefreshBadge()), PM.mod === 'habit' ? 1500 : 20000);
}

// ---------------------------------------------------------------- resúmenes
async function hbSummarize(p, quiet = false) {
  if (!p || HB.busy.has(p.email)) return;
  HB.busy.add(p.email);
  delete HB.errors[p.email];
  if (HB.sel === p.email) hbRenderDetail();
  try {
    const data = await invoke('habitual_summarize', { cfg: hbConfig(), email: p.email });
    hbSaveSum(p.email, p.signature, data);
  } catch (e) {
    HB.errors[p.email] = String(e);
    if (!quiet) toast(String(e), true);
  }
  HB.busy.delete(p.email);
  if (PM.mod === 'habit') {
    HB.people = hbSort(HB.people);
    renderHabitual(true);
    hbBadge(HB.people);
  }
}

/** Resume solo a quien tiene correo nuevo desde el último resumen (lo pendiente primero). */
async function hbAutoSummaries(force = false) {
  if (HB.autoRunning || (!force && !hbSettings().ai)) return;
  if (!(await invoke('autoreply_key_status').catch(() => false))) {
    if (force) toast('Falta la clave de la API de Anthropic (Configuración → Respuestas automáticas).', true);
    return;
  }
  HB.autoRunning = true;
  const todo = HB.people.filter((p) => p.messages.length && !hbSum(p)?.fresh && !HB.errors[p.email]).slice(0, force ? 40 : 8);
  if (force && !todo.length) toast('Todos los resúmenes están al día.');
  for (const p of todo) {
    if (PM.mod !== 'habit' && !force) break;
    await hbSummarize(p, true);
  }
  HB.autoRunning = false;
}

// ---------------------------------------------------------------- acciones
function hbOpenMsg(key) {
  const [account, id] = key.split('|');
  invoke('open_message_window', { account, message: id, subject: '' }).catch((e) => toast(String(e), true));
}

function hbReply(p) {
  const t = p.threads.find((x) => (x.state === 'reply' || x.state === 'new') && !x.last.out)
    || p.threads.find((x) => !x.last.out);
  if (!t) return compose('new', null, p.name ? `${p.name} <${p.email}>` : p.email);
  invoke('open_compose', { mode: 'reply', account: t.last.account, message: t.last.id, to: null }).catch((e) => toast(String(e), true));
}

async function hbAddPerson() {
  const p = dialog('Agregar persona habitual', `<div class="field"><label>Dirección de correo</label>
      <input type="text" id="hbAddIn" placeholder="nombre@empresa.com" autocomplete="off" spellcheck="false"></div>
      <div class="hint">Aparecerá siempre en las conversaciones habituales, aunque no se detecte sola.</div>`,
  [{ label: 'Agregar', primary: true, onClick: (close, btn, ov) => close($('#hbAddIn', ov).value) }, { label: 'Cancelar', value: null }], 460);
  const ov = $$('.overlay').pop();
  const input = $('#hbAddIn', ov);
  if (typeof attachAutocomplete === 'function') attachAutocomplete(input, input.parentElement);
  input.focus();
  const v = await p;
  const email = (v || '').trim().toLowerCase().replace(/[;,\s]+$/, '').replace(/^.*<([^>]+)>.*$/, '$1').trim();
  if (!email) return;
  if (!/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(email)) return toast('La dirección no es válida.', true);
  const s = hbSettings();
  saveHbSettings({ added: [...new Set([...s.added, email])], ignored: s.ignored.filter((x) => x !== email) });
  HB.sel = email;
  toast(`${email} agregada a las conversaciones habituales.`);
  if (PM.mod === 'habit') loadHabitual(true); else setModule('habit');
}

async function hbIgnore(p) {
  if (!p) return;
  if (!(await confirmDialog('Ignorar', `¿Dejar de mostrar a ${hbName(p)} en las conversaciones habituales? Se puede deshacer en Configuración → Conversaciones habituales.`, 'Ignorar'))) return;
  const s = hbSettings();
  saveHbSettings({ ignored: [...new Set([...s.ignored, p.email])], added: s.added.filter((x) => x !== p.email) });
  HB.sel = null;
  loadHabitual(true);
}

function habitCommand(c) {
  const p = hbSelected();
  switch (c) {
    case 'hbRefresh': return loadHabitual(true);
    case 'hbNewMail': return p && compose('new', null, p.name ? `${p.name} <${p.email}>` : p.email);
    case 'hbReply': return p && hbReply(p);
    case 'hbFollow': {
      const t = p?.threads.find((x) => x.state === 'wait');
      if (t) invoke('open_compose', { mode: 'reply', account: t.last.account, message: t.last.id, to: null }).catch((e) => toast(String(e), true));
      return;
    }
    case 'hbSummarize': return p && hbSummarize(p);
    case 'hbSummarizeAll': return hbAutoSummaries(true);
    case 'hbAdd': return hbAddPerson();
    case 'hbIgnore': return hbIgnore(p);
    case 'hbSettings': return showSettings('habitual');
  }
}

function onHabitClick(e) {
  const cmd = e.target.closest('[data-hbcmd]');
  if (cmd) {
    if (cmd.dataset.hbcmd === 'hbMore') {
      const p = hbSelected();
      const r = cmd.getBoundingClientRect();
      return showMenu(r.left, r.bottom + 2, [
        { icon: 'reply', label: 'Responder a su último correo', action: () => hbReply(p) },
        { icon: 'sparkle', label: 'Resumir con IA', action: () => hbSummarize(p) },
        { icon: 'search', label: 'Buscar todo su correo', action: () => { setModule('mail'); setTimeout(() => { $('#search').value = `de:${p.email}`; $('#search').dispatchEvent(new Event('input')); }, 200); } },
        '-',
        { icon: 'close', label: p.manual ? 'Quitar de la lista' : 'Ignorar a esta persona', action: () => hbIgnore(p) },
      ]);
    }
    return habitCommand(cmd.dataset.hbcmd);
  }
  const f = e.target.closest('[data-hbfilter]');
  if (f) { HB.filter = f.dataset.hbfilter; return renderHabitual(true); }
  if (e.target.closest('[data-hbgo]')) { HB.filter = 'pending'; return renderHabitual(true); }
  const msg = e.target.closest('[data-hbmsg]');
  if (msg) return hbOpenMsg(msg.dataset.hbmsg);
  const row = e.target.closest('[data-hbp]');
  if (row) {
    HB.sel = row.dataset.hbp;
    $$('.hb-row').forEach((r) => r.classList.toggle('selected', r === row));
    hbRenderDetail();
    updatePimCommands();
  }
}

function onHabitDblClick(e) {
  const row = e.target.closest('[data-hbp]');
  if (row) habitCommand('hbReply');
}

function habitKey(e, run) {
  const ctrl = e.ctrlKey || e.metaKey;
  const k = e.key.toLowerCase();
  if (ctrl && k === 'n') return run(() => habitCommand('hbNewMail'));
  if (ctrl && k === 'r') return run(() => habitCommand('hbReply'));
  if (e.key === 'F5' || e.key === 'F9') return run(() => loadHabitual(true));
  if (e.key === 'Escape' && $('#search').value) return run(clearSearch);
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    return run(() => {
      const vis = hbVisible();
      if (!vis.length) return;
      const i = vis.findIndex((p) => p.email === HB.sel);
      const n = vis[Math.max(0, Math.min(vis.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)))];
      HB.sel = n.email;
      renderHabitual(true);
      $(`.hb-row.selected`)?.scrollIntoView({ block: 'nearest' });
    });
  }
}

function habitSearch(q) {
  HB.query = q;
  if ($('.habit')) $('.hb-list .scroll').innerHTML = hbRows();
  updateStatus();
}

// Aviso de la barra lateral al arrancar y cada 10 minutos (si la vista no está abierta)
setTimeout(hbRefreshBadge, 15000);
setInterval(() => { if (PM.mod !== 'habit') hbRefreshBadge(); }, 10 * 60 * 1000);

// ---------------------------------------------------------------- Configuración
function stHabitual(body) {
  const s = hbSettings();
  const opt = (vals, cur, fmt) => vals.map((v) => `<option value="${v}" ${+cur === v ? 'selected' : ''}>${fmt(v)}</option>`).join('');
  const mains = S.accounts;
  body.innerHTML = `<div class="st-head"><h3>Conversaciones habituales</h3>
      <button class="btn" id="hbOpen">${icon('people')} Abrir la vista</button></div>
    <p class="hint" style="margin-top:0">Se detectan solas las personas a las que usted escribe y que le escriben (al menos dos veces en cada sentido)
      en el correo guardado en este equipo. Para cada una se ve en qué punto está cada conversación, y en <b>rojo</b> lo que se le ha quedado sin contestar.
      El cálculo se hace en el equipo; no se pregunta al servidor.</p>
    ${stRow('Personas detectadas', `<select class="st-input" data-hb="max">${opt([10, 15, 25, 40, 60, 100], s.max, (v) => `Hasta ${v}`)}</select>`, 'Las añadidas a mano se suman a estas.')}
    ${stRow('Correo en el que se buscan', `<select class="st-input" data-hb="days">${opt([30, 60, 90, 120, 180, 365], s.days, (v) => `Últimos ${v} días`)}</select>`)}
    ${stRow('Aviso en rojo «sin contestar»', `<select class="st-input" data-hb="replyHours">${opt([2, 4, 8, 24, 48, 72], s.replyHours, (v) => v < 24 ? `A las ${v} horas` : v === 24 ? 'Al día siguiente' : `A los ${v / 24} días`)}</select>`,
      'Tiempo desde que le escriben hasta que se marca en rojo. Antes se muestra como «correo nuevo sin contestar».')}
    ${stRow('«Esperando su respuesta»', `<select class="st-input" data-hb="waitDays">${opt([2, 3, 5, 7, 10, 14], s.waitDays, (v) => `A los ${v} días`)}</select>`, 'Cuando el último correo es suyo y la otra persona no ha contestado.')}
    <div class="st-group">${stCheck('ai', s.ai, 'Resumir con IA las conversaciones con correo nuevo',
      'Al abrir la vista, Claude resume las últimas conversaciones con cada persona y dice qué queda pendiente y si su último correo necesita respuesta (si no la necesita, se quita el aviso rojo). Solo se resume de nuevo cuando hay correo nuevo. Se envían a Anthropic los últimos correos con esa persona; usa la clave de Configuración → Respuestas automáticas.')}</div>
    ${mains.length > 1 ? `<div class="field"><label>Cuentas y buzones en los que se busca</label><div class="ar-accs">${mains.map((a) => `<label class="st-check"><input type="checkbox" data-hbacc="${esc(a.id)}" ${(s.accounts.length ? s.accounts.includes(a.id) : !a.owner) ? 'checked' : ''}><span>${esc(a.label || a.email)}${a.owner ? ' (compartido)' : ''}</span></label>`).join('')}</div></div>` : ''}
    <div class="st-head" style="margin-top:18px"><h3>Personas</h3><button class="btn" id="hbAddBtn">${icon('plus')} Agregar persona</button></div>
    <div id="hbLists"><div class="loading-bar"></div></div>`;
  stWire(body, (k, v) => saveHbSettings({ [k]: v }));
  body.addEventListener('change', (e) => {
    const t = e.target;
    if (t.dataset.hb) { saveHbSettings({ [t.dataset.hb]: +t.value }); drawLists(); }
    if (t.dataset.hbacc) {
      const ids = $$('[data-hbacc]', body).filter((c) => c.checked).map((c) => c.dataset.hbacc);
      saveHbSettings({ accounts: ids.length ? ids : [] });
      drawLists();
    }
  });
  $('#hbOpen', body).addEventListener('click', () => { SET.ov?._close(false); setModule('habit'); });
  $('#hbAddBtn', body).addEventListener('click', async () => { await hbAddPerson(); drawLists(); });
  const lists = $('#hbLists', body);
  async function drawLists() {
    const st = hbSettings();
    const people = await invoke('habitual_list', { cfg: hbConfig() }).catch(() => []);
    if (!lists.isConnected) return;
    const row = (email, name, btns) => `<div class="hb-cfg-row">${avatarHtml({ name, email })}<div><b>${esc(name || email)}</b><span>${esc(email)}</span></div>${btns}</div>`;
    const auto = people.filter((p) => !p.manual);
    lists.innerHTML = `
      <div class="hb-cfg-h">Detectadas automáticamente (${auto.length})</div>
      ${auto.map((p) => row(p.email, p.name, `<button class="btn sm" data-hbign="${esc(p.email)}">Ignorar</button>`)).join('') || '<div class="hint">Ninguna por ahora.</div>'}
      <div class="hb-cfg-h">Añadidas a mano (${st.added.length})</div>
      ${st.added.map((e) => row(e, people.find((p) => p.email === e)?.name || '', `<button class="btn sm" data-hbrm="${esc(e)}">Quitar</button>`)).join('') || '<div class="hint">Ninguna.</div>'}
      <div class="hb-cfg-h">Ignoradas (${st.ignored.length})</div>
      ${st.ignored.map((e) => row(e, '', `<button class="btn sm" data-hbunign="${esc(e)}">Dejar de ignorar</button>`)).join('') || '<div class="hint">Ninguna.</div>'}`;
  }
  lists.addEventListener('click', (e) => {
    const st = hbSettings();
    const ign = e.target.closest('[data-hbign]')?.dataset.hbign;
    const rm = e.target.closest('[data-hbrm]')?.dataset.hbrm;
    const un = e.target.closest('[data-hbunign]')?.dataset.hbunign;
    if (ign) saveHbSettings({ ignored: [...new Set([...st.ignored, ign])] });
    if (rm) saveHbSettings({ added: st.added.filter((x) => x !== rm) });
    if (un) saveHbSettings({ ignored: st.ignored.filter((x) => x !== un) });
    if (ign || rm || un) { drawLists(); if (PM.mod === 'habit') loadHabitual(true); else hbRefreshBadge(); }
  });
  drawLists();
}
