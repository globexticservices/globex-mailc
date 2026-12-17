// Orden de la lista de mensajes (por fecha, remitente, asunto, tamaño…). Se recuerda por carpeta,
// como en Outlook. La caché local ordena (SQLite); los resultados de búsqueda se ordenan aquí.

const SORT_FIELDS = {
  date: { label: 'Fecha', def: 'desc', dirs: { desc: 'Más recientes primero', asc: 'Más antiguos primero' } },
  from: { label: 'De', def: 'asc', dirs: { asc: 'De la A a la Z', desc: 'De la Z a la A' } },
  to: { label: 'Para', def: 'asc', dirs: { asc: 'De la A a la Z', desc: 'De la Z a la A' } },
  subject: { label: 'Asunto', def: 'asc', dirs: { asc: 'De la A a la Z', desc: 'De la Z a la A' } },
  size: { label: 'Tamaño', def: 'desc', dirs: { desc: 'Más grandes primero', asc: 'Más pequeños primero' } },
  importance: { label: 'Importancia', def: 'desc', dirs: { desc: 'Alta primero', asc: 'Baja primero' } },
  flagged: { label: 'Marca', def: 'desc', dirs: { desc: 'Marcados primero', asc: 'Sin marcar primero' } },
  attachments: { label: 'Datos adjuntos', def: 'desc', dirs: { desc: 'Con adjuntos primero', asc: 'Sin adjuntos primero' } },
  unread: { label: 'Leído / No leído', def: 'desc', dirs: { desc: 'No leídos primero', asc: 'Leídos primero' } },
};
const DEFAULT_SORT = { by: 'date', dir: 'desc' };
/** Carpetas de mensajes propios (el remitente es uno mismo): se muestra y se ordena por destinatario. */
const OUTGOING_KINDS = ['sent', 'drafts', 'outbox'];
const isOutgoingFolder = (acc, fid) => OUTGOING_KINDS.includes(folderOf(acc, fid)?.kind);
/** El mensaje está en Enviados, Borradores o Bandeja de salida (también en resultados de búsqueda). */
const isOutgoingMsg = (m) => (m.folder_id ? isOutgoingFolder(S.cur?.acc, m.folder_id) : OUTGOING_KINDS.includes(S.cur?.kind));
/** En las carpetas de mensajes propios, «De» no tiene sentido: se usa «Para». */
const outgoingView = () => !S.search && S.cur && OUTGOING_KINDS.includes(S.cur.kind);
let folderSorts = JSON.parse(localStorage.getItem('sorts') || '{}');

function sortFor(acc, fid) {
  const s = folderSorts[`${acc}|${fid}`];
  if (s && SORT_FIELDS[s.by]) return s.by === 'from' && isOutgoingFolder(acc, fid) ? { ...s, by: 'to' } : s;
  // Cada carpeta tiene su propio orden; si no se ha elegido ninguno, por fecha
  return { ...DEFAULT_SORT };
}

function setSort(by, dir) {
  if (!S.cur) return;
  const s = { by, dir: dir || SORT_FIELDS[by].def };
  S.sort = s;
  const key = `${S.cur.acc}|${S.cur.folder}`;
  if (s.by === DEFAULT_SORT.by && s.dir === DEFAULT_SORT.dir) delete folderSorts[key]; else folderSorts[key] = s;
  localStorage.setItem('sorts', JSON.stringify(folderSorts));
  renderSortButton();
  if (S.search) { sortClientSide(S.items); renderList(); } else loadList(true);
}

function renderSortButton() {
  const b = $('#sortBtn');
  if (!b) return;
  const s = S.sort || DEFAULT_SORT;
  b.innerHTML = `<span>${SORT_FIELDS[s.by].label}</span>${icon(s.dir === 'asc' ? 'arrowup' : 'arrowdown')}`;
  b.title = `Ordenado por ${SORT_FIELDS[s.by].label.toLowerCase()}: ${SORT_FIELDS[s.by].dirs[s.dir].toLowerCase()}. Clic para cambiar.`;
}

