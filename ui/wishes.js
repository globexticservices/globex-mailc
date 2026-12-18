// Lista de deseos: sugerencias para próximas versiones. Cada deseo se guarda como un archivo en la
// carpeta de red del departamento técnico (\\globex.local\dfs\GLOBEX\TECNICO DPTO\deseosmailc) para
// recopilarlos; si no está accesible, queda en el equipo y se envía solo más tarde (wishes.rs).

const WISH_KINDS = [['mejora', 'Mejora', 'Algo que ya existe y podría funcionar mejor'], ['idea', 'Idea nueva', 'Una función que no existe'], ['fallo', 'Fallo', 'Algo que no funciona como debería']];

function wishDate(ts) {
  return new Date(ts * 1000).toLocaleString('es-ES', { day: 'numeric', month: 'short', year: 'numeric', hour: '2-digit', minute: '2-digit' });
}

function wishListHtml(list) {
  if (!list.length) return '<div class="wl-empty">Todavía no ha enviado ningún deseo.</div>';
  return list.map((w) => `<div class="wl-item">
      <div class="wl-head"><span class="wl-kind wl-${esc(w.kind)}">${esc(WISH_KINDS.find((k) => k[0] === w.kind)?.[1] || 'Mejora')}</span>
        <span class="wl-date">${esc(wishDate(w.created))}</span>
        ${w.sent ? `<span class="wl-ok" title="${esc(w.file)}">${icon('check')} Enviado</span>`
          : `<span class="wl-pend" title="Se enviará solo en cuanto la carpeta de red esté accesible">Pendiente de enviar</span><button class="ibtn" data-wdel="${esc(w.id)}" title="Quitar">${icon('trash')}</button>`}</div>
      <div class="wl-text">${esc(w.text)}</div></div>`).join('');
}

/** Ventana «Lista de deseos»: escribir uno nuevo y ver los enviados. */
async function showWishes() {
  const body = `<p class="hint" style="margin-top:0">¿Qué le gustaría que tuviera o hiciera mejor Globex MailC? Lo recibe el departamento técnico para las próximas versiones.</p>
    <div class="wl-kinds">${WISH_KINDS.map(([v, l, t], i) => `<label class="wl-k" title="${esc(t)}"><input type="radio" name="wlKind" value="${v}" ${i === 0 ? 'checked' : ''}><span>${esc(l)}</span></label>`).join('')}</div>
    <textarea id="wlText" class="wl-input" rows="6" maxlength="10000" placeholder="Por ejemplo: que al responder a un correo se pueda elegir la firma…"></textarea>
    <div class="wl-connect hidden" id="wlConnect">${icon('warning')}<span>Este equipo no está conectado a la carpeta de red del departamento técnico. Conéctese una vez (pide usuario y contraseña de la red) y los deseos se enviarán solos.</span>
      <button class="btn sm" id="wlConnectBtn">Conectar a la carpeta de red</button></div>
    <div class="wl-sub"><span>Mis deseos</span><button class="btn sm" id="wlRetry" style="display:none">${icon('sync')} Enviar los pendientes</button></div>
    <div class="wl-list" id="wlList"><div class="wl-empty">Cargando…</div></div>`;
  const refresh = async (ov) => {
    let list = [];
    try { list = await invoke('wish_list'); } catch { /* */ }
    const box = $('#wlList', ov);
    if (!box) return;
    box.innerHTML = wishListHtml(list);
    $('#wlRetry', ov).style.display = list.some((w) => !w.sent) ? '' : 'none';
    // Mac y Linux: la carpeta de red solo se ve si está conectada en el Finder / gestor de archivos
    const need = await invoke('wish_needs_connect').catch(() => false);
    $('#wlConnect', ov)?.classList.toggle('hidden', !need);
  };
  const p = dialog('Lista de deseos', body, [
    {
      label: 'Enviar deseo', primary: true, onClick: async (close, btn, ov) => {
        const text = $('#wlText', ov).value.trim();
        if (text.length < 3) { $('#wlText', ov).focus(); return toast('Escriba su deseo.', true); }
        btn.disabled = true;
        try {
          const r = await invoke('wish_submit', { kind: $('input[name=wlKind]:checked', ov)?.value || 'mejora', text });
          toast(r.error ? 'Deseo guardado. La carpeta de red no está accesible ahora: se enviará solo en cuanto lo esté.' : '¡Gracias! Su deseo se ha enviado al departamento técnico.', !!r.error);
          $('#wlText', ov).value = '';
          refresh(ov);
        } catch (e) { toast(String(e), true); }
        btn.disabled = false;
      },
    },
    { label: 'Cerrar', value: null },
  ], 620);
  const ov = [...document.querySelectorAll('.overlay')].pop();
  if (ov) {
    refresh(ov);
    $('#wlText', ov)?.focus();
    ov.addEventListener('click', async (e) => {
      const del = e.target.closest('[data-wdel]');
      if (del) { await invoke('wish_delete', { id: del.dataset.wdel }).catch(() => {}); refresh(ov); }
      if (e.target.closest('#wlConnectBtn')) {
        await invoke('wish_connect').catch((x) => toast(String(x), true));
        toast('Cuando el Finder termine de conectar, los deseos pendientes se enviarán solos.');
        // Se reintenta mientras el usuario se conecta
        let tries = 0;
        const t = setInterval(async () => {
          if (++tries > 24 || !document.body.contains(ov)) return clearInterval(t);
          if (await invoke('wish_needs_connect').catch(() => true)) return;
          clearInterval(t);
          const n = await invoke('wish_flush').catch(() => 0);
          if (n) toast(`${n} deseo(s) enviados.`);
          refresh(ov);
        }, 5000);
      }
      if (e.target.closest('#wlRetry')) {
        const n = await invoke('wish_flush').catch(() => 0);
        toast(n ? `${n} deseo(s) enviados.` : 'La carpeta de red sigue sin estar accesible.', !n);
        refresh(ov);
      }
    });
  }
  return p;
}

/** Envía los deseos pendientes al arrancar y cada 30 minutos (si la carpeta de red no estaba accesible). */
function setupWishes() {
  const flush = () => invoke('wish_flush').then((n) => { if (n) toast(`${n} deseo(s) pendientes enviados al departamento técnico.`); }).catch(() => {});
  setTimeout(flush, 60 * 1000);
  setInterval(flush, 30 * 60 * 1000);
}
