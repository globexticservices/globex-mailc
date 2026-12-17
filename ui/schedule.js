// Autoagendar: proponer a un cliente fechas libres del calendario, siempre dentro del horario
// configurado. Lo usan la ventana principal (Configuración y Respuestas propuestas) y la ventana de
// redacción (botón «Proponer fechas»). Los ajustes se guardan en localStorage (compartido).

const SCH_DEFAULT = {
  enabled: false, account: '', days: [1, 2, 3, 4, 5],
  ranges: [{ from: '09:00', to: '14:00' }, { from: '16:00', to: '18:00' }],
  minutes: 60, count: 3, notice: 24, horizon: 14, gap: 15,
};
const SCH_DAYS = [[1, 'L', 'Lunes'], [2, 'M', 'Martes'], [3, 'X', 'Miércoles'], [4, 'J', 'Jueves'], [5, 'V', 'Viernes'], [6, 'S', 'Sábado'], [7, 'D', 'Domingo']];

function schSettings() {
  try { return { ...SCH_DEFAULT, ...JSON.parse(localStorage.getItem('autoSchedule') || '{}') }; } catch { return { ...SCH_DEFAULT }; }
}
function saveSchSettings(patch) {
  const s = { ...schSettings(), ...patch };
  localStorage.setItem('autoSchedule', JSON.stringify(s));
  return s;
}
/** Ajustes en la forma que espera el programa (schedule.rs). */
function schConfig() {
  const s = schSettings();
  return { account: s.account || '', days: s.days, ranges: s.ranges, minutes: +s.minutes, count: +s.count, notice_hours: +s.notice, horizon_days: +s.horizon, gap: +s.gap };
}

function schSummary(s = schSettings()) {
  const days = SCH_DAYS.filter(([n]) => s.days.includes(n)).map(([, l]) => l).join(' ') || 'ningún día';
  const ranges = s.ranges.map((r) => `${r.from}–${r.to}`).join(' y ') || 'sin franjas';
  return `${days} · ${ranges} · citas de ${s.minutes} min`;
}

// ---------------------------------------------------------------- ventana de redacción
/** «Proponer fechas»: elegir entre las próximas fechas libres e insertarlas en el texto. */
async function proposeSlots() {
  saveEditorRange();
  const s = schSettings();
  let slots;
  try { slots = await invoke('schedule_slots', { cfg: schConfig(), filter: null, max: Math.max(8, +s.count + 5) }); } catch (e) { return toast(String(e), true); }
  if (!slots.length) {
    return dialog('Proponer fechas', `<p>No hay fechas libres en su calendario dentro del horario de Autoagendar (${esc(schSummary(s))}).</p>
      <p class="hint">Se cambia en la ventana principal: Configuración → Autoagendar.</p>`, [{ label: 'Aceptar', primary: true }], 480);
  }
  const rows = slots.map((x, i) => `<label class="st-check sch-slot"><input type="checkbox" data-si="${i}" ${i < s.count ? 'checked' : ''}><span>${esc(x.label)}</span></label>`).join('');
  const ok = await dialog('Proponer fechas libres', `<p class="hint" style="margin-top:0">Fechas libres de su calendario dentro del horario configurado (${esc(schSummary(s))}). Marque las que quiere proponer.</p>
    <div class="sch-list">${rows}</div>`, [
    {
      label: 'Insertar', primary: true, onClick: (close, btn, ov) => {
        const pick = $$('[data-si]', ov).filter((c) => c.checked).map((c) => slots[+c.dataset.si]);
        if (!pick.length) return toast('Marque al menos una fecha.', true);
        close(pick);
      },
    },
    { label: 'Cancelar', value: null },
  ], 560);
  if (!ok) return;
  editor.focus();
  const sel = getSelection();
  sel.removeAllRanges();
  if (gifRange) sel.addRange(gifRange);
  else { const r = document.createRange(); r.selectNodeContents(editor); r.collapse(false); sel.addRange(r); }
  // En una línea nueva si el cursor está detrás de texto
  const node = sel.anchorNode;
  const block = node && (node.nodeType === 1 ? node : node.parentElement)?.closest('div, p, li');
  const before = block && block !== editor ? block.textContent.trim() : '';
  const html = `${before ? '<br>' : ''}<div>Le propongo estas fechas:</div><ul>${ok.map((x) => `<li>${esc(x.label)}</li>`).join('')}</ul><div>Indíqueme cuál le viene mejor o, si ninguna le va bien, propóngame otra.</div><div><br></div>`;
  document.execCommand('insertHTML', false, html);
}

