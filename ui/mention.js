// Menciones al escribir un correo (como en Outlook): «@» y unas letras del nombre muestran contactos y
// remitentes; el elegido queda resaltado en el texto y se añade a «Para» si no estaba ya.
function setupMentions(editor, toInput) {
  let box = null, items = [], idx = 0, timer, range = null;
  const close = () => { box?.remove(); box = null; range = null; };

  /** «@texto» justo antes del cursor, dentro del nodo de texto actual. */
  const current = () => {
    const sel = getSelection();
    if (!sel.rangeCount || !sel.isCollapsed) return null;
    const r = sel.getRangeAt(0);
    const node = r.startContainer;
    if (node.nodeType !== 3 || !editor.contains(node) || node.parentElement.closest('.mention')) return null;
    const head = node.textContent.slice(0, r.startOffset);
    const m = head.match(/(?:^|[\s( ])@([\p{L}\p{N}._'-]{1,40}(?: [\p{L}\p{N}._'-]{0,40})?)$/u);
    if (!m) return null;
    const q = m[1];
    const rr = document.createRange();
    rr.setStart(node, r.startOffset - q.length - 1);
    rr.setEnd(node, r.startOffset);
    return { q: q.trim(), range: rr };
  };

  const inRecipients = (email) => {
    const e = email.toLowerCase();
    return ['#to', '#cc', '#bcc'].some((s) => parseAddresses($(s).value).some((a) => a.toLowerCase() === e));
  };

  const pick = (it) => {
    if (!range) return close();
    const a = document.createElement('a');
    a.className = 'mention';
    a.href = 'mailto:' + it.email;
    a.contentEditable = 'false';
    a.style.cssText = 'color:#0078D4;text-decoration:none;font-weight:600';
    a.textContent = '@' + (it.name || it.email);
    range.deleteContents();
    range.insertNode(a);
    const sp = document.createTextNode(' ');
    a.after(sp);
    const sel = getSelection();
    const r = document.createRange();
    r.setStart(sp, 1);
    r.collapse(true);
    sel.removeAllRanges();
    sel.addRange(r);
    if (!inRecipients(it.email)) {
      const v = toInput.value.trim();
      toInput.value = (v && !/;$/.test(v) ? v + '; ' : v ? v + ' ' : '') + (it.name ? `${it.name} <${it.email}>` : it.email) + '; ';
      toast(`${it.name || it.email} se ha añadido a «Para».`);
    }
    close();
    editor.focus();
  };

  const render = () => {
    box?.remove();
    box = null;
    if (!items.length || !range) return;
    box = document.createElement('div');
    box.className = 'suggest mention-box';
    items.forEach((it, i) => {
      const d = document.createElement('div');
      d.className = 'sg' + (i === idx ? ' on' : '');
      d.innerHTML = `${avatarHtml(it, 'sm')}<div class="sg-main"><b>${esc(it.name || it.email)}</b>${it.name ? `<span>${esc(it.email)}</span>` : ''}</div>`;
      d.addEventListener('mousedown', (e) => { e.preventDefault(); pick(it); });
      box.appendChild(d);
    });
    document.body.appendChild(box);
    // Debajo del «@» (o encima, si no cabe)
    const rc = range.getBoundingClientRect();
    const h = box.offsetHeight, w = box.offsetWidth;
    const below = rc.bottom + 4 + h <= innerHeight;
    box.style.top = (below ? rc.bottom + 4 : Math.max(4, rc.top - h - 4)) + 'px';
    box.style.left = Math.max(4, Math.min(rc.left, innerWidth - w - 4)) + 'px';
  };

  editor.addEventListener('input', () => {
    clearTimeout(timer);
    const c = current();
    if (!c || !c.q) return close();
    timer = setTimeout(async () => {
      const found = await invoke('suggest_addresses', { prefix: c.q }).catch(() => []);
      const now = current();
      if (!now || now.q !== c.q) return;
      items = found.slice(0, 8);
      idx = 0;
      range = now.range;
      render();
    }, 90);
  });
  // En fase de captura: con la lista abierta, las flechas, Intro y Tab son de la lista
  editor.addEventListener('keydown', (e) => {
    if (!box) return;
    if (e.key === 'ArrowDown') { e.preventDefault(); e.stopImmediatePropagation(); idx = (idx + 1) % items.length; render(); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); e.stopImmediatePropagation(); idx = (idx - 1 + items.length) % items.length; render(); }
    else if (e.key === 'Enter' || e.key === 'Tab') { e.preventDefault(); e.stopImmediatePropagation(); pick(items[idx]); }
    else if (e.key === 'Escape') { e.preventDefault(); e.stopImmediatePropagation(); close(); }
  }, true);
  editor.addEventListener('blur', () => setTimeout(close, 150));
  editor.addEventListener('scroll', close);
  // La mención no es editable por dentro: Retroceso justo después la borra entera.
}
