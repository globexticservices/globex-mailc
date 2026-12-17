// Ayudas al escribir en el editor del correo:
//  - Corrector ortográfico (el de Windows, en español): subraya en rojo las palabras mal escritas
//    y, con el botón derecho sobre una, ofrece sugerencias, «Ignorar» y «Agregar al diccionario».
//  - Emoticonos: al escribir «:)», «;)», «:D», «<3»… seguido de espacio o Intro, se cambian por su emoji.
// Las dos se activan o desactivan en Configuración → Escritura (o en el menú del botón derecho).
// Todo se hace en este equipo: no se envía texto a ningún sitio.

const WR = {
  spell: localStorage.getItem('spellCheck') !== '0',
  emoji: localStorage.getItem('autoEmoji') !== '0',
  known: new Map(), // palabra → true (bien) / false (mal)
  ignored: new Set(JSON.parse(localStorage.getItem('spellIgnore') || '[]')),
  timer: null,
  busy: false,
  ok: true, // el corrector de Windows responde
};

// ---------------------------------------------------------------- emoticonos
const EMOTICONS = [
  [':-)', '🙂'], [':)', '🙂'], ['(:', '🙂'], ['=)', '🙂'],
  [':-D', '😃'], [':D', '😃'], ['=D', '😃'], ['xD', '😆'], ['XD', '😆'],
  [';-)', '😉'], [';)', '😉'],
  [':-(', '🙁'], [':(', '🙁'], ['=(', '🙁'],
  [":'(", '😢'], [":'-(", '😢'],
  [':-P', '😛'], [':P', '😛'], [':-p', '😛'], [':p', '😛'], [';P', '😜'], [';p', '😜'],
  [':-O', '😮'], [':O', '😮'], [':-o', '😮'], [':o', '😮'],
  [':-*', '😘'], [':*', '😘'],
  [':-|', '😐'], [':|', '😐'],
  [':-/', '😕'], [':/', '😕'], [':-\\', '😕'], [':\\', '😕'],
  [':-S', '😖'], [':S', '😖'], [':-s', '😖'], [':s', '😖'],
  [':$', '😳'], [':-$', '😳'],
  ['B-)', '😎'], ['8-)', '😎'],
  ['O:-)', '😇'], ['O:)', '😇'], ['0:)', '😇'],
  ['>:(', '😠'], ['>:-(', '😠'], [':@', '😡'], [':-@', '😡'],
  ['^^', '😊'], ['^_^', '😊'], ['-_-', '😑'], ['o.O', '😳'], ['O.o', '😳'],
  ['<3', '❤️'], ['</3', '💔'],
  ['(y)', '👍'], ['(Y)', '👍'], ['(n)', '👎'], ['(N)', '👎'], ['(ok)', '👌'], ['(OK)', '👌'],
  [':-3', '😺'], [':3', '😺'], ['\\o/', '🙌'],
];
const EMO_MAP = new Map(EMOTICONS);

/** Si justo antes del cursor hay un emoticono suelto (precedido de espacio o inicio), lo cambia por su emoji. */
function replaceEmoticon(after) {
  const sel = getSelection();
  if (!sel.rangeCount || !sel.isCollapsed) return false;
  let node = sel.anchorNode, off = sel.anchorOffset;
  if (node && node.nodeType === 1 && off > 0 && node.childNodes[off - 1]?.nodeType === 3) { node = node.childNodes[off - 1]; off = node.data.length; }
  if (!node || node.nodeType !== 3 || !editor.contains(node)) return false;
  const before = node.data.slice(0, off);
  const m = before.match(/(^|[\s\u00a0])(\S{2,5})$/);
  if (!m) return false;
  const emo = EMO_MAP.get(m[2]);
  if (!emo) return false;
  const r = document.createRange();
  r.setStart(node, off - m[2].length);
  r.setEnd(node, off);
  sel.removeAllRanges();
  sel.addRange(r);
  document.execCommand('insertText', false, emo + after); // Ctrl+Z lo deshace
  return true;
}

function emojiKeydown(e) {
  if (!WR.emoji || e.ctrlKey || e.altKey || e.metaKey || e.isComposing) return;
  if (e.key === ' ') { if (replaceEmoticon(' ')) e.preventDefault(); }
  else if (e.key === 'Enter' || e.key === 'Tab') replaceEmoticon(''); // el Intro sigue su curso
}

