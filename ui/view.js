// Mensaje abierto en su propia ventana.
(async () => {
  const q = new URLSearchParams(location.search);
  const account = q.get('account');
  const id = q.get('id');
  const win = TAURI.window.getCurrentWindow();
  const el = $('#reading');
  el.innerHTML = '<div class="loading-bar"></div>';
  try {
    const msg = await invoke('get_message', { account, id });
    const render = () => renderMessage(el, msg, {
      account,
      canPopout: false,
      onReply: (mode) => invoke('open_compose', { mode, account, message: id, to: null }),
      onAttachment: (att, save) => handleAttachment(account, msg, att, save),
      onRespond: (r) => respondMeeting(account, msg, r),
      onAction: async (a) => {
        try {
          if (a === 'delete') { await invoke('delete_messages', { account, ids: [id], folder: msg.folder_id }); closeWindow(); }
          if (a === 'unread') { await invoke('set_read', { account, ids: [id], read: false }); toast('Marcado como no leído.'); }
          if (a === 'flag') { msg.flagged = !msg.flagged; await invoke('set_flag', { account, ids: [id], flagged: msg.flagged }); render(); }
          if (a === 'move') toast('Use «Mover a» en la ventana principal.');
        } catch (e) { toast(String(e), true); }
      },
    });
    render();
    win.setTitle((msg.subject || '(sin asunto)') + ' - Globex MailC').catch(() => {});
  } catch (e) {
    el.innerHTML = `<div class="empty">${icon('warning')}<div class="big">No se pudo abrir el mensaje</div><div>${esc(String(e))}</div></div>`;
  }
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') closeWindow();
  });
})();
