// Buzones adicionales (compartidos o con permisos delegados) de una cuenta. Usan las credenciales de
// la cuenta principal y aparecen en el panel de carpetas como un buzón más, con su caché y su índice.

const MBX_DISMISSED = 'mbxDismissed';
const mbxChecked = new Set();
const isMainAccount = (a) => !a.owner;
const ownerOf = (a) => S.accounts.find((x) => x.id === a.owner);

function mbxDismissed() {
  try { return new Set(JSON.parse(localStorage.getItem(MBX_DISMISSED) || '[]')); } catch { return new Set(); }
}
function mbxDismiss(emails) {
  const s = mbxDismissed();
  emails.forEach((e) => s.add(e.toLowerCase()));
  localStorage.setItem(MBX_DISMISSED, JSON.stringify([...s]));
}

async function mbxAdd(owner, email, name, months) {
  const view = await invoke('add_mailbox', { owner, email, displayName: name || '', cacheMonths: months ?? null });
  S.accounts = await invoke('list_accounts');
  renderTree();
  setTimeout(() => loadFolders(view.id), 1500);
  return view;
}

/** Diálogo «Agregar buzón compartido o delegado». */
async function showAddMailbox(ownerId) {
  const mains = S.accounts.filter(isMainAccount);
  if (!mains.length) return toast('Agregue primero su cuenta.', true);
  let owner = mains.find((a) => a.id === ownerId) || mains.find((a) => a.id === S.cur?.acc) || mains[0];
  const accSel = mains.length > 1
    ? `<div class="field"><label>Cuenta con la que se accede</label><select id="mbAcc">${mains.map((a) => `<option value="${esc(a.id)}" ${a.id === owner.id ? 'selected' : ''}>${esc(a.label)} &lt;${esc(a.email)}&gt;</option>`).join('')}</select></div>`
    : '';
  const p = dialog('Agregar buzón compartido o delegado', `${accSel}
    <div class="mb-sec">Buzones a los que tiene acceso</div>
    <div class="mb-found"></div>
    <div class="mb-sec">Otro buzón</div>
    <div class="mb-manual">
      <div class="field sf-ac"><label>Dirección del buzón</label><input type="email" id="mbEmail" placeholder="ventas@globex.es" autocomplete="off"></div>
      <div class="field"><label>Nombre para mostrar (opcional)</label><input type="text" id="mbName" placeholder="Ventas"></div>
      <div class="field"><label>Correo en caché</label><select id="mbMonths">${cacheOptions(owner.cache_months ?? 12)}</select></div>
    </div>
    <p class="hint">Se abre con sus credenciales: necesita <b>acceso total</b> al buzón, o permisos sobre sus carpetas, concedidos por el
      administrador o por el propietario. Para enviar como ese buzón hace falta además el permiso <b>Enviar como</b> o <b>Enviar en nombre de</b>.</p>`,
  [{ label: 'Agregar buzón', primary: true, onClick: async (close, btn, ov) => {
      const email = $('#mbEmail', ov).value.trim().replace(/^.*<([^>]+)>.*$/, '$1');
      if (!email) return toast('Escriba la dirección del buzón.', true);
      btn.disabled = true; btn.textContent = 'Comprobando el acceso…';
      try {
        const v = await mbxAdd(owner.id, email, $('#mbName', ov).value.trim(), +$('#mbMonths', ov).value);
        close(true);
        toast(`Buzón ${v.label} agregado. Descargando su correo a la caché local…`);
      } catch (e) { btn.disabled = false; btn.textContent = 'Agregar buzón'; toast(String(e), true); }
    } },
  { label: 'Cerrar', value: false }], 560);
  const ov = $$('.overlay').pop();
  attachAutocomplete($('#mbEmail', ov), $('#mbEmail', ov).parentNode);
  const load = async () => {
    const box = $('.mb-found', ov);
    if (owner.kind === 'graph') {
      box.innerHTML = `<div class="mb-note">Microsoft 365 no informa de los buzones compartidos a otras aplicaciones: escriba abajo la dirección del buzón.</div>`;
      return;
    }
    if (owner.status !== 'connected') { box.innerHTML = `<div class="mb-note">Conecte la cuenta para buscar sus buzones.</div>`; return; }
    box.innerHTML = `<div class="mb-note">Buscando los buzones que Exchange asigna a ${esc(owner.email)}…</div>`;
    try {
      const list = await invoke('discover_mailboxes', { account: owner.id });
      if (!list.length) { box.innerHTML = `<div class="mb-note">Exchange no ha asignado automáticamente ningún buzón a esta cuenta. Escriba abajo la dirección.</div>`; return; }
      box.innerHTML = list.map((m) => `<div class="mb-row">${avatarHtml(m, 'sm')}<div class="mb-main"><b>${esc(m.name || m.email)}</b><span>${esc(m.email)}</span></div>
        ${m.added ? '<span class="td-badge">Agregado</span>' : `<button class="btn" data-mbadd="${esc(m.email)}" data-mbname="${esc(m.name)}">Agregar</button>`}</div>`).join('');
    } catch (e) { box.innerHTML = `<div class="mb-note err">${esc(String(e))}</div>`; }
  };
  ov.addEventListener('click', async (e) => {
    const b = e.target.closest('[data-mbadd]');
    if (!b) return;
    b.disabled = true; b.textContent = 'Agregando…';
    try {
      await mbxAdd(owner.id, b.dataset.mbadd, b.dataset.mbname, +$('#mbMonths', ov).value);
      b.outerHTML = '<span class="td-badge">Agregado</span>';
      toast(`Buzón ${b.dataset.mbname || b.dataset.mbadd} agregado.`);
    } catch (err) { b.disabled = false; b.textContent = 'Agregar'; toast(String(err), true); }
  });
  $('#mbAcc', ov)?.addEventListener('change', (e) => { owner = mains.find((a) => a.id === e.target.value); load(); });
  load();
  return p;
}