// ---------------------------------------------------------------- corrector ortográfico
const WORD_RE = /[\p{L}][\p{L}\p{M}'’]*/gu;

/** Palabras del editor que hay que revisar, con su posición. Se saltan direcciones, enlaces, siglas y palabras con cifras. */
function spellWords() {
  const out = [];
  const walker = document.createTreeWalker(editor, NodeFilter.SHOW_TEXT, {
    acceptNode: (n) => (n.parentElement.closest('a, code, pre, [contenteditable="false"], .sig') ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT),
  });
  const sel = getSelection();
  const caretNode = sel.rangeCount && sel.isCollapsed ? sel.anchorNode : null, caretOff = sel.anchorOffset;
  for (let n = walker.nextNode(); n && out.length < 6000; n = walker.nextNode()) {
    const text = n.data;
    // Trozos sin espacios: si parecen dirección de correo, web o ruta, se saltan enteros
    for (const tok of text.matchAll(/[^\s\u00a0]+/g)) {
      if (/@|:\/\/|^www\.|\\|\.[a-z]{2,4}\//i.test(tok[0]) || /\d/.test(tok[0])) continue;
      for (const w of tok[0].matchAll(WORD_RE)) {
        let word = w[0].replace(/['’]+$/, '');
        const start = tok.index + w.index, end = start + word.length;
        if (word.length < 2 || (word.length > 1 && word === word.toUpperCase())) continue; // siglas
        if (n === caretNode && caretOff >= start && caretOff <= end) continue; // la que se está escribiendo
        out.push({ node: n, start, end, word });
      }
    }
  }
  return out;
}

async function spellRun() {
  if (!WR.spell || !WR.ok || !window.CSS?.highlights) return;
  if (WR.busy) { spellSchedule(); return; }
  WR.busy = true;
  try {
    const words = spellWords();
    const unknown = [...new Set(words.map((w) => w.word).filter((w) => !WR.known.has(w)))];
    if (unknown.length) {
      const bad = new Set(await invoke('spell_check', { words: unknown }));
      unknown.forEach((w) => WR.known.set(w, !bad.has(w)));
    }
    const ranges = [];
    for (const w of words) {
      if (WR.known.get(w.word) !== false || WR.ignored.has(w.word.toLowerCase()) || !w.node.isConnected) continue;
      if (w.end > w.node.data.length || w.node.data.slice(w.start, w.end) !== w.word) continue; // cambió mientras tanto
      const r = new Range();
      r.setStart(w.node, w.start);
      r.setEnd(w.node, w.end);
      ranges.push(r);
    }
    CSS.highlights.set('spell-err', new Highlight(...ranges));
  } catch (e) {
    WR.ok = false;
    console.warn('Corrector ortográfico no disponible:', e);
  } finally { WR.busy = false; }
}

function spellSchedule(ms = 500) {
  clearTimeout(WR.timer);
  WR.timer = setTimeout(spellRun, ms);
}

function spellClear() { window.CSS?.highlights?.delete('spell-err'); }

/** Palabra subrayada en la posición del ratón: { range, word } o null. */
function misspelledAt(x, y) {
  const hl = window.CSS?.highlights?.get('spell-err');
  if (!hl || !WR.spell) return null;
  const p = document.caretRangeFromPoint(x, y);
  if (!p) return null;
  for (const r of hl) {
    if (r.startContainer === p.startContainer && p.startOffset >= r.startOffset && p.startOffset <= r.endOffset) {
      return { range: r, word: r.toString() };
    }
  }
  return null;
}

function replaceRange(range, text) {
  editor.focus();
  const sel = getSelection();
  sel.removeAllRanges();
  sel.addRange(range);
  document.execCommand('insertText', false, text);
  spellSchedule(50);
}

/** Entradas de ortografía para el menú del botón derecho (sugerencias, ignorar, agregar). */
async function spellMenuItems(e) {
  const hit = misspelledAt(e.clientX, e.clientY);
  if (!hit) return [];
  const sugg = await invoke('spell_suggest', { word: hit.word }).catch(() => []);
  const range = hit.range.cloneRange();
  const items = sugg.length
    ? sugg.slice(0, 6).map((s) => ({ icon: 'none', label: s, bold: true, action: () => replaceRange(range, s) }))
    : [{ icon: 'none', label: '(sin sugerencias)', disabled: true, action: () => {} }];
  items.push(
    { icon: 'none', label: 'Ignorar todo', action: () => {
      WR.ignored.add(hit.word.toLowerCase());
      localStorage.setItem('spellIgnore', JSON.stringify([...WR.ignored].slice(-2000)));
      spellRun();
    } },
    { icon: 'none', label: 'Agregar al diccionario', action: async () => {
      await invoke('spell_add', { word: hit.word }).catch((x) => toast(String(x), true));
      WR.known.set(hit.word, true);
      spellRun();
    } },
    '-',
  );
  return items;
}

/** Opciones de escritura para el final del menú del botón derecho. */
function writingToggleItems() {
  return [
    { icon: WR.spell ? 'check' : 'none', label: 'Revisar la ortografía mientras escribo', action: () => setWriting('spell', !WR.spell) },
    { icon: WR.emoji ? 'check' : 'none', label: 'Cambiar emoticonos por emojis :) → 🙂', action: () => setWriting('emoji', !WR.emoji) },
  ];
}

function setWriting(what, on) {
  WR[what] = on;
  localStorage.setItem(what === 'spell' ? 'spellCheck' : 'autoEmoji', on ? '1' : '0');
  if (what === 'spell') on ? spellRun() : spellClear();
}

function setupWriting() {
  editor.spellcheck = false; // el subrayado lo pone este corrector, no el del navegador
  editor.addEventListener('keydown', emojiKeydown);
  editor.addEventListener('input', () => spellSchedule());
  editor.addEventListener('focusout', () => spellSchedule(50));
  // Al pulsar espacio o puntuación, revisar enseguida la palabra que se acaba de terminar
  editor.addEventListener('keyup', (e) => { if (/^[ .,;:!?)\]]$|^Enter$/.test(e.key)) spellSchedule(150); });
  addEventListener('storage', (e) => {
    if (e.key === 'spellCheck') setWriting('spell', e.newValue !== '0');
    if (e.key === 'autoEmoji') WR.emoji = e.newValue !== '0';
  });
  spellSchedule(800);
}