function showSortMenu(e) {
  const s = S.sort || DEFAULT_SORT;
  const r = e.currentTarget.getBoundingClientRect();
  const fields = Object.entries(SORT_FIELDS).filter(([k]) => !(outgoingView() && k === 'from'));
  showMenu(r.left, r.bottom + 4, [
    ...fields.map(([k, f]) => ({ icon: s.by === k ? 'check' : 'none', label: f.label, action: () => setSort(k) })),
    '-',
    ...Object.entries(SORT_FIELDS[s.by].dirs).map(([d, l]) => ({ icon: s.dir === d ? 'check' : 'none', label: l, action: () => setSort(s.by, d) })),
    '-',
    { icon: prefs.grouping ? 'check' : 'none', label: 'Mostrar en grupos', action: () => command('toggleGroup') },
  ]);
}

/** Asunto sin «RE:», «RV:», «FW:»… (igual que en la caché). */
function subjectKey(s) {
  let t = (s || '').trim();
  for (;;) {
    const m = t.match(/^(re|rv|fw|fwd|reenv|aw|wg|tr|res|enc):\s*/i);
    if (!m) return t;
    t = t.slice(m[0].length);
  }
}

function sizeBucket(n) {
  if (!n) return 'Tamaño desconocido';
  if (n > 5 * 1048576) return 'Enorme (más de 5 MB)';
  if (n > 1048576) return 'Muy grande (1 – 5 MB)';
  if (n > 102400) return 'Grande (100 KB – 1 MB)';
  if (n > 25600) return 'Mediano (25 – 100 KB)';
  if (n > 10240) return 'Pequeño (10 – 25 KB)';
  return 'Diminuto (menos de 10 KB)';
}

/** Encabezado de grupo de un mensaje según el orden actual. */
function groupFor(m) {
  if (m.online) return 'En el servidor';
  switch ((S.sort || DEFAULT_SORT).by) {
    case 'from': return isOutgoingMsg(m) ? m.to || '(sin destinatarios)' : display(m.sender) || '(sin remitente)';
    case 'to': return m.to || '(sin destinatarios)';
    case 'subject': return subjectKey(m.subject) || '(sin asunto)';
    case 'size': return sizeBucket(m.size);
    case 'importance': return { high: 'Importancia alta', low: 'Importancia baja' }[m.importance] || 'Importancia normal';
    case 'flagged': return m.flagged ? 'Marcados' : 'Sin marcar';
    case 'attachments': return m.has_attachments ? 'Con datos adjuntos' : 'Sin datos adjuntos';
    case 'unread': return m.is_read ? 'Leídos' : 'No leídos';
    default: return groupLabel(m.received);
  }
}

/** Mismo orden que la caché, para resultados de búsqueda y elementos del servidor. */
function sortClientSide(items) {
  const s = S.sort || DEFAULT_SORT;
  const txt = (v) => (v || '').toLocaleLowerCase('es');
  const key = {
    date: (m) => m.received,
    from: (m) => txt(isOutgoingMsg(m) ? m.to : display(m.sender)),
    to: (m) => txt(m.to),
    subject: (m) => txt(subjectKey(m.subject)),
    size: (m) => m.size || 0,
    importance: (m) => ({ high: 2, low: 0 }[m.importance] ?? 1),
    flagged: (m) => (m.flagged ? 1 : 0),
    attachments: (m) => (m.has_attachments ? 1 : 0),
    unread: (m) => (m.is_read ? 0 : 1),
  }[s.by];
  const sign = s.dir === 'asc' ? 1 : -1;
  items.sort((a, b) => {
    const x = key(a), y = key(b);
    const c = typeof x === 'string' ? x.localeCompare(y, 'es') : x - y;
    return c ? c * sign : b.received - a.received;
  });
}