/**
 * Al conectar una cuenta de Exchange on-premise (al arrancar o al agregarla) se buscan los buzones que
 * Exchange le asigna automáticamente; si hay alguno nuevo se ofrece agregarlo. Una vez por sesión.
 */
async function checkNewMailboxes(acc) {
  if (!acc || acc.owner || acc.kind !== 'ews' || acc.status !== 'connected' || mbxChecked.has(acc.id)) return;
  if (prefs.mbxAuto === 'never') return;
  mbxChecked.add(acc.id);
  let list;
  try { list = await invoke('discover_mailboxes', { account: acc.id }); } catch { return; }
  const dismissed = mbxDismissed();
  const fresh = list.filter((m) => !m.added && !dismissed.has(m.email.toLowerCase()));
  if (!fresh.length) return;
  // Configuración → Cuentas y buzones → «Agregar solos»
  if (prefs.mbxAuto === 'auto') {
    for (const m of fresh) {
      try { await mbxAdd(acc.id, m.email, m.name); toast(`Buzón ${m.name || m.email} agregado automáticamente.`); }
      catch (e) { toast(`${m.email}: ${e}`, true); }
    }
    return;
  }
  const res = await dialog('Buzones adicionales', `<p>Exchange indica que <b>${esc(acc.email)}</b> tiene acceso a ${fresh.length === 1 ? 'otro buzón' : `${fresh.length} buzones más`}.
      ¿Desea abrirlos en Globex MailC?</p>
    <div class="mb-found">${fresh.map((m) => `<label class="mb-row">${avatarHtml(m, 'sm')}<div class="mb-main"><b>${esc(m.name || m.email)}</b><span>${esc(m.email)}</span></div>
      <input type="checkbox" data-mbpick="${esc(m.email)}" data-mbname="${esc(m.name)}" checked></label>`).join('')}</div>`,
  [{ label: 'Agregar los marcados', primary: true, onClick: (close, b, ov) => close($$('[data-mbpick]', ov).filter((c) => c.checked).map((c) => ({ email: c.dataset.mbpick, name: c.dataset.mbname }))) },
    { label: 'No volver a preguntar', value: 'never' },
    { label: 'Ahora no', value: null }], 520);
  if (res === 'never') return mbxDismiss(fresh.map((m) => m.email));
  if (!Array.isArray(res)) return;
  mbxDismiss(fresh.filter((m) => !res.some((r) => r.email === m.email)).map((m) => m.email));
  for (const m of res) {
    try { await mbxAdd(acc.id, m.email, m.name); toast(`Buzón ${m.name || m.email} agregado.`); }
    catch (e) { toast(`${m.email}: ${e}`, true); }
  }
}

