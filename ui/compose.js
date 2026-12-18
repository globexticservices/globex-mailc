// Ventana de redacción: nuevo, responder, responder a todos y reenviar.
const q = new URLSearchParams(location.search);
const C = {
  mode: q.get('mode') || 'new',
  account: q.get('account'),
  refId: q.get('id') || null,
  original: null,
  attachments: [],
  importance: 'normal',
  sending: false,
};
const win = TAURI.window.getCurrentWindow();
const editor = $('#editor');

function setupToolbar() {
  const ic = { send: ['send', 'Enviar'], eugenviar: ['laugh', 'Eugenviar'], attach: ['attach', 'Adjuntar archivo'], gif: ['sparkle', 'GIF'], slots: ['calendar', 'Proponer fechas'], important: ['important', 'Importancia alta'], discard: ['trash', 'Descartar'] };
  $$('[data-c]').forEach((b) => {
    const c = b.dataset.c;
    if (ic[c]) b.innerHTML = `${icon(ic[c][0])}<span>${ic[c][1]}</span>`;
    if (c === 'color') b.innerHTML = icon('color');
    if (c === 'highlight') b.innerHTML = icon('highlight');
    b.addEventListener('click', () => action(c, b));
  });
  // Eugenviar: se oculta desde Configuración → Escritura
  $('[data-c="eugenviar"]').classList.toggle('hidden', localStorage.getItem('eugenviar') === '0');
  const fIcons = { insertUnorderedList: 'bullets', insertOrderedList: 'numbers', justifyLeft: 'alignleft', justifyCenter: 'aligncenter', justifyRight: 'alignright' };
  $$('[data-f]').forEach((b) => {
    if (fIcons[b.dataset.f]) b.innerHTML = icon(fIcons[b.dataset.f]);
    b.addEventListener('mousedown', (e) => e.preventDefault());
    b.addEventListener('click', () => { document.execCommand(b.dataset.f); editor.focus(); });
  });
  $$('.ribbon .tab').forEach((t) => t.addEventListener('click', () => {
    $$('.ribbon .tab').forEach((x) => x.classList.toggle('active', x === t));
    $$('.ribbon .row').forEach((r) => r.classList.toggle('active', r.dataset.row === t.dataset.tab));
  }));
  $('#fontName').addEventListener('change', (e) => { editor.focus(); document.execCommand('fontName', false, e.target.value); });
  $('#fontSize').addEventListener('change', (e) => { editor.focus(); document.execCommand('fontSize', false, e.target.value); });
  $('#colorPick').addEventListener('input', (e) => { editor.focus(); document.execCommand('foreColor', false, e.target.value); });
  $('#hiPick').addEventListener('input', (e) => { editor.focus(); document.execCommand('hiliteColor', false, e.target.value); });
  $$('[data-focus]').forEach((b) => b.addEventListener('click', () => $('#' + b.dataset.focus).focus()));
  $('#showBcc').addEventListener('click', () => { $('#bccRow').classList.remove('hidden'); $('#showBcc').classList.add('hidden'); $('#bcc').focus(); });
  $('#subject').addEventListener('input', () => win.setTitle(($('#subject').value || 'Mensaje nuevo') + ' - Globex MailC').catch(() => {}));
  ['to', 'cc', 'bcc'].forEach(setupAutocomplete);
  // Tab en «Para» salta directamente al Asunto (si había una sugerencia abierta, primero se acepta).
  // CC y CCO se alcanzan con un clic; Mayús+Tab desde el Asunto vuelve a «Para».
  $('#to').addEventListener('keydown', (e) => {
    if (e.key !== 'Tab' || e.shiftKey || e.ctrlKey || e.altKey) return;
    e.preventDefault();
    setTimeout(() => $('#subject').focus(), 0);
  });
  $('#subject').addEventListener('keydown', (e) => {
    if (e.key !== 'Tab' || !e.shiftKey || e.ctrlKey || e.altKey) return;
    e.preventDefault();
    $('#to').focus();
  });
  editor.addEventListener('contextmenu', editorContextMenu);
  setupMentions(editor, $('#to'));
  setupWriting();
  setupImageResize();
  editor.addEventListener('paste', (e) => {
    // Pegar texto plano si viene de fuera con estilos complejos (Ctrl+Mayús+V)
    if (e.shiftKey) { e.preventDefault(); document.execCommand('insertText', false, e.clipboardData.getData('text/plain')); }
  });
}

function action(c, btn) {
  if (c === 'send') return send();
  if (c === 'eugenviar') return send(eugenioChiste());
  if (c === 'attach') return addFiles();
  if (c === 'gif') return showGifPicker();
  if (c === 'slots') return proposeSlots();
  if (c === 'discard') return discard();
  if (c === 'important') { C.importance = C.importance === 'high' ? 'normal' : 'high'; btn.classList.toggle('on', C.importance === 'high'); }
  if (c === 'color') $('#colorPick').click();
  if (c === 'highlight') $('#hiPick').click();
}

