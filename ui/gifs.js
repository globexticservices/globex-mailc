// GIF animados en el correo nuevo: botón derecho en el texto (o botón «GIF» de la cinta) →
// buscar en GIPHY → clic en un GIF para insertarlo donde estaba el cursor. Se inserta incrustado
// en el mensaje (no como enlace), así que el destinatario lo ve aunque bloquee las imágenes externas.

const GIPHY_KEYS_URL = 'https://developers.giphy.com/dashboard/';

/** Posición del cursor en el editor, para insertar ahí al volver del diálogo. */
let gifRange = null;
function saveEditorRange() {
  const sel = getSelection();
  gifRange = sel.rangeCount && editor.contains(sel.getRangeAt(0).commonAncestorContainer) ? sel.getRangeAt(0).cloneRange() : null;
}

function insertGif(dataUrl, gif) {
  editor.focus();
  const sel = getSelection();
  sel.removeAllRanges();
  if (gifRange) sel.addRange(gifRange);
  else { const r = document.createRange(); r.selectNodeContents(editor); r.collapse(false); sel.addRange(r); }
  // Tamaño razonable para un correo: como mucho 320 px de ancho
  const w = gif.width ? Math.min(gif.width, 320) : 320;
  document.execCommand('insertHTML', false, `<img src="${dataUrl}" alt="${esc(gif.title || 'GIF animado')}" width="${w}" style="max-width:100%;height:auto">&nbsp;`);
}

// Favoritos y recientes: se guardan en este equipo (los datos del GIF, no la imagen).
const GIF_MAX_RECENT = 40, GIF_MAX_FAV = 300;
const gifList = (k) => { try { return JSON.parse(localStorage.getItem(k) || '[]'); } catch { return []; } };
const gifSave = (k, l) => localStorage.setItem(k, JSON.stringify(l));
const gifSlim = (g) => ({ id: g.id, title: g.title || '', preview: g.preview, url: g.url, width: g.width || 0, height: g.height || 0 });
const gifIsFav = (id) => gifList('gifFav').some((g) => g.id === id);
function gifToggleFav(g) {
  const l = gifList('gifFav');
  const i = l.findIndex((x) => x.id === g.id);
  if (i >= 0) l.splice(i, 1); else l.unshift(gifSlim(g));
  gifSave('gifFav', l.slice(0, GIF_MAX_FAV));
  return i < 0;
}
function gifAddRecent(g) {
  gifSave('gifRecent', [gifSlim(g), ...gifList('gifRecent').filter((x) => x.id !== g.id)].slice(0, GIF_MAX_RECENT));
}