// ---------------------------------------------------------------- Configuración → Autoagendar
function stSchedule(body) {
  const s = schSettings();
  const opt = (vals, cur, fmt) => vals.map((v) => `<option value="${v}" ${+cur === v ? 'selected' : ''}>${fmt(v)}</option>`).join('');
  const mains = S.accounts.filter((a) => !a.owner);
  body.innerHTML = `<div class="st-head"><h3>Autoagendar</h3></div>
    <p class="hint" style="margin-top:0">Cuando un cliente pregunta por correo cuándo se puede hacer algo, cuándo puede ir usted o pide una cita,
      se prepara una respuesta con fechas libres de su calendario, <b>siempre dentro del horario de abajo</b>. Se revisa en
      <b>Inicio → Respuestas propuestas</b> (puede cambiar las fechas antes de enviarla). Nunca se envía sola.
      Al escribir cualquier correo, el botón <b>Proponer fechas</b> inserta fechas libres a mano.</p>
    <div class="st-group">${stCheck('schEnabled', s.enabled, 'Detectar en los correos nuevos las peticiones de cita y proponer fechas',
      'Usa la IA de Claude y su clave de Configuración → Respuestas automáticas. A Anthropic no se le envía el calendario: las fechas se ponen en este equipo.')}</div>
    ${stRow('Días', `<div class="sch-days">${SCH_DAYS.map(([n, l, t]) => `<label title="${t}"><input type="checkbox" data-schday="${n}" ${s.days.includes(n) ? 'checked' : ''}><span>${l}</span></label>`).join('')}</div>`)}
    ${stRow('Franjas horarias', `<div class="sch-ranges" id="schRanges"></div><button class="btn sm" id="schAddRange">${icon('plus')} Agregar franja</button>`,
      'Las citas empiezan y terminan dentro de estas horas.')}
    ${stRow('Duración de cada cita', `<select class="st-input" data-sch="minutes">${opt([15, 30, 45, 60, 90, 120, 180, 240], s.minutes, (v) => (v < 60 ? `${v} min` : v % 60 ? `${Math.floor(v / 60)} h ${v % 60} min` : `${v / 60} h`))}</select>`)}
    ${stRow('Fechas que se proponen', `<select class="st-input" data-sch="count">${opt([1, 2, 3, 4, 5, 6], s.count, (v) => v)}</select>`, 'En días distintos siempre que se pueda.')}
    ${stRow('Antelación mínima', `<select class="st-input" data-sch="notice">${opt([0, 2, 4, 12, 24, 48, 72], s.notice, (v) => v ? `${v} horas` : 'Ninguna')}</select>`)}
    ${stRow('Hasta', `<select class="st-input" data-sch="horizon">${opt([7, 14, 21, 30, 45, 60], s.horizon, (v) => `${v} días por delante`)}</select>`)}
    ${stRow('Margen con otras citas', `<select class="st-input" data-sch="gap">${opt([0, 15, 30, 45, 60, 90], s.gap, (v) => v ? `${v} min antes y después` : 'Sin margen')}</select>`, 'Tiempo libre que se deja alrededor de lo que ya tiene en el calendario (desplazamientos).')}
    ${mains.length > 1 ? stRow('Calendario', `<select class="st-input" data-sch="account"><option value="">${esc(mains[0].label || mains[0].email)}</option>${mains.slice(1).map((a) => `<option value="${esc(a.id)}" ${s.account === a.id ? 'selected' : ''}>${esc(a.label || a.email)}</option>`).join('')}</select>`) : ''}
    <div class="st-actions"><button class="btn" id="schPreview">${icon('calendar')} Ver las próximas fechas libres</button></div>
    <div class="sch-preview hint" id="schOut"></div>`;
  const drawRanges = () => {
    const r = schSettings().ranges;
    $('#schRanges', body).innerHTML = r.map((x, i) => `<div class="sch-range"><input type="time" data-rf="${i}" value="${esc(x.from)}"> a <input type="time" data-rt="${i}" value="${esc(x.to)}">
      <button class="ibtn" data-rdel="${i}" title="Quitar">${icon('close')}</button></div>`).join('') || '<span class="hint">Sin franjas: no se propondrá ninguna fecha.</span>';
  };
  drawRanges();
  stWire(body, (k, v) => {
    if (k === 'schEnabled') {
      saveSchSettings({ enabled: v });
      // Se analizan los correos que lleguen desde ahora (no los antiguos)
      if (v && typeof saveArSettings === 'function' && !arSettings().since) saveArSettings({ since: Math.floor(Date.now() / 1000) - 3600 });
      if (v && typeof arSchedule === 'function') { arRefreshCount(); arSchedule(500); }
    }
  });
  body.addEventListener('change', (e) => {
    const t = e.target;
    if (t.dataset.schday) saveSchSettings({ days: $$('[data-schday]', body).filter((c) => c.checked).map((c) => +c.dataset.schday) });
    if (t.dataset.sch) saveSchSettings({ [t.dataset.sch]: t.dataset.sch === 'account' ? t.value : +t.value });
    if (t.dataset.rf || t.dataset.rt) {
      const r = schSettings().ranges;
      const i = +(t.dataset.rf ?? t.dataset.rt);
      r[i][t.dataset.rf !== undefined ? 'from' : 'to'] = t.value;
      if (r[i].from && r[i].to && r[i].from >= r[i].to) toast('La franja termina antes de empezar.', true);
      saveSchSettings({ ranges: r });
    }
  });
  body.addEventListener('click', (e) => {
    const del = e.target.closest('[data-rdel]');
    if (del) { const r = schSettings().ranges; r.splice(+del.dataset.rdel, 1); saveSchSettings({ ranges: r }); drawRanges(); }
  });
  $('#schAddRange', body).addEventListener('click', () => {
    const r = schSettings().ranges;
    if (r.length >= 6) return;
    r.push({ from: '16:00', to: '18:00' });
    saveSchSettings({ ranges: r });
    drawRanges();
  });
  $('#schPreview', body).addEventListener('click', async () => {
    const out = $('#schOut', body);
    out.textContent = 'Buscando…';
    try {
      const l = await invoke('schedule_slots', { cfg: schConfig(), filter: null, max: 8 });
      out.innerHTML = l.length ? `Con su calendario actual se propondrían, por ejemplo:<ul>${l.map((x) => `<li>${esc(x.label)}</li>`).join('')}</ul>` : 'No hay fechas libres con este horario.';
    } catch (err) { out.textContent = String(err); }
  });
}