// ---------------------------------------------------------------- autocompletado (contactos y remitentes)
function setupAutocomplete(id) {
  const input = $('#' + id);
  attachAutocomplete(input, input.closest('.c-row'));
}

// ---------------------------------------------------------------- adjuntos
async function addFiles() {
  const paths = await invoke('pick_files');
  for (const p of paths) if (!C.attachments.includes(p)) C.attachments.push(p);
  renderAtts();
}
function renderAtts() {
  const el = $('#atts');
  el.classList.toggle('hidden', !C.attachments.length);
  el.innerHTML = C.attachments.map((p, i) => `<button class="chip" data-i="${i}" title="${esc(p)}">${icon('file')}
    <span class="cn">${esc(p.split(/[\\/]/).pop())}</span><span class="x">${icon('close')}</span></button>`).join('');
  $$('.chip', el).forEach((b) => b.addEventListener('click', () => { C.attachments.splice(+b.dataset.i, 1); renderAtts(); }));
}

// ---------------------------------------------------------------- cita del original
function quoteHeader(m) {
  const rows = [
    `<b>De:</b> ${esc(full(m.sender))}`,
    `<b>Enviado:</b> ${esc(longDate(m.received))}`,
    `<b>Para:</b> ${esc(m.to.map(full).join('; '))}`,
  ];
  if (m.cc.length) rows.push(`<b>CC:</b> ${esc(m.cc.map(full).join('; '))}`);
  rows.push(`<b>Asunto:</b> ${esc(m.subject)}`);
  return `<hr style="border:none;border-top:1px solid #E1E1E1"><div style="font-family:Calibri,Arial,sans-serif;font-size:11pt">${rows.join('<br>')}</div><br>`;
}

/**
 * Destinatarios de una respuesta. Quita mis direcciones (también alias y direcciones internas de
 * Exchange «/O=…» con mi nombre) y los repetidos. Si el original lo envié yo (p. ej. desde Enviados),
 * la respuesta va a sus destinatarios, como en Outlook.
 */
function replyRecipients(o, all, mine) {
  const addrs = new Set((mine.addresses || []).map((a) => a.toLowerCase().trim()));
  const myName = (mine.name || '').trim().toLowerCase();
  const isMe = (a) => {
    const e = (a?.email || '').toLowerCase().trim();
    if (addrs.has(e)) return true;
    // Dirección interna de Exchange (legacyExchangeDN) sin SMTP: se compara por nombre
    return e.startsWith('/o=') && !!myName && (a?.name || '').trim().toLowerCase() === myName;
  };
  const seen = new Set();
  const uniq = (list) => list.filter((a) => {
    const k = (a?.email || '').toLowerCase().trim();
    if (!k || isMe(a) || seen.has(k)) return false;
    seen.add(k);
    return true;
  });
  const fromMe = isMe(o.sender);
  if (fromMe) {
    const to = uniq(o.to);
    return { to, cc: all ? uniq(o.cc) : [] };
  }
  const to = uniq([o.sender, ...(all ? o.to : [])]);
  return { to, cc: all ? uniq(o.cc) : [] };
}

function signatureHtml(accId) {
  const sig = localStorage.getItem('sig:' + accId);
  return sig ? `<br><br><div class="sig">${esc(sig).replace(/\n/g, '<br>')}</div>` : '';
}

async function init() {
  setupToolbar();
  const accounts = await invoke('list_accounts');
  $('#from').innerHTML = accounts.map((a) => `<option value="${a.id}">${esc(a.label)} &lt;${esc(a.email)}&gt;</option>`).join('');
  $('#from').value = C.account;
  if (q.get('to')) $('#to').value = q.get('to') + '; ';
  if (q.get('subject')) $('#subject').value = q.get('subject');

  if (C.refId && C.mode !== 'new') {
    try {
      C.original = await invoke('get_message', { account: C.account, id: C.refId });
    } catch (e) { toast('No se pudo cargar el mensaje original: ' + e, true); }
  }
  const o = C.original;
  if (o) {
    let subj = o.subject || '';
    if (C.mode === 'forward') {
      if (!/^(rv|fw|fwd)\s*:/i.test(subj)) subj = 'RV: ' + subj;
    } else {
      if (!/^re\s*:/i.test(subj)) subj = 'RE: ' + subj;
      const accEmail = accounts.find((a) => a.id === C.account)?.email || '';
      // Todas mis direcciones (principal, alias y la interna de Exchange): nunca me respondo a mí mismo
      const mine = await invoke('my_addresses', { account: C.account }).catch(() => ({ name: '', addresses: [accEmail.toLowerCase()] }));
      let { to, cc } = replyRecipients(o, C.mode === 'reply_all', mine);
      // Direcciones internas de Exchange («/O=…», sin @): se cambian por su dirección de correo
      if ([...to, ...cc].some((a) => !(a.email || '').includes('@'))) {
        [to, cc] = await Promise.all([to, cc].map((l) => invoke('resolve_addresses', { account: C.account, addresses: l }).catch(() => l)));
      }
      if (to.length) $('#to').value = to.map(full).join('; ') + '; ';
      if (cc.length) $('#cc').value = cc.map(full).join('; ') + '; ';
    }
    $('#subject').value = subj;
    $('#orig').classList.remove('hidden');
    $('#origCap').textContent = C.mode === 'forward'
      ? 'Mensaje reenviado (se incluirá debajo de su texto, con sus adjuntos)'
      : 'Mensaje original (se incluirá debajo de su respuesta)';
    setFrameHtml($('#origFrame'), quoteHeader(o) + o.body_html);
  }
  editor.innerHTML = '<div><br></div>' + signatureHtml(C.account);
  win.setTitle(($('#subject').value || 'Mensaje nuevo') + ' - Globex MailC').catch(() => {});
  (C.mode === 'new' || C.mode === 'forward' ? $('#to') : editor).focus();
}