/** Diálogo de búsqueda de GIF, con pestañas de recientes y favoritos. */
async function showGifPicker() {
  saveEditorRange();
  const hasKey = await invoke('gif_key_status').catch(() => false);
  if (!hasKey && !(await askGiphyKey())) return;
  const G = { tab: 'search', query: '', offset: 0, more: false, items: [], busy: false };
  const p = dialog('Insertar GIF animado', `
    <div class="gif-top"><input type="search" id="gifQ" placeholder="Buscar GIF (por ejemplo: gracias, feliz navidad, ok)…" autocomplete="off" spellcheck="false">
      <button class="btn primary" id="gifGo">Buscar</button></div>
    <div class="gif-tabs"><button data-gt="search" class="active">${icon('search')}<span>Populares y búsqueda</span></button>
      <button data-gt="recent">${icon('clock')}<span>Recientes</span><i></i></button>
      <button data-gt="fav">${icon('starfill')}<span>Favoritos</span><i></i></button></div>
    <div class="gif-grid" id="gifGrid"></div>
    <div class="gif-foot"><button class="btn hidden" id="gifMore">Ver más</button><span class="gif-tip">Pulse la estrella de un GIF para guardarlo en favoritos.</span><span class="spacer"></span>
      <span class="gif-by" title="Resultados de GIPHY">Con la tecnología de <b>GIPHY</b></span></div>`,
  [{ label: 'Cerrar', value: null }], 760);
  const ov = $$('.overlay').pop();
  const grid = $('#gifGrid', ov);
  const shown = () => (G.tab === 'recent' ? gifList('gifRecent') : G.tab === 'fav' ? gifList('gifFav') : G.items);
  const counts = () => {
    $('[data-gt="recent"] i', ov).textContent = gifList('gifRecent').length || '';
    $('[data-gt="fav"] i', ov).textContent = gifList('gifFav').length || '';
  };
  const render = () => {
    const list = shown();
    const fav = new Set(gifList('gifFav').map((g) => g.id));
    $$('.gif-tabs button', ov).forEach((b) => b.classList.toggle('active', b.dataset.gt === G.tab));
    counts();
    const empty = G.tab === 'recent' ? 'Todavía no ha insertado ningún GIF.'
      : G.tab === 'fav' ? 'No tiene GIF favoritos. Pulse la estrella de cualquier GIF para guardarlo aquí.'
      : G.busy ? 'Buscando…' : 'No se ha encontrado ningún GIF. Pruebe con otras palabras.';
    grid.innerHTML = list.length
      ? list.map((g, i) => `<div class="gif-it" data-i="${i}" role="button" tabindex="0" title="${esc(g.title || 'GIF')}"><img src="${esc(g.preview)}" alt="" loading="lazy">
          <button class="gif-star ${fav.has(g.id) ? 'on' : ''}" data-star="${i}" title="${fav.has(g.id) ? 'Quitar de favoritos' : 'Agregar a favoritos'}">${icon(fav.has(g.id) ? 'starfill' : 'star')}</button></div>`).join('')
      : `<div class="gif-empty">${empty}</div>`;
    $('#gifMore', ov).classList.toggle('hidden', !(G.tab === 'search' && G.more));
  };
  $('.gif-tabs', ov).addEventListener('click', (e) => {
    const b = e.target.closest('[data-gt]');
    if (b) { G.tab = b.dataset.gt; render(); }
  });
  const load = async (append) => {
    if (G.busy) return;
    G.busy = true;
    if (!append) { G.items = []; G.offset = 0; render(); }
    try {
      const r = await invoke('gif_search', { query: G.query, offset: G.offset });
      G.items = append ? G.items.concat(r.items) : r.items;
      G.offset += r.items.length;
      G.more = r.more;
    } catch (e) {
      G.busy = false;
      grid.innerHTML = `<div class="gif-empty err">${esc(String(e))}</div>`;
      if (/clave/i.test(String(e)) && !/límite/i.test(String(e))) {
        grid.insertAdjacentHTML('beforeend', `<div class="gif-empty"><button class="btn" id="gifKey">Cambiar la clave de GIPHY…</button></div>`);
        $('#gifKey', ov).addEventListener('click', async () => { if (await askGiphyKey()) load(false); });
      }
      return;
    }
    G.busy = false;
    render();
  };
  const go = () => { G.query = $('#gifQ', ov).value.trim(); G.tab = 'search'; load(false); };
  $('#gifGo', ov).addEventListener('click', go);
  $('#gifQ', ov).addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); go(); } });
  $('#gifMore', ov).addEventListener('click', () => load(true));
  const pick = async (b) => {
    if (!b || b.classList.contains('loading')) return;
    const g = shown()[+b.dataset.i];
    if (!g) return;
    b.classList.add('loading');
    try {
      const data = await invoke('gif_fetch', { url: g.url });
      gifAddRecent(g);
      ov._close(null);
      insertGif(data, g);
    } catch (err) { b.classList.remove('loading'); toast(String(err), true); }
  };
  grid.addEventListener('click', (e) => {
    const s = e.target.closest('[data-star]');
    if (s) {
      e.stopPropagation();
      const g = shown()[+s.dataset.star];
      if (!g) return;
      const on = gifToggleFav(g);
      toast(on ? 'GIF agregado a favoritos.' : 'GIF quitado de favoritos.');
      return render();
    }
    pick(e.target.closest('.gif-it'));
  });
  grid.addEventListener('keydown', (e) => { if (e.key === 'Enter' && e.target.matches('.gif-it')) { e.preventDefault(); pick(e.target); } });
  setTimeout(() => $('#gifQ', ov).focus(), 30);
  counts();
  load(false); // lo más popular mientras se escribe
  return p;
}

