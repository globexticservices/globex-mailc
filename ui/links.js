// Vínculos en el correo nuevo:
// - las direcciones web y de correo que se escriben o se pegan se convierten solas en vínculos
//   (al pulsar espacio, Intro o puntuación, y al pegar);
// - botón «Vínculo», Ctrl+Alt+K o botón derecho: insertar, cambiar o quitar un vínculo a mano.

// http(s)://…, www.… o usuario@dominio; sin la puntuación final («.», «,», «)»…)
const LINK_RE = /\b(?:https?:\/\/[^\s<>"]+|www\.[^\s<>"]+\.[^\s<>"]+|[\w.+-]+@[\w-]+(?:\.[\w-]+)+)/gi;
const LINK_TRAIL = /[.,;:!?'"»)\]}]+$/;
const LINK_ANY = new RegExp(LINK_RE.source, 'i');

/** Dirección completa para el href: https:// o mailto: si faltan. */
function linkHref(t) {
  t = t.trim();
  if (/^(https?|mailto|tel|ftp|file):/i.test(t)) return t;
  if (/^[^\s/@]+@[^\s/@]+\.[^\s/@]+$/.test(t)) return 'mailto:' + t;
  return 'https://' + t.replace(/^\/+/, '');
}

/** Convierte en vínculo las direcciones del texto que aún no lo son. `atCaret`: también la que acaba justo en el cursor. */
function autoLink(atCaret) {
  const sel = getSelection();
  const caret = sel.rangeCount ? sel.getRangeAt(0) : null;
  const walker = document.createTreeWalker(editor, NodeFilter.SHOW_TEXT, {
    acceptNode: (n) => (n.parentElement.closest('a, code, pre, [contenteditable="false"], style, script') ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT),
  });
  const nodes = [];
  for (let n = walker.nextNode(); n; n = walker.nextNode()) if (LINK_ANY.test(n.data)) nodes.push(n);
  for (const node of nodes) {
    let n = node;
    LINK_RE.lastIndex = 0;
    let m;
    while ((m = LINK_RE.exec(n.data))) {
      const word = m[0].replace(LINK_TRAIL, '');
      const start = m.index, end = start + word.length;
      // Lo que se está escribiendo todavía (termina en el cursor): esperar al espacio
      if (!atCaret && caret && caret.collapsed && caret.startContainer === n && caret.startOffset === end) continue;
      if (word.length < 5) continue;
      const rest = n.splitText(end);
      const mid = n.splitText(start);
      const a = document.createElement('a');
      a.href = linkHref(word);
      mid.parentNode.replaceChild(a, mid);
      a.appendChild(mid);
      n = rest;
      LINK_RE.lastIndex = 0;
    }
  }
}

function setupLinks() {
  editor.addEventListener('keyup', (e) => { if (/^[ ,;:!?)\]]$|^Enter$/.test(e.key)) autoLink(false); });
  editor.addEventListener('paste', () => setTimeout(() => autoLink(true), 0));
  // Ctrl + clic en un vínculo del borrador: abrirlo en el navegador
  editor.addEventListener('click', (e) => {
    const a = e.target.closest('a[href]');
    if (a && (e.ctrlKey || e.metaKey)) { e.preventDefault(); invoke('open_url', { url: a.href }).catch(() => {}); }
  });
}

/** Vínculo en el que está el cursor (o la selección), si lo hay. */
function linkAtSelection() {
  const sel = getSelection();
  if (!sel.rangeCount) return null;
  const n = sel.getRangeAt(0).commonAncestorContainer;
  const el = n.nodeType === 1 ? n : n.parentElement;
  const a = el?.closest('a[href]');
  return a && editor.contains(a) ? a : null;
}

function removeLink(a) {
  a.replaceWith(...a.childNodes);
}

/** Diálogo para insertar o cambiar un vínculo donde está el cursor. */
function showLinkDialog() {
  const sel = getSelection();
  const range = sel.rangeCount && editor.contains(sel.getRangeAt(0).commonAncestorContainer) ? sel.getRangeAt(0).cloneRange() : null;
  const cur = linkAtSelection();
  const selText = cur ? cur.textContent : range ? range.toString() : '';
  const href = cur ? cur.getAttribute('href').replace(/^mailto:/i, '') : /^\S+$/.test(selText) && LINK_ANY.test(selText) ? selText : '';
  const buttons = [
    {
      label: cur ? 'Aceptar' : 'Insertar', primary: true, onClick: (close, btn, ov) => {
        const url = $('#lnUrl', ov).value.trim();
        const text = $('#lnText', ov).value.trim() || url;
        if (!url) { $('#lnErr', ov).textContent = 'Escriba la dirección.'; return; }
        close(true);
        editor.focus();
        if (cur) {
          cur.href = linkHref(url);
          if (text !== cur.textContent) cur.textContent = text;
          return;
        }
        const s = getSelection();
        s.removeAllRanges();
        if (range) s.addRange(range);
        else { const r = document.createRange(); r.selectNodeContents(editor); r.collapse(false); s.addRange(r); }
        if (range && !range.collapsed && text === selText) document.execCommand('createLink', false, linkHref(url));
        else document.execCommand('insertHTML', false, `<a href="${esc(linkHref(url))}">${esc(text)}</a>&nbsp;`);
      },
    },
  ];
  if (cur) buttons.push({ label: 'Quitar vínculo', onClick: (close) => { close(false); removeLink(cur); editor.focus(); } });
  buttons.push({ label: 'Cancelar', value: false });
  dialog(cur ? 'Modificar vínculo' : 'Insertar vínculo', `
    <div class="field"><label>Texto que se muestra</label><input type="text" id="lnText" value="${esc(selText)}" placeholder="Vacío = la dirección"></div>
    <div class="field"><label>Dirección (web o correo)</label><input type="text" id="lnUrl" value="${esc(href)}" placeholder="https://www.ejemplo.com  o  nombre@ejemplo.com"></div>
    <div class="err-text" id="lnErr"></div>`, buttons, 460);
  const ov = $$('.overlay').pop();
  // después del foco que pone el propio diálogo
  setTimeout(() => { const f = $(selText && !href ? '#lnUrl' : '#lnText', ov); f.focus(); f.select(); }, 60);
}

/** Opciones del botón derecho del editor. */
function linkMenuItems(e) {
  const a = (e?.target.closest?.('a[href]') && editor.contains(e.target) ? e.target.closest('a[href]') : null) || linkAtSelection();
  if (a && !linkAtSelection()) { const r = document.createRange(); r.selectNodeContents(a); getSelection().removeAllRanges(); getSelection().addRange(r); }
  const items = [{ icon: 'link', label: a ? 'Modificar vínculo…' : 'Insertar vínculo…', action: () => showLinkDialog() }];
  if (a) {
    items.push({ icon: 'external', label: 'Abrir vínculo', action: () => invoke('open_url', { url: a.href }).catch(() => {}) });
    items.push({ icon: 'none', label: 'Quitar vínculo', action: () => removeLink(a) });
  }
  return items;
}