// ---------------------------------------------------------------- envío
/**
 * Texto del mensaje con un chiste de Eugenio al final de lo escrito (antes de la firma). No toca el
 * editor: si el envío falla, el mensaje queda como estaba.
 */
function bodyWithJoke(html, joke) {
  const box = document.createElement('div');
  box.innerHTML = html;
  const j = document.createElement('div');
  j.className = 'eugenio';
  j.style.cssText = 'margin:14px 0 4px;padding:8px 12px;border-left:3px solid #CA5010;background:#FFF8F0;font-style:italic;color:#3B3A39';
  j.innerHTML = `${esc(joke)}<div style="margin-top:4px;font-style:normal;font-size:9pt;color:#8A8886">— Chiste de Eugenio, enviado con Globex MailC</div>`;
  const sig = box.querySelector('.sig');
  if (sig) {
    // Antes de la firma y de los saltos de línea que la separan del texto
    let at = sig;
    while (at.previousSibling && (at.previousSibling.nodeName === 'BR' || (at.previousSibling.nodeType === 3 && !at.previousSibling.textContent.trim()))) at = at.previousSibling;
    box.insertBefore(j, at);
  } else {
    box.appendChild(j);
  }
  return box.innerHTML;
}

async function send(joke) {
  if (typeof joke !== 'string') joke = null;
  if (C.sending) return;
  const to = parseAddresses($('#to').value), cc = parseAddresses($('#cc').value), bcc = parseAddresses($('#bcc').value);
  if (!to.length && !cc.length && !bcc.length) { toast('Agregue al menos un destinatario.', true); $('#to').focus(); return; }
  const bad = [...to, ...cc, ...bcc].filter((a) => !/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(a));
  if (bad.length) {
    const ex = bad.some((a) => a.startsWith('/'));
    toast(ex ? 'Hay una dirección interna de Exchange («/O=…») que no se ha podido convertir en dirección de correo: bórrela y escriba la dirección.'
      : 'Direcciones no válidas: ' + bad.join(', '), true);
    return;
  }
  if (!$('#subject').value.trim() && !(await confirmDialog('Enviar', '¿Desea enviar este mensaje sin asunto?', 'Enviar'))) return;

  const from = $('#from').value;
  imgDeselect(); // sin el marco de selección en el correo enviado
  let mode = C.mode;
  const text = joke ? bodyWithJoke(editor.innerHTML, joke) : editor.innerHTML;
  let body = `<div style="font-family:Calibri,Arial,sans-serif;font-size:11pt">${text}</div>`;
  if (mode !== 'new' && (from !== C.account || !C.original)) {
    // Respuesta desde otra cuenta: mensaje nuevo con el original citado
    if (C.original) body += quoteHeader(C.original) + C.original.body_html;
    mode = 'new';
  }
  const message = {
    subject: $('#subject').value, body_html: body, to, cc, bcc,
    attachments: C.attachments.map((path) => ({ path })),
    importance: C.importance, mode, reference_id: mode === 'new' ? null : C.refId,
  };
  C.sending = true;
  document.body.style.opacity = '.6';
  $('#statusRight').innerHTML = `<span class="spin">${icon('sync')}</span><span>Enviando…</span>`;
  try {
    await invoke('send_message', { account: from, message });
    closeWindow();
  } catch (e) {
    C.sending = false;
    document.body.style.opacity = '';
    $('#statusRight').textContent = '';
    dialog('Error al enviar', `<p>No se pudo enviar el mensaje:</p><p class="err-text">${esc(String(e))}</p>`, [{ label: 'Aceptar', primary: true }], 480);
  }
}

async function discard() {
  const dirty = editor.innerText.trim() || $('#subject').value.trim() || C.attachments.length;
  if (dirty && !(await confirmDialog('Descartar', '¿Descartar este mensaje?', 'Descartar'))) return;
  closeWindow();
}

document.addEventListener('keydown', (e) => {
  if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') { e.preventDefault(); send(); }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's' && e.target === editor) { e.preventDefault(); document.execCommand('underline'); }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k' && e.target === editor) { e.preventDefault(); document.execCommand('italic'); }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'n' && e.target === editor) { e.preventDefault(); document.execCommand('bold'); }
});
document.addEventListener('contextmenu', (e) => { if (!e.target.closest('input, textarea, [contenteditable]')) e.preventDefault(); });
init();