/** Pide la clave de GIPHY (gratuita). Devuelve true si se guardó. */
async function askGiphyKey() {
  let ok = false;
  const p = dialog('Clave de GIPHY', `
    <p>Los GIF se buscan en <b>GIPHY</b>, que pide una clave gratuita:</p>
    <ol class="gif-steps"><li>Entre en <a href="${GIPHY_KEYS_URL}">developers.giphy.com</a> y cree una cuenta (gratis).</li>
      <li>Pulse <b>Create an API Key</b>, elija <b>API</b> y póngale un nombre (por ejemplo, Globex MailC).</li>
      <li>Copie la clave y péguela aquí.</li></ol>
    <div class="field"><label>Clave de la API de GIPHY</label><input type="text" id="gkKey" autocomplete="off" spellcheck="false" placeholder="Pegue aquí la clave"></div>
    <p class="hint">Se guarda cifrada en este equipo. A GIPHY solo se le envía el texto que busque. La clave de pruebas permite unas 100 búsquedas por hora.</p>`,
  [{ label: 'Guardar', primary: true, onClick: async (close, btn, ov) => {
    const k = $('#gkKey', ov).value.trim();
    if (!k) return toast('Pegue la clave de GIPHY.', true);
    await invoke('gif_set_key', { key: k }).then(() => { ok = true; close(true); }).catch((e) => toast(String(e), true));
  } }, { label: 'Cancelar', value: false }], 520);
  const ov = $$('.overlay').pop();
  $('a', ov).addEventListener('click', (e) => { e.preventDefault(); invoke('open_url', { url: GIPHY_KEYS_URL }).catch((x) => toast(String(x), true)); });
  setTimeout(() => $('#gkKey', ov).focus(), 30);
  await p;
  return ok;
}

/** Botón derecho en el texto del mensaje: sugerencias de ortografía, GIF, portapapeles y opciones de escritura.
 *  Ctrl + botón derecho: el menú de Windows. */
async function editorContextMenu(e) {
  if (e.ctrlKey) return;
  e.preventDefault();
  const imgItems = typeof imageMenuItems === 'function' ? imageMenuItems(e) : [];
  const spellItems = imgItems.length ? [] : typeof spellMenuItems === 'function' ? await spellMenuItems(e) : [];
  saveEditorRange();
  const hasSel = !getSelection().isCollapsed;
  const paste = async (plain) => {
    editor.focus();
    try {
      if (!plain && navigator.clipboard.read) {
        for (const item of await navigator.clipboard.read()) {
          if (item.types.includes('text/html')) {
            document.execCommand('insertHTML', false, await (await item.getType('text/html')).text());
            return;
          }
        }
      }
      document.execCommand('insertText', false, await navigator.clipboard.readText());
    } catch { toast('No se puede pegar desde aquí: use Ctrl+V.', true); }
  };
  showMenu(e.clientX, e.clientY, [
    ...imgItems,
    ...spellItems,
    { icon: 'sparkle', label: 'Insertar GIF animado…', action: () => showGifPicker() },
    ...(typeof linkMenuItems === 'function' ? linkMenuItems(e) : []),
    '-',
    { icon: 'none', label: 'Cortar', disabled: !hasSel, action: () => { editor.focus(); document.execCommand('cut'); } },
    { icon: 'none', label: 'Copiar', disabled: !hasSel, action: () => { editor.focus(); document.execCommand('copy'); } },
    { icon: 'none', label: 'Pegar', action: () => paste(false) },
    { icon: 'none', label: 'Pegar solo el texto', action: () => paste(true) },
    { icon: 'none', label: 'Seleccionar todo', action: () => { editor.focus(); document.execCommand('selectAll'); } },
    '-',
    ...(typeof writingToggleItems === 'function' ? writingToggleItems() : []),
  ]);
}
