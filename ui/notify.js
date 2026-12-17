// Notificaciones de Windows para el correo nuevo y los mensajes de WhatsApp.
// Se pueden desactivar por separado (pestaña Vista, o pestaña WhatsApp).

const NT = { pending: [], timer: 0 };

function accountLabel(id) {
  const a = S.accounts.find((x) => x.id === id);
  return a ? a.label || a.email : '';
}

/** Ya lo está viendo: ventana activa, módulo Correo y esa misma carpeta. */
function mailInView(m) {
  return document.hasFocus() && PM.mod === 'mail' && S.cur?.acc === m.account && S.cur?.folder === m.folder;
}

/**
 * ¿Se avisa del correo de esta cuenta? Interruptor general, el de los buzones compartidos (para
 * todos a la vez) y el de cada cuenta o buzón.
 */
function mailNotifyEnabled(accId) {
  if (!prefs.notifyMail) return false;
  const a = S.accounts.find((x) => x.id === accId);
  if (a?.owner && prefs.notifyShared === false) return false;
  return (prefs.notifyAccounts || {})[accId] !== false;
}

function flushMail() {
  const list = NT.pending.splice(0);
  if (!list.length) return;
  if (list.length <= 3) {
    for (const m of list) {
      const own = S.accounts.length > 1 ? ` · ${accountLabel(m.account)}` : '';
      invoke('show_notification', { title: `${m.from}${own}`, body: `${m.subject || '(sin asunto)'}\n${m.preview || ''}`.trim(), data: { kind: 'mail', account: m.account, folder: m.folder, id: m.id } }).catch(() => {});
    }
    return;
  }
  // Una ráfaga (p. ej. al volver de una suspensión): un único aviso
  const all = [...new Set(list.map((m) => m.from))];
  invoke('show_notification', { title: `${list.length} correos nuevos`, body: `De ${all.slice(0, 4).join(', ')}${all.length > 4 ? '…' : ''}`, data: { kind: 'mail', account: list[0].account, folder: list[0].folder } }).catch(() => {});
}

/** Se ha pinchado un aviso: abre lo que anunciaba (la ventana ya se ha traído al frente). */
async function openFromNotification(d) {
  if (!d) return;
  // Si hay un diálogo abierto (Configuración, etc.), se cierra para que se vea lo que se abre
  $$('.overlay').forEach((o) => (o._close ? o._close(undefined) : null));
  if (d.kind === 'webapp' && WEBAPPS[d.id]) return setModule(d.id);
  if (d.kind === 'autoreply') return showAutoReplies();
  if (d.kind !== 'mail' || !d.account) return;
  await setModule('mail');
  if (!folderOf(d.account, d.folder)) d.folder = (S.folders[d.account] || []).find((f) => f.kind === 'inbox')?.id;
  if (!d.folder) return;
  if (S.cur?.acc !== d.account || S.cur?.folder !== d.folder || S.search) selectFolder(d.account, d.folder);
  if (!d.id) return;
  // Se espera a que la lista tenga el mensaje (la sincronización puede ir un poco por detrás)
  for (let i = 0; i < 20; i++) {
    const m = S.items.find((x) => x.id === d.id);
    if (m) {
      selectOnly(d.id);
      $(`.msg[data-id="${CSS.escape(d.id)}"]`)?.scrollIntoView({ block: 'nearest' });
      return;
    }
    if (i === 6) await loadList(false, true);
    await new Promise((r) => setTimeout(r, 250));
  }
  // No está en la lista (p. ej. ya se movió por una regla): en su propia ventana
  invoke('open_message_window', { account: d.account, message: d.id, subject: '' }).catch(() => {});
}

function setupNotifications() {
  listen('notification-open', ({ payload }) => openFromNotification(payload));
  listen('new-mail', ({ payload }) => {
    if (!mailNotifyEnabled(payload.account) || mailInView(payload)) return;
    NT.pending.push(payload);
    clearTimeout(NT.timer);
    NT.timer = setTimeout(flushMail, 1500);
  });
  listen('whatsapp-message', ({ payload }) => {
    // WhatsApp ya no avisa del chat que se tiene abierto en pantalla
    if (!prefs.notifyWa || (document.hasFocus() && PM.mod === 'whatsapp')) return;
    invoke('show_notification', { title: payload.title ? `WhatsApp · ${payload.title}` : 'WhatsApp', body: payload.body || 'Mensaje nuevo', data: { kind: 'webapp', id: 'whatsapp' } }).catch(() => {});
  });
  listen('teams-message', ({ payload }) => {
    if (!prefs.notifyTeams || (document.hasFocus() && PM.mod === 'teams')) return;
    invoke('show_notification', { title: payload.title ? `Teams · ${payload.title}` : 'Teams', body: payload.body || 'Mensaje nuevo', data: { kind: 'webapp', id: 'teams' } }).catch(() => {});
  });
}
