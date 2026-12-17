// Redimensionar imágenes en el editor (pegadas, arrastradas o GIF): al pulsar una imagen aparece un
// marco con tiradores en las esquinas; arrastrando se cambia el tamaño sin deformarla. También con
// el botón derecho (25 %, 50 %, 75 %, tamaño original, ajustar al ancho) y con Supr para quitarla.
// El tamaño se guarda en los atributos width/height (los respetan Outlook y el resto de programas).

const IMG = { sel: null, box: null, drag: null };

function imgSetWidth(img, w) {
  const nat = img.naturalWidth || img.width || 1;
  const ratio = (img.naturalHeight || img.height || 1) / nat;
  w = Math.max(16, Math.round(w));
  img.setAttribute('width', w);
  img.setAttribute('height', Math.round(w * ratio));
  img.style.width = w + 'px';
  img.style.height = 'auto';
  img.style.maxWidth = '';
  imgPlace();
}

/** Ancho disponible en el editor (para «Ajustar al ancho» y como tope al arrastrar). */
function imgMaxWidth() {
  const cs = getComputedStyle(editor);
  return editor.clientWidth - parseFloat(cs.paddingLeft || 0) - parseFloat(cs.paddingRight || 0) - 4;
}

function imgPlace() {
  const img = IMG.sel, box = IMG.box;
  if (!img || !box) return;
  if (!img.isConnected) return imgDeselect();
  const r = img.getBoundingClientRect();
  Object.assign(box.style, { left: r.left + 'px', top: r.top + 'px', width: r.width + 'px', height: r.height + 'px' });
  box.querySelector('.img-size').textContent = `${Math.round(r.width)} × ${Math.round(r.height)}`;
}

function imgSelect(img) {
  if (IMG.sel === img) return;
  imgDeselect();
  IMG.sel = img;
  img.classList.add('img-on');
  const box = document.createElement('div');
  box.className = 'img-box';
  box.innerHTML = ['nw', 'ne', 'sw', 'se'].map((c) => `<span class="img-h ${c}" data-h="${c}"></span>`).join('') + '<span class="img-size"></span>';
  document.body.appendChild(box);
  IMG.box = box;
  box.addEventListener('mousedown', imgDragStart);
  imgPlace();
}

function imgDeselect() {
  IMG.sel?.classList.remove('img-on');
  IMG.box?.remove();
  IMG.sel = IMG.box = null;
}

function imgDragStart(e) {
  const h = e.target.closest('[data-h]');
  if (!h || !IMG.sel) return;
  e.preventDefault();
  e.stopPropagation();
  const r = IMG.sel.getBoundingClientRect();
  // Tirador de la izquierda: arrastrar hacia la izquierda agranda
  IMG.drag = { x: e.clientX, w: r.width, dir: h.dataset.h.endsWith('w') ? -1 : 1 };
  document.body.classList.add('img-resizing');
}

document.addEventListener('mousemove', (e) => {
  if (!IMG.drag || !IMG.sel) return;
  const d = IMG.drag;
  imgSetWidth(IMG.sel, Math.min(imgMaxWidth(), d.w + (e.clientX - d.x) * d.dir));
});
document.addEventListener('mouseup', () => {
  if (!IMG.drag) return;
  IMG.drag = null;
  document.body.classList.remove('img-resizing');
});

function setupImageResize() {
  // El navegador ya no pone sus propios tiradores (no funcionan en WebView2)
  try { document.execCommand('enableObjectResizing', false, false); } catch { /* no disponible */ }
  editor.addEventListener('mousedown', (e) => {
    if (e.target.tagName === 'IMG') imgSelect(e.target); else imgDeselect();
  });
  editor.addEventListener('keydown', (e) => {
    if (!IMG.sel) return;
    if (e.key === 'Delete' || e.key === 'Backspace') { e.preventDefault(); const img = IMG.sel; imgDeselect(); img.remove(); editor.dispatchEvent(new Event('input')); return; }
    if (e.key === 'Escape') return imgDeselect();
    imgDeselect();
  });
  editor.addEventListener('input', () => requestAnimationFrame(imgPlace));
  editor.addEventListener('scroll', imgPlace);
  window.addEventListener('scroll', imgPlace, true);
  window.addEventListener('resize', imgPlace);
  // Las imágenes pegadas muy grandes se ajustan al ancho del editor (se pueden agrandar después)
  editor.addEventListener('paste', () => setTimeout(() => {
    $$('img', editor).filter((i) => !i.hasAttribute('width')).forEach((i) => {
      const fit = () => { if (i.naturalWidth > imgMaxWidth()) imgSetWidth(i, imgMaxWidth()); };
      if (i.complete) fit(); else i.addEventListener('load', fit, { once: true });
    });
  }, 0));
}

/** Opciones del menú del botón derecho sobre una imagen. */
function imageMenuItems(e) {
  const img = e.target.closest?.('img');
  if (!img || !editor.contains(img)) return [];
  imgSelect(img);
  const nat = img.naturalWidth || img.width;
  const pct = (p) => ({ icon: 'none', label: `${p} %`, action: () => imgSetWidth(img, Math.min(nat * p / 100, Math.max(imgMaxWidth(), 16))) });
  return [
    { icon: 'none', label: `Tamaño de la imagen (ahora ${Math.round(img.getBoundingClientRect().width)} px; original ${nat} px)`, disabled: true },
    pct(25), pct(50), pct(75),
    { icon: 'none', label: 'Tamaño original (100 %)', action: () => imgSetWidth(img, nat) },
    { icon: 'none', label: 'Ajustar al ancho del mensaje', action: () => imgSetWidth(img, imgMaxWidth()) },
    { icon: 'trash', label: 'Quitar la imagen', action: () => { imgDeselect(); img.remove(); } },
    '-',
  ];
}