async function removeMailbox(a) {
  if (!(await confirmDialog('Quitar buzón', `¿Quitar el buzón ${a.label} <${a.email}>? Se elimina su caché local; no se borra nada del servidor y puede volver a agregarlo cuando quiera.`, 'Quitar'))) return;
  await invoke('remove_account', { id: a.id });
  S.accounts = S.accounts.filter((x) => x.id !== a.id);
  delete S.folders[a.id];
  if (S.cur?.acc === a.id) { S.cur = null; S.items = []; renderList(); renderEmptyReading(); }
  renderTree();
  if (!S.cur && S.accounts.length) loadFolders(S.accounts[0].id);
}

/** Menú contextual de la cabecera de una cuenta en el panel de carpetas. */
function accountMenu(e, a) {
  const items = a.owner
    ? [{ icon: 'sync', label: 'Enviar y recibir', action: () => invoke('sync_now', { id: a.id }) },
      { icon: 'plus', label: 'Nueva carpeta…', action: () => newFolderDialog(a.id, null) },
      { icon: 'trash', label: 'Quitar este buzón', action: () => removeMailbox(a) }]
    : [{ icon: 'sync', label: 'Enviar y recibir', action: () => invoke('sync_now', { id: a.id }) },
      { icon: 'plus', label: 'Nueva carpeta…', action: () => newFolderDialog(a.id, null) },
      { icon: 'people', label: 'Agregar buzón compartido o delegado…', action: () => showAddMailbox(a.id) },
      { icon: 'settings', label: 'Configuración de la cuenta…', action: () => showSettings(a.id) }];
  if (a.owner) items.push({ icon: 'settings', label: 'Configuración del buzón…', action: () => showSettings(a.id) });
  // IMAP y POP3 no tienen buzones compartidos; sus envíos programados los guarda MailC
  if (a.kind === 'imap' || a.kind === 'pop3') {
    const i = items.findIndex((x) => x.icon === 'people');
    if (i >= 0) items.splice(i, 1);
    items.push({ icon: 'clock', label: 'Envíos programados…', action: () => showScheduled(a.id) });
  }
  showMenu(e.clientX, e.clientY, items);
}

/** Envíos programados que guarda MailC (cuentas IMAP y POP3), con la opción de cancelarlos. */
async function showScheduled(accId) {
  const list = (await invoke('list_scheduled').catch(() => [])).filter((x) => !accId || x.account === accId);
  const fmt = (t) => new Date(t * 1000).toLocaleString('es-ES', { weekday: 'short', day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });
  const rows = list.length
    ? list.map((x) => `<div class="sched-row"><div class="grow"><b>${esc(x.subject || '(sin asunto)')}</b><div class="hint">Para: ${esc(x.to.join(', '))} · ${esc(fmt(x.send_at))}</div>
        ${x.last_error ? `<div class="err-text">Último intento: ${esc(x.last_error)}</div>` : ''}</div><button class="btn" data-cancel="${esc(x.id)}">Cancelar envío</button></div>`).join('')
    : '<p>No hay envíos programados.</p>';
  dialog('Envíos programados', `<p class="hint">Los mensajes de las cuentas IMAP y POP3 los envía Globex MailC a su hora: si el programa está cerrado, se envían al abrirlo.</p>${rows}`,
    [{ label: 'Cerrar', primary: true }], 560);
  const ov = $$('.overlay').pop();
  $$('[data-cancel]', ov).forEach((b) => b.addEventListener('click', async () => {
    if (!(await confirmDialog('Cancelar envío', 'El mensaje no se enviará y se borrará. ¿Continuar?', 'Cancelar envío'))) return;
    try {
      await invoke('cancel_scheduled', { id: b.dataset.cancel });
      b.closest('.sched-row').style.display = 'none';
      toast('Envío cancelado.');
    } catch (x) { toast(String(x), true); }
  }));
}
