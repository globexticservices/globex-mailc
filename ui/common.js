// Utilidades compartidas por todas las ventanas de Globex MailC.
const TAURI = window.__TAURI__;
/** Android (o una prueba con ?movil=1): una sola ventana, con diseño para pantalla táctil (mobile.js). */
const IS_MOBILE = /Android|iPhone|iPad/i.test(navigator.userAgent) || new URLSearchParams(location.search).has('movil');
if (IS_MOBILE) document.documentElement.classList.add('mobile');
const invoke = (cmd, args) => {
  // En el móvil no hay ventanas nuevas: redactar y ver un mensaje se abren en la misma, y «atrás» vuelve
  if (IS_MOBILE && cmd === 'open_compose') return mobileGo('compose.html', { mode: args.mode, account: args.account, id: args.message || '', to: args.to || '' });
  if (IS_MOBILE && cmd === 'open_message_window') return mobileGo('view.html', { account: args.account, id: args.message });
  return TAURI.core.invoke(cmd, args);
};
function mobileGo(page, params) {
  const q = new URLSearchParams(params);
  if (new URLSearchParams(location.search).has('movil')) q.set('movil', '1');
  location.href = `${page}?${q}`;
  return Promise.resolve();
}
/** Cerrar esta ventana (redactar, ver mensaje). En el móvil, volver a la pantalla anterior. */
function closeWindow() {
  if (IS_MOBILE) {
    if (history.length > 1) history.back(); else location.replace('index.html');
    return Promise.resolve();
  }
  return TAURI.window.getCurrentWindow().close();
}
const listen = (ev, cb) => TAURI.event.listen(ev, cb);
const $ = (sel, root = document) => root.querySelector(sel);
const $$ = (sel, root = document) => [...root.querySelectorAll(sel)];

// ---------------------------------------------------------------- iconos (SVG trazado)
const P = {
  mail: '<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M3.5 7l8.5 6 8.5-6"/>',
  newmail: '<path d="M21 12v5a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2h9"/><path d="M3.5 7l8.5 6 4-2.8"/><path d="M19 2v6M16 5h6"/>',
  trash: '<path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/>',
  archive: '<rect x="3" y="4" width="18" height="4" rx="1"/><path d="M5 8v11h14V8M10 12h4"/>',
  move: '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/><path d="M9 13h7M13.5 10.5L16 13l-2.5 2.5"/>',
  reply: '<path d="M10 7l-5 5 5 5"/><path d="M5 12h9a5 5 0 0 1 5 5v1"/>',
  replyall: '<path d="M12 7l-5 5 5 5"/><path d="M7 7l-5 5 5 5"/><path d="M7 12h8a5 5 0 0 1 5 5v1"/>',
  forward: '<path d="M14 7l5 5-5 5"/><path d="M19 12h-9a5 5 0 0 0-5 5v1"/>',
  read: '<path d="M3 10l9-6 9 6v9a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1z"/><path d="M3 10l9 6 9-6"/>',
  unread: '<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M3.5 7l8.5 6 8.5-6"/>',
  flag: '<path d="M5 21V4M5 4h12l-2.5 4L17 12H5"/>',
  flagfill: '<path d="M5 21V4" /><path d="M5 4h12l-2.5 4L17 12H5z" fill="currentColor"/>',
  sync: '<path d="M20 11a8 8 0 0 0-14.3-4.9L4 8"/><path d="M4 3.5V8h4.5"/><path d="M4 13a8 8 0 0 0 14.3 4.9L20 16"/><path d="M20 20.5V16h-4.5"/>',
  search: '<circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/>',
  attach: '<path d="M20 11.5l-8 8a5 5 0 0 1-7-7l8.5-8.5a3.5 3.5 0 0 1 5 5L10 17.5a2 2 0 0 1-3-3L14.5 7"/>',
  inbox: '<path d="M3 13l3-8h12l3 8v6a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1z"/><path d="M3 13h5l1.5 2.5h5L16 13h5"/>',
  sent: '<path d="M21 3L3 10.5l7 3 3 7z"/><path d="M21 3l-11 10.5"/>',
  drafts: '<path d="M4 20h4L19 9l-4-4L4 16z"/><path d="M13.5 6.5l4 4"/>',
  junk: '<circle cx="12" cy="12" r="8.5"/><path d="M6 6l12 12"/>',
  outbox: '<path d="M3 13v6a1 1 0 0 0 1 1h16a1 1 0 0 0 1-1v-6"/><path d="M12 15V4M8 8l4-4 4 4"/>',
  folder: '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
  account: '<circle cx="12" cy="8" r="4"/><path d="M4 21a8 8 0 0 1 16 0"/>',
  addaccount: '<circle cx="10" cy="8" r="4"/><path d="M3 21a7 7 0 0 1 14 0M19 8v6M16 11h6"/>',
  settings: '<path d="M19.26,9.75L21.86,10.31L21.86,13.69L19.26,14.25L18.72,15.55L20.17,17.77L17.77,20.17L15.55,18.72L14.25,19.26L13.69,21.86L10.31,21.86L9.75,19.26L8.45,18.72L6.23,20.17L3.83,17.77L5.28,15.55L4.74,14.25L2.14,13.69L2.14,10.31L4.74,9.75L5.28,8.45L3.83,6.23L6.23,3.83L8.45,5.28L9.75,4.74L10.31,2.14L13.69,2.14L14.25,4.74L15.55,5.28L17.77,3.83L20.17,6.23L18.72,8.45Z"/><circle cx="12" cy="12" r="3.2"/>',
  chevdown: '<path d="M6 9l6 6 6-6"/>',
  close: '<path d="M6 6l12 12M18 6L6 18"/>',
  file: '<path d="M6 3h8l4 4v14H6z"/><path d="M14 3v4h4"/>',
  sparkle: '<path d="M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8z"/><path d="M19 15l.8 2.2L22 18l-2.2.8L19 21l-.8-2.2L16 18l2.2-.8z"/>',
  send: '<path d="M3 20l18-8L3 4l3 8z" fill="currentColor"/>',
  laugh: '<circle cx="12" cy="12" r="9"/><path d="M7.5 13h9a4.5 4.5 0 0 1-9 0z"/><path d="M8 9.5l1.5-1 1.5 1M13 9.5l1.5-1 1.5 1"/>',
  important: '<path d="M12 4v11M12 19.5v.5" stroke-width="2.4"/>',
  more: '<circle cx="5" cy="12" r="1.3" fill="currentColor"/><circle cx="12" cy="12" r="1.3" fill="currentColor"/><circle cx="19" cy="12" r="1.3" fill="currentColor"/>',
  bullets: '<path d="M9 6h11M9 12h11M9 18h11"/><circle cx="4.5" cy="6" r="1" fill="currentColor"/><circle cx="4.5" cy="12" r="1" fill="currentColor"/><circle cx="4.5" cy="18" r="1" fill="currentColor"/>',
  numbers: '<path d="M10 6h10M10 12h10M10 18h10M4 4.5h1.5V8M3.8 8h3.2M3.8 10.8a1.6 1.6 0 1 1 2.6 1.3L3.8 15h3.4"/>',
  alignleft: '<path d="M4 6h16M4 10h10M4 14h16M4 18h10"/>',
  aligncenter: '<path d="M4 6h16M7 10h10M4 14h16M7 18h10"/>',
  alignright: '<path d="M4 6h16M10 10h10M4 14h16M10 18h10"/>',
  layoutright: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M13 4v16"/>',
  layoutbottom: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 13h18"/>',
  layoutoff: '<rect x="3" y="4" width="18" height="16" rx="2"/>',
  folderpane: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M9 4v16"/>',
  preview: '<path d="M4 6h16M4 11h16M4 16h9"/>',
  group: '<path d="M4 5h6M4 12h6M4 19h6M13 5h7M13 12h7M13 19h7"/>',
  print: '<path d="M6 9V3h12v6"/><rect x="3" y="9" width="18" height="8" rx="1"/><path d="M6 14h12v7H6z"/>',
  help: '<circle cx="12" cy="12" r="9"/><path d="M9.5 9.5a2.5 2.5 0 1 1 3.5 2.3c-.7.3-1 .9-1 1.7M12 17v.5"/>',
  database: '<ellipse cx="12" cy="5.5" rx="7.5" ry="2.5"/><path d="M4.5 5.5v13c0 1.4 3.4 2.5 7.5 2.5s7.5-1.1 7.5-2.5v-13M4.5 12c0 1.4 3.4 2.5 7.5 2.5s7.5-1.1 7.5-2.5"/>',
  check: '<path d="M5 12.5l4.5 4.5L19 7"/>',
  warning: '<path d="M12 3l10 18H2z"/><path d="M12 10v5M12 18v.5"/>',
  cloud: '<path d="M7 18a5 5 0 0 1-.5-10A6 6 0 0 1 18 9a4.5 4.5 0 0 1-.5 9z"/>',
  save: '<path d="M5 3h11l3 3v15H5z"/><path d="M8 3v5h7V3M8 21v-6h8v6"/>',
  open: '<path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>',
  color: '<path d="M7 16l5-12 5 12M9 11.5h6"/><path d="M4 20h16" stroke-width="3" stroke="#C50F1F"/>',
  highlight: '<path d="M6 15l8-8 4 4-8 8H6z"/><path d="M4 21h16" stroke-width="3" stroke="#FFD335"/>',
  calendar: '<rect x="3" y="5" width="18" height="16" rx="2"/><path d="M3 10h18M8 3v4M16 3v4"/>',
  teams: '<rect x="2.5" y="7" width="11" height="11" rx="2"/><path d="M5.5 10.5h5M8 10.5v5"/><circle cx="17" cy="6.5" r="2.2"/><path d="M15.5 11h5v4a3 3 0 0 1-5 2.2"/><circle cx="10.5" cy="4.2" r="1.7"/>',
  whatsapp: '<path d="M4 20l1.3-3.9A8.5 8.5 0 1 1 8.2 19z"/><path d="M9 8.5c0 3.5 3 6.5 6.5 6.5l1.2-1.6-2-1-1 .8a5 5 0 0 1-2.4-2.4l.8-1-1-2z"/>',
  external: '<path d="M14 4h6v6M20 4l-9 9"/><path d="M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>',
  image: '<rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="8.5" cy="9.5" r="1.8"/><path d="M21 16l-5.5-5.5L5 20"/>',
  shield: '<path d="M12 3l8 3v6c0 4.5-3.4 8.3-8 9-4.6-.7-8-4.5-8-9V6z"/><path d="M8.5 12l2.5 2.5 4.5-5"/>',
  link: '<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1"/><path d="M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>',
  globe: '<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c2.5 2.7 3.7 5.7 3.7 9s-1.2 6.3-3.7 9c-2.5-2.7-3.7-5.7-3.7-9S9.5 5.7 12 3z"/>',
  sun: '<circle cx="12" cy="12" r="4"/><path d="M12 2.5v2.5M12 19v2.5M2.5 12H5M19 12h2.5M5.3 5.3l1.8 1.8M16.9 16.9l1.8 1.8M5.3 18.7l1.8-1.8M16.9 7.1l1.8-1.8"/>',
  filter: '<path d="M4 5h16l-6 7.5V19l-4 1.5v-8z"/>',
  rules: '<path d="M4 6h9M4 12h6M4 18h9"/><path d="M15 9l5 3-5 3z"/>',
  spamclean: '<path d="M12 3l7 3v5c0 4.5-3 8.3-7 10-4-1.7-7-5.5-7-10V6z"/><path d="M9.5 9.5l5 5M14.5 9.5l-5 5"/>',
  publi: '<path d="M4 10v4h3l6 4V6L7 10z"/><path d="M16.5 9a4 4 0 0 1 0 6M19 6.5a7.5 7.5 0 0 1 0 11"/><path d="M3 3l18 18"/>',
  arrowup: '<path d="M12 19V5M6 11l6-6 6 6"/>',
  arrowdown: '<path d="M12 5v14M6 13l6 6 6-6"/>',
  people: '<circle cx="9" cy="8" r="3.5"/><path d="M2.5 20a6.5 6.5 0 0 1 13 0"/><circle cx="17" cy="9" r="2.5"/><path d="M16 14.2a5 5 0 0 1 6 4.8"/>',
  tasks: '<rect x="4" y="4" width="16" height="16" rx="3"/><path d="M8 12l3 3 5-6"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  chevleft: '<path d="M15 6l-6 6 6 6"/>',
  chevright: '<path d="M9 6l6 6-6 6"/>',
  today: '<rect x="3" y="5" width="18" height="16" rx="2"/><path d="M3 10h18M8 3v4M16 3v4"/><rect x="10" y="13" width="4" height="4" fill="currentColor"/>',
  dayview: '<rect x="4" y="4" width="16" height="16" rx="2"/><path d="M4 9h16"/>',
  weekview: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 9h18M9 9v11M15 9v11"/>',
  monthview: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 9h18M3 14h18M9 9v11M15 9v11"/>',
  clock: '<circle cx="12" cy="12" r="8.5"/><path d="M12 7v5l3 2"/>',
  location: '<path d="M12 21s-6.5-6-6.5-11a6.5 6.5 0 0 1 13 0c0 5-6.5 11-6.5 11z"/><circle cx="12" cy="10" r="2.3"/>',
  repeat: '<path d="M4 11V9a3 3 0 0 1 3-3h12M16 3l3 3-3 3"/><path d="M20 13v2a3 3 0 0 1-3 3H5M8 21l-3-3 3-3"/>',
  video: '<rect x="3" y="6" width="13" height="12" rx="2"/><path d="M16 10l5-3v10l-5-3"/>',
  bell: '<path d="M6 16V11a6 6 0 0 1 12 0v5l1.5 2h-15z"/><path d="M10 20.5a2 2 0 0 0 4 0"/>',
  phone: '<path d="M5 4h4l2 5-2.5 1.5a11 11 0 0 0 5 5L15 13l5 2v4a2 2 0 0 1-2 2A16 16 0 0 1 3 6a2 2 0 0 1 2-2z"/>',
  building: '<rect x="5" y="3" width="14" height="18" rx="1"/><path d="M9 7h2M13 7h2M9 11h2M13 11h2M9 15h2M13 15h2M11 21v-3h2v3"/>',
  cake: '<path d="M4 21h16M5 21v-7h14v7M5 17c2 1 3-1 4.7 0s3 1 4.6 0 3-1 4.7 0"/><path d="M12 14v-3M12 8.5v-.5"/>',
  note: '<path d="M5 4h14v12l-4 4H5z"/><path d="M15 20v-4h4M8 9h8M8 13h5"/>',
  edit: '<path d="M4 20h4L19 9l-4-4L4 16z"/><path d="M13.5 6.5l4 4"/>',
  circle: '<circle cx="12" cy="12" r="8.5"/>',
  checkcircle: '<circle cx="12" cy="12" r="8.5" fill="currentColor"/><path d="M8 12.5l2.7 2.7L16 10" stroke="#fff"/>',
  star: '<path d="M12 3.5l2.6 5.4 5.9.8-4.3 4.1 1 5.8L12 16.8l-5.2 2.8 1-5.8-4.3-4.1 5.9-.8z"/>',
  starfill: '<path d="M12 3.5l2.6 5.4 5.9.8-4.3 4.1 1 5.8L12 16.8l-5.2 2.8 1-5.8-4.3-4.1 5.9-.8z" fill="currentColor"/>',
  tentative: '<circle cx="12" cy="12" r="8.5"/><path d="M9.5 9.5a2.5 2.5 0 1 1 3.5 2.3c-.7.3-1 .9-1 1.7M12 17v.5"/>',
};
const KIND_ICON = { inbox: 'inbox', sent: 'sent', drafts: 'drafts', deleted: 'trash', junk: 'junk', outbox: 'outbox', archive: 'archive' };
const icon = (name, cls = '') => `<svg class="i ${cls}" viewBox="0 0 24 24">${name === 'none' ? '' : P[name] || P.folder}</svg>`;

// ---------------------------------------------------------------- formato
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const AVATAR = ['#0F6CBD', '#C50F1F', '#8764B8', '#038387', '#CA5010', '#498205', '#5C2E91', '#986F0B', '#4F6BED', '#B4009E'];
function avatarColor(key) {
  let h = 0;
  for (const ch of (key || '?').toLowerCase()) h = (h * 31 + ch.codePointAt(0)) >>> 0;
  return AVATAR[h % AVATAR.length];
}
function initials(name) {
  name = (name || '').trim();
  if (!name) return '?';
  if (name.includes('@') && !name.includes(' ')) return name[0].toUpperCase();
  const parts = name.replace(/[,"()]/g, ' ').split(/\s+/).filter((p) => /^[\p{L}\p{N}]/u.test(p));
  if (!parts.length) return name[0].toUpperCase();
  return (parts.length === 1 ? parts[0][0] : parts[0][0] + parts[parts.length - 1][0]).toUpperCase();
}
const avatarHtml = (addr, cls = '') => {
  const n = addr?.name || addr?.email || '';
  return `<div class="avatar ${cls}" style="background:${avatarColor(addr?.email || n)}">${esc(initials(n))}</div>`;
};
const display = (a) => a?.name || a?.email || '';
const full = (a) => (a?.name && a?.email && a.name !== a.email ? `${a.name} <${a.email}>` : a?.email || a?.name || '');

const DIAS = ['dom', 'lun', 'mar', 'mié', 'jue', 'vie', 'sáb'];
const DIAS_L = ['domingo', 'lunes', 'martes', 'miércoles', 'jueves', 'viernes', 'sábado'];
const MESES = ['enero', 'febrero', 'marzo', 'abril', 'mayo', 'junio', 'julio', 'agosto', 'septiembre', 'octubre', 'noviembre', 'diciembre'];
const pad = (n) => String(n).padStart(2, '0');
const sameDay = (a, b) => a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();
function shortDate(ts) {
  if (!ts) return '';
  const d = new Date(ts * 1000), now = new Date();
  if (sameDay(d, now)) return `${pad(d.getHours())}:${pad(d.getMinutes())}`;
  if (now - d < 6 * 86400000 && d <= now) return `${DIAS[d.getDay()]} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
  return `${pad(d.getDate())}/${pad(d.getMonth() + 1)}/${d.getFullYear()}`;
}
// ---------------------------------------------------------------- respondido / reenviado
// Última acción sobre el mensaje, guardada por Exchange (PR_LAST_VERB_EXECUTED), como en Outlook.
const VERBS = {
  102: { icon: 'reply', list: 'Respondido', text: 'Respondió a este mensaje' },
  103: { icon: 'replyall', list: 'Respondido a todos', text: 'Respondió a todos en este mensaje' },
  104: { icon: 'forward', list: 'Reenviado', text: 'Reenvió este mensaje' },
};

/** Icono para la lista de mensajes (vacío si no se ha respondido ni reenviado). */
function verbIcon(m) {
  const v = VERBS[m.verb];
  return v ? `<span class="m-verb" title="${v.list}">${icon(v.icon)}</span>` : '';
}

/** Aviso del panel de lectura: «Respondió a este mensaje el …». */
function verbBanner(msg) {
  const v = VERBS[msg.verb];
  if (!v) return '';
  return `<div class="r-verb">${icon(v.icon)}<span>${v.text}${msg.verb_time ? ` el ${esc(longDate(msg.verb_time))}` : ''}.</span></div>`;
}

function longDate(ts) {
  if (!ts) return '';
  const d = new Date(ts * 1000);
  return `${DIAS_L[d.getDay()]} ${d.getDate()} de ${MESES[d.getMonth()]} de ${d.getFullYear()} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}
function groupLabel(ts) {
  if (!ts) return 'Sin fecha';
  const d = new Date(ts * 1000), t = new Date();
  const today = new Date(t.getFullYear(), t.getMonth(), t.getDate());
  const day = new Date(d.getFullYear(), d.getMonth(), d.getDate());
  const diff = Math.round((today - day) / 86400000);
  if (diff <= 0) return 'Hoy';
  if (diff === 1) return 'Ayer';
  const wd = (today.getDay() + 6) % 7;
  if (diff <= wd) return 'Esta semana';
  if (diff <= wd + 7) return 'La semana pasada';
  if (d.getFullYear() === t.getFullYear() && d.getMonth() === t.getMonth()) return 'Este mes';
  const pm = new Date(t.getFullYear(), t.getMonth() - 1, 1);
  if (d.getFullYear() === pm.getFullYear() && d.getMonth() === pm.getMonth()) return 'El mes pasado';
  if (d.getFullYear() === t.getFullYear()) return 'Este año';
  return 'Más antiguo';
}
function humanSize(n) {
  if (!n) return '';
  const u = ['bytes', 'KB', 'MB', 'GB'];
  let i = 0;
  while (n >= 1024 && i < 3) { n /= 1024; i++; }
  return i ? `${n.toFixed(1)} ${u[i]}` : `${n} bytes`;
}
function monthsLabel(m) {
  if (!m) return 'Todo';
  if (m % 12 === 0) return m === 12 ? '1 año' : `${m / 12} años`;
  return m === 1 ? '1 mes' : `${m} meses`;
}
/**
 * «Ana <ana@x.com>; "García, Luis" <luis@x.com>, eva@x.com» → direcciones.
 * Separa por «;» y por «,», pero no dentro de comillas o de <…>, ni en la coma de un nombre
 * «Apellido, Nombre <…>» (una coma solo separa si lo anterior ya tiene una dirección).
 */
function splitAddressList(text) {
  const out = [];
  let cur = '', quote = false, angle = false;
  for (const ch of text || '') {
    if (ch === '"') quote = !quote;
    else if (ch === '<' && !quote) angle = true;
    else if (ch === '>' && !quote) angle = false;
    if (!quote && !angle && (ch === ';' || (ch === ',' && cur.includes('@')))) { if (cur.trim()) out.push(cur.trim()); cur = ''; continue; }
    cur += ch;
  }
  if (cur.trim()) out.push(cur.trim());
  return out;
}
function parseAddresses(text) {
  return splitAddressList(text).map((t) => {
    const m = t.match(/<([^>]+)>/);
    return (m ? m[1] : t).replace(/^["'\s]+|["'\s]+$/g, '').replace(/^mailto:/i, '').trim();
  }).filter(Boolean);
}

// ---------------------------------------------------------------- avisos, menús y diálogos
let toastTimer;
function toast(msg, error = false) {
  let el = $('#toast');
  if (!el) { el = document.createElement('div'); el.id = 'toast'; document.body.appendChild(el); }
  el.textContent = msg;
  el.className = error ? 'error' : '';
  el.style.display = 'block';
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (el.style.display = 'none'), error ? 7000 : 3500);
}

function closeMenu() { $$('.menu').forEach((m) => m.remove()); }
function showMenu(x, y, items) {
  closeMenu();
  const m = document.createElement('div');
  m.className = 'menu';
  for (const it of items) {
    if (it === '-') { m.insertAdjacentHTML('beforeend', '<div class="msep"></div>'); continue; }
    const d = document.createElement('div');
    d.className = 'mi' + (it.disabled ? ' disabled' : '') + (it.bold ? ' bold' : '');
    d.innerHTML = `${icon(it.icon || 'none')}<span>${esc(it.label)}</span>`;
    d.addEventListener('click', () => { closeMenu(); it.action(); });
    m.appendChild(d);
  }
  document.body.appendChild(m);
  const r = m.getBoundingClientRect();
  m.style.left = Math.min(x, innerWidth - r.width - 6) + 'px';
  m.style.top = Math.min(y, innerHeight - r.height - 6) + 'px';
}
document.addEventListener('mousedown', (e) => { if (!e.target.closest('.menu')) closeMenu(); });
document.addEventListener('keydown', (e) => { if (e.key === 'Escape') closeMenu(); });

/** Diálogo modal. buttons: [{label, primary, value, onClick(close)}]. Devuelve una promesa. */
function dialog(title, bodyHtml, buttons, width) {
  return new Promise((resolve) => {
    const ov = document.createElement('div');
    ov.className = 'overlay';
    ov.innerHTML = `<div class="dialog" ${width ? `style="width:${width}px"` : ''}><h2>${esc(title)}</h2><div class="dbody">${bodyHtml}</div><div class="dfoot"></div></div>`;
    const close = (v) => { ov.remove(); resolve(v); };
    const foot = $('.dfoot', ov);
    for (const b of buttons) {
      const el = document.createElement('button');
      el.className = 'btn' + (b.primary ? ' primary' : '');
      el.textContent = b.label;
      el.addEventListener('click', () => (b.onClick ? b.onClick(close, el, ov) : close(b.value)));
      foot.appendChild(el);
    }
    ov.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') close(undefined);
      if (e.key === 'Enter' && e.target.tagName !== 'TEXTAREA' && !e.target.isContentEditable && e.target.tagName !== 'BUTTON') { const p = $('.btn.primary', ov); if (p && !p.disabled) p.click(); }
    });
    document.body.appendChild(ov);
    setTimeout(() => ($('input,select', ov) || $('.btn.primary', ov))?.focus(), 30);
    ov._close = close;
  });
}
const confirmDialog = (title, text, ok = 'Aceptar') =>
  dialog(title, `<p>${esc(text)}</p>`, [{ label: ok, primary: true, value: true }, { label: 'Cancelar', value: false }], 440);

// ---------------------------------------------------------------- cuerpo HTML seguro
/**
 * Muestra HTML de correo en un iframe aislado (sin scripts); los enlaces se abren fuera.
 * `opts.remote` = false: no se descarga nada de internet (imágenes, estilos, fuentes), como Outlook
 * con un remitente que no es de confianza. Las imágenes incrustadas en el mensaje sí se ven.
 */
function setFrameHtml(iframe, html, opts = {}) {
  const remote = opts.remote !== false;
  // allow-popups: en WebKit (macOS, Linux) los manejadores de clics no se ejecutan dentro del iframe
  // aislado; el enlace pide entonces una ventana nueva, que el programa abre en el navegador.
  // Sin allow-scripts el correo sigue sin poder ejecutar nada.
  iframe.setAttribute('sandbox', 'allow-same-origin allow-popups');
  const policy = remote
    // Sin «Referer»: muchos servidores de imágenes rechazan las peticiones que vienen de otra web
    ? '<meta name="referrer" content="no-referrer">'
    : `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data: blob:; style-src 'unsafe-inline'; font-src data:; media-src data:">`;
  const base = `<base target="_blank"><meta charset="utf-8">${policy}<style>
    html,body{margin:0;background:#fff}
    body{font-family:'Segoe UI','Noto Sans',Arial,sans-serif;font-size:14px;color:#242424;padding:4px 2px 20px;word-wrap:break-word}
    img{max-width:100%;height:auto}
    blockquote{border-left:3px solid #C8C8C8;margin-left:4px;padding-left:10px;color:#424242}
    a{color:#0F6CBD}
  </style>`;
  iframe.srcdoc = /<html/i.test(html.slice(0, 3000))
    ? html.replace(/<head([^>]*)>/i, `<head$1>${base}`).replace(/^(?![\s\S]*<head)/, base)
    : `<!DOCTYPE html><html><head>${base}</head><body>${html}</body></html>`;
  iframe.onload = () => {
    const doc = iframe.contentDocument;
    if (!doc) return;
    if (remote) rescueImages(doc);
    // Todos los enlaces, a una ventana nueva (el correo puede traer target="_self" o "_top")
    doc.querySelectorAll('a[href]').forEach((a) => { if (!a.getAttribute('href').startsWith('#')) a.target = '_blank'; });
    doc.addEventListener('click', (e) => {
      const a = e.target.closest && e.target.closest('a[href]');
      if (!a) return;
      e.preventDefault();
      const href = a.getAttribute('href');
      if (href && !href.startsWith('#')) invoke('open_url', { url: a.href }).catch((err) => toast(err, true));
    });
  };
}

// ---------------------------------------------------------------- panel de lectura
/**
 * Renderiza un mensaje. h = { onReply(mode), onAction(name), onAttachment(att, save) }
 */
function renderMessage(container, msg, h) {
  container._mcView = { msg, h }; // para redibujarlo (p. ej. al descargar el contenido)
  const to = msg.to.map(display).join('; ');
  const cc = msg.cc.map(display).join('; ');
  container.innerHTML = `
    <div class="r-wrap">
      <h1 class="r-subject">${esc(msg.subject || '(sin asunto)')}</h1>
      <div class="r-head">
        ${avatarHtml(msg.sender, 'lg')}
        <div class="r-info">
          <div class="r-from"><b>${esc(msg.sender.name || msg.sender.email)}</b> <span>&lt;${esc(msg.sender.email)}&gt;</span></div>
          ${to ? `<div class="r-to" title="${esc(msg.to.map(full).join('; '))}">Para: ${esc(to)}</div>` : ''}
          ${cc ? `<div class="r-to" title="${esc(msg.cc.map(full).join('; '))}">CC: ${esc(cc)}</div>` : ''}
        </div>
        <div class="r-right">
          <div class="r-actions">
            <button data-r="reply" title="Responder (Ctrl+R)">${icon('reply')}</button>
            <button data-r="reply_all" title="Responder a todos (Ctrl+Mayús+R)">${icon('replyall')}</button>
            <button data-r="forward" title="Reenviar (Ctrl+F)">${icon('forward')}</button>
            <button data-a="more" title="Más acciones">${icon('more')}</button>
          </div>
          <div class="r-date">${esc(longDate(msg.received))}</div>
          ${msg.flagged ? `<div class="r-flag">${icon('flagfill')} Marcado para seguimiento</div>` : ''}
          ${msg.importance === 'high' ? `<div class="r-flag">${icon('important')} Importancia alta</div>` : ''}
        </div>
      </div>
      ${verbBanner(msg)}
      ${msg.from_cache ? '' : `<div class="r-banner">${icon('cloud')} Este mensaje se ha descargado del servidor (no está en la caché local).</div>`}
      ${msg.meeting && h.onRespond ? `<div class="r-meeting">${icon('calendar')}<span>Convocatoria de reunión</span>
        <button data-resp="accept">${icon('check')}Aceptar</button>
        <button data-resp="tentative">${icon('tentative')}Provisional</button>
        <button data-resp="decline">${icon('close')}Rechazar</button></div>` : ''}
      ${msg.attachments.length ? `<div class="r-atts">${msg.attachments.map((a, i) => `
        <button class="chip" data-att="${i}" title="Clic: abrir · Clic derecho: guardar como…">${icon('file')}
          <span class="cn">${esc(a.name)}<small>${esc(humanSize(a.size))}</small></span></button>`).join('')}</div>` : ''}
      ${blockedBanner(msg)}
      <iframe class="r-body"></iframe>
    </div>`;
  setFrameHtml($('.r-body', container), msg.body_html || '', { remote: remoteAllowed(msg) });
  wireBlockedBanner(container, msg);
  $$('[data-r]', container).forEach((b) => b.addEventListener('click', () => h.onReply(b.dataset.r)));
  $$('[data-resp]', container).forEach((b) => b.addEventListener('click', async () => {
    $$('[data-resp]', container).forEach((x) => (x.disabled = true));
    if (await h.onRespond(b.dataset.resp) === false) $$('[data-resp]', container).forEach((x) => (x.disabled = false));
  }));
  const more = $('[data-a=more]', container);
  more.addEventListener('click', () => {
    const r = more.getBoundingClientRect();
    showMenu(r.left - 180, r.bottom + 4, [
      { icon: 'trash', label: 'Eliminar', action: () => h.onAction('delete') },
      { icon: 'unread', label: 'Marcar como no leído', action: () => h.onAction('unread') },
      { icon: 'flag', label: msg.flagged ? 'Quitar marca' : 'Marcar para seguimiento', action: () => h.onAction('flag') },
      { icon: 'move', label: 'Mover a…', action: () => h.onAction('move') },
      '-',
      { icon: 'open', label: 'Abrir en una ventana nueva', action: () => h.onAction('window'), disabled: !h.canPopout },
      { icon: 'print', label: 'Imprimir', action: () => printFrame($('.r-body', container)) },
      { icon: 'file', label: 'Ver cabecera y puntuación de spam', action: () => showHeaders(h.account, msg.id, msg.subject, msg.folder_id), disabled: !h.account },
      { icon: 'globe', label: 'Ver en el navegador', action: () => invoke('open_html_in_browser', { html: msg.body_html || '', subject: msg.subject || '' }).catch((e) => toast(String(e), true)) },
      '-',
      { icon: 'image', label: 'Descargar imágenes y contenido', action: () => showRemote(container, msg), disabled: !hasRemoteContent(msg.body_html) },
      isSafeSender(msg)
        ? { icon: 'shield', label: 'Quitar de remitentes seguros', action: () => { removeSafeSender(msg.sender.email); toast(`${msg.sender.email} ya no es un remitente seguro.`); } }
        : { icon: 'shield', label: 'Agregar remitente a remitentes seguros', action: () => trustSender(container, msg, msg.sender.email) },
    ]);
  });
  $$('[data-att]', container).forEach((b) => {
    const a = msg.attachments[+b.dataset.att];
    b.addEventListener('click', () => h.onAttachment(a, false));
    b.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      showMenu(e.clientX, e.clientY, [
        { icon: 'open', label: 'Abrir', action: () => h.onAttachment(a, false) },
        { icon: 'save', label: 'Guardar como…', action: () => h.onAttachment(a, true) },
      ]);
    });
  });
}

/** Respuesta a una convocatoria recibida por correo. Devuelve false si falla. */
async function respondMeeting(account, msg, response) {
  const label = { accept: 'Aceptada', tentative: 'Aceptada provisionalmente', decline: 'Rechazada' }[response];
  try {
    await invoke('respond_event', { account, id: msg.id, response, fromMessage: true });
    toast(`${label}: «${msg.subject || 'reunión'}». Se ha enviado la respuesta al organizador.`);
    return true;
  } catch (e) { toast(String(e), true); return false; }
}

/** HTML de un cuerpo de correo sin scripts ni estilos globales, para editarlo dentro de la página. */
function sanitizeHtml(html) {
  const doc = new DOMParser().parseFromString(html || '', 'text/html');
  doc.querySelectorAll('script,style,link,meta,base,iframe,object,embed,form,title').forEach((n) => n.remove());
  doc.querySelectorAll('*').forEach((el) => [...el.attributes].forEach((a) => {
    if (/^on/i.test(a.name) || (/^(href|src)$/i.test(a.name) && /^\s*javascript:/i.test(a.value))) el.removeAttribute(a.name);
  }));
  return doc.body ? doc.body.innerHTML.trim() : '';
}

/** Autocompletar direcciones (contactos y remitentes) en un campo de destinatarios. */
function attachAutocomplete(input, host) {
  let box = null, items = [], idx = 0, timer;
  const close = () => { box?.remove(); box = null; };
  const token = () => input.value.slice(0, input.selectionStart).split(/[;,]/).pop().trim();
  const pick = (val) => {
    const pos = input.selectionStart;
    const head = input.value.slice(0, pos);
    const cut = Math.max(head.lastIndexOf(';'), head.lastIndexOf(','));
    const before = cut >= 0 ? head.slice(0, cut + 1) + ' ' : '';
    const after = input.value.slice(pos).replace(/^[^;,]*[;,]?\s*/, '');
    input.value = (before + val + '; ' + after).replace(/^\s+/, '');
    close();
    input.focus();
  };
  // Sugerencias { name, email, source: contact | recent }
  const text = (it) => (it.name ? `${it.name} <${it.email}>` : it.email);
  const forget = async (it) => {
    await invoke('forget_address', { email: it.email }).catch(() => {});
    items = items.filter((x) => x !== it);
    idx = Math.min(idx, items.length - 1);
    render();
  };
  const render = () => {
    close();
    if (!items.length) return;
    box = document.createElement('div');
    box.className = 'suggest';
    items.forEach((it, i) => {
      const d = document.createElement('div');
      d.className = 'sg' + (i === idx ? ' on' : '');
      d.innerHTML = `${avatarHtml(it, 'sm')}<div class="sg-main"><b>${esc(it.name || it.email)}</b>${it.name ? `<span>${esc(it.email)}</span>` : ''}</div>
        <span class="sg-src" title="${it.source === 'contact' ? 'Contacto' : 'Usada en el correo'}">${icon(it.source === 'contact' ? 'people' : 'clock')}</span>
        ${it.source === 'recent' ? `<button class="sg-x" title="Quitar de la lista de autocompletado (Mayús+Supr)">${icon('close')}</button>` : ''}`;
      d.addEventListener('mousedown', (e) => {
        e.preventDefault();
        if (e.target.closest('.sg-x')) forget(it); else pick(text(it));
      });
      box.appendChild(d);
    });
    host.appendChild(box);
  };
  input.addEventListener('input', () => {
    clearTimeout(timer);
    const t = token();
    if (!t) return close();
    timer = setTimeout(async () => {
      items = await invoke('suggest_addresses', { prefix: t }).catch(() => []);
      if (token() !== t) return;
      idx = 0;
      render();
    }, 90);
  });
  input.addEventListener('keydown', (e) => {
    if (!box) return;
    if (e.key === 'ArrowDown') { e.preventDefault(); idx = (idx + 1) % items.length; render(); }
    if (e.key === 'ArrowUp') { e.preventDefault(); idx = (idx - 1 + items.length) % items.length; render(); }
    if (e.key === 'Enter' || e.key === 'Tab') { e.preventDefault(); e.stopPropagation(); pick(text(items[idx])); }
    if (e.key === 'Delete' && e.shiftKey && items[idx]?.source === 'recent') { e.preventDefault(); forget(items[idx]); }
    if (e.key === 'Escape') { e.stopPropagation(); close(); }
  });
  input.addEventListener('blur', () => setTimeout(close, 150));
}

function printFrame(iframe) {
  try { iframe.contentWindow.focus(); iframe.contentWindow.print(); } catch { window.print(); }
}

async function handleAttachment(account, msg, att, save) {
  try {
    let saveTo = null;
    if (save) {
      saveTo = await invoke('pick_save_path', { name: att.name });
      if (!saveTo) return;
    }
    toast(`Descargando ${att.name}…`);
    const p = await invoke('open_attachment', { account, message: msg.id, attachment: att.id, name: att.name, saveTo });
    if (save) toast(`Guardado en ${p}`);
  } catch (e) { toast(String(e), true); }
}

// ---------------------------------------------------------------- apariencia
// Tema, color de acento, fuente, tamaño y densidad. Se guarda en localStorage y se aplica en
// todas las ventanas (principal, redactar, leer); al cambiarlo, las demás se actualizan solas.
const APPEARANCE_DEFAULT = { theme: 'light', accent: '#0F6CBD', font: 'segoe', zoom: 1, density: 'normal' };
const FONTS = {
  segoe: ['Segoe UI (predeterminada)', '"Segoe UI Variable Text", "Segoe UI", "Noto Sans", system-ui, sans-serif'],
  aptos: ['Aptos', 'Aptos, "Segoe UI", sans-serif'],
  calibri: ['Calibri', 'Calibri, Carlito, "Segoe UI", sans-serif'],
  arial: ['Arial', 'Arial, Helvetica, sans-serif'],
  verdana: ['Verdana', 'Verdana, Geneva, sans-serif'],
  tahoma: ['Tahoma', 'Tahoma, "Segoe UI", sans-serif'],
  trebuchet: ['Trebuchet MS', '"Trebuchet MS", "Segoe UI", sans-serif'],
  georgia: ['Georgia (con serifa)', 'Georgia, "Times New Roman", serif'],
};

function appearance() {
  try { return { ...APPEARANCE_DEFAULT, ...JSON.parse(localStorage.getItem('appearance') || '{}') }; } catch { return { ...APPEARANCE_DEFAULT }; }
}

function saveAppearance(changes) {
  localStorage.setItem('appearance', JSON.stringify({ ...appearance(), ...changes }));
  applyAppearance();
}

let appliedZoom = 1;
function applyAppearance() {
  const a = appearance();
  const root = document.documentElement;
  const dark = a.theme === 'dark' || (a.theme === 'system' && matchMedia('(prefers-color-scheme: dark)').matches);
  root.classList.toggle('dark', dark);
  root.style.setProperty('--brand', /^#[0-9a-f]{6}$/i.test(a.accent) ? a.accent : APPEARANCE_DEFAULT.accent);
  root.style.setProperty('--font', (FONTS[a.font] || FONTS.segoe)[1]);
  root.classList.remove('density-compact', 'density-roomy');
  if (a.density === 'compact' || a.density === 'roomy') root.classList.add('density-' + a.density);
  const z = Math.min(1.6, Math.max(0.7, +a.zoom || 1));
  if (z !== appliedZoom || !applyAppearance.done) {
    appliedZoom = z;
    window.__TAURI__?.core.invoke('set_zoom', { scale: z }).catch(() => {});
  }
  applyAppearance.done = true;
  window.dispatchEvent(new Event('appearance-changed'));
}

window.addEventListener('storage', (e) => { if (e.key === 'appearance') applyAppearance(); });
matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => { if (appearance().theme === 'system') applyAppearance(); });
applyAppearance();

// ---------------------------------------------------------------- contenido externo y remitentes seguros
// Como en Outlook: las imágenes y el contenido de internet de un correo solo se descargan solos si el
// remitente es de confianza (lista de remitentes seguros, contactos, la propia organización). Si no, el
// mensaje muestra un aviso con «Descargar contenido». Se configura en Configuración → Remitentes seguros.
const CONTENT_DEFAULT = { mode: 'safe', contacts: true, ownDomain: true };

function contentPrefs() {
  try { return { ...CONTENT_DEFAULT, ...JSON.parse(localStorage.getItem('contentPrefs') || '{}') }; } catch { return { ...CONTENT_DEFAULT }; }
}
function saveContentPrefs(changes) { localStorage.setItem('contentPrefs', JSON.stringify({ ...contentPrefs(), ...changes })); }

/** Lista de remitentes seguros: direcciones (ana@acme.com) o dominios (@acme.com). */
function safeSenders() {
  try { return JSON.parse(localStorage.getItem('safeSenders') || '[]'); } catch { return []; }
}
function saveSafeSenders(list) {
  localStorage.setItem('safeSenders', JSON.stringify([...new Set(list.map((x) => x.trim().toLowerCase()).filter(Boolean))].sort()));
}
/** Normaliza lo que escribe el usuario: «acme.com» y «*@acme.com» pasan a «@acme.com». */
function normalizeSafeEntry(s) {
  let v = (s || '').trim().toLowerCase().replace(/^.*<([^>]+)>.*$/, '$1').replace(/^\*/, '');
  if (!v) return '';
  if (!v.includes('@')) v = '@' + v;
  return /^[^\s@]*@[^\s@]+\.[^\s@]+$/.test(v) ? v : '';
}
function addSafeSender(entry) {
  const v = normalizeSafeEntry(entry);
  if (v) saveSafeSenders([...safeSenders(), v]);
  return v;
}
function removeSafeSender(entry) {
  const v = (entry || '').trim().toLowerCase();
  saveSafeSenders(safeSenders().filter((x) => x !== v));
}

const domainOf = (email) => ((email || '').split('@')[1] || '').toLowerCase();

/** ¿Por qué es de confianza el remitente? Texto, o '' si no lo es. */
function safeReason(msg) {
  const email = (msg.sender?.email || '').trim().toLowerCase();
  if (!email) return '';
  const list = safeSenders();
  if (list.includes(email)) return 'está en remitentes seguros';
  if (list.includes('@' + domainOf(email))) return `@${domainOf(email)} está en remitentes seguros`;
  const p = contentPrefs();
  if (p.contacts && msg.sender_in_contacts) return 'está en sus contactos';
  if (p.ownDomain && msg.own_email && domainOf(msg.own_email) === domainOf(email)) return 'es de su organización';
  return '';
}
const isSafeSender = (msg) => !!safeReason(msg);

/** Imágenes, fondos, hojas de estilo o fuentes que se cargarían de internet. */
function hasRemoteContent(html) {
  return /(?:\bsrc|\bbackground|\bposter)\s*=\s*["']?\s*(?:https?:)?\/\/|url\(\s*["']?\s*(?:https?:)?\/\/|<link\b[^>]*\bhref\s*=\s*["']?\s*(?:https?:)?\/\//i.test(html || '');
}

function remoteAllowed(msg) {
  if (msg._remote) return true;
  const mode = contentPrefs().mode;
  return mode === 'always' || (mode === 'safe' && isSafeSender(msg));
}

function blockedBanner(msg) {
  if (!hasRemoteContent(msg.body_html) || remoteAllowed(msg)) return '';
  const dom = domainOf(msg.sender?.email);
  return `<div class="r-blocked">${icon('image')}
    <span>Para proteger su privacidad, no se han descargado las imágenes ni el contenido de internet de este mensaje.</span>
    <div class="r-blocked-b">
      <button data-blk="show">Descargar contenido</button>
      ${msg.sender?.email ? `<button data-blk="sender" title="${esc(msg.sender.email)}">Agregar a remitentes seguros</button>` : ''}
      ${dom ? `<button data-blk="domain" title="Todos los remitentes de @${esc(dom)}">Confiar en @${esc(dom)}</button>` : ''}
    </div></div>`;
}

function wireBlockedBanner(container, msg) {
  $$('[data-blk]', container).forEach((b) => b.addEventListener('click', () => {
    if (b.dataset.blk === 'show') return showRemote(container, msg);
    trustSender(container, msg, b.dataset.blk === 'domain' ? '@' + domainOf(msg.sender.email) : msg.sender.email);
  }));
}

function showRemote(container, msg) {
  msg._remote = true;
  // Se redibuja el mensaje entero, igual que al abrirlo: recargar solo el cuerpo no basta en el
  // visor de la aplicación para que se descarguen las imágenes que estaban bloqueadas.
  const v = container._mcView;
  if (v && v.msg === msg) return renderMessage(container, msg, v.h);
  $('.r-blocked', container)?.remove();
  const old = $('.r-body', container);
  const fresh = old.cloneNode(false);
  old.replaceWith(fresh);
  setFrameHtml(fresh, msg.body_html || '', { remote: true });
}

function trustSender(container, msg, entry) {
  const v = addSafeSender(entry);
  if (!v) return toast('Dirección no válida.', true);
  toast(`${v.startsWith('@') ? 'Dominio' : 'Remitente'} ${v} agregado a remitentes seguros: su contenido se descargará siempre.`);
  showRemote(container, msg);
}

/**
 * Imágenes que el visor no pudo cargar (servidores que rechazan peticiones desde otra web,
 * protección contra rastreo…): se descargan desde la aplicación y se incrustan.
 */
function rescueImages(doc) {
  const fix = (img) => {
    const src = img.getAttribute('src') || '';
    if (img.dataset.mcRescue || !/^(https?:)?\/\//i.test(src)) return;
    img.dataset.mcRescue = '1';
    invoke('fetch_image', { url: img.src || src }).then((data) => { img.src = data; }).catch(() => {});
  };
  for (const img of doc.images) if (img.complete && img.naturalWidth === 0) fix(img);
  doc.addEventListener('error', (e) => { if (e.target?.tagName === 'IMG') fix(e.target); }, true);
}

// ---------------------------------------------------------------- Ver cabecera
/** Encabezados «Nombre: valor» (las líneas que empiezan por espacio continúan el anterior). */
function parseHeaders(raw) {
  const out = [];
  for (const line of (raw || '').split(/\r?\n/)) {
    if (/^[ \t]/.test(line) && out.length) out[out.length - 1][1] += ' ' + line.trim();
    else { const i = line.indexOf(':'); if (i > 0) out.push([line.slice(0, i).trim(), line.slice(i + 1).trim()]); }
  }
  return out;
}

const IP4_RE = /\b(\d{1,3}(?:\.\d{1,3}){3})\b/g;
// IPv6 completa (8 grupos) o abreviada con «::». Una hora como 10:23:45 no lo es.
const IP6_RE = /(?:^|[^0-9a-f:])((?:[0-9a-f]{1,4}:){7}[0-9a-f]{1,4}|(?:[0-9a-f]{1,4}:)*[0-9a-f]{0,4}::(?:[0-9a-f]{1,4}(?::[0-9a-f]{1,4})*)?)(?![0-9a-f:.])/i;

/** Primera IP del texto: IPv4 válida y, si no hay, IPv6. */
function ipOf(s) {
  s = s || '';
  for (const m of s.matchAll(IP4_RE)) if (m[1].split('.').every((n) => +n <= 255)) return m[1];
  const m6 = s.match(IP6_RE);
  return m6 && m6[1].length > 2 ? m6[1] : '';
}

/** Parte «from …» de una línea Received, sin la fecha del final (tras «;»), que tiene horas con «:». */
function receivedFrom(r) {
  return r.replace(/;[^;]*$/, '').split(/\sby\s/i)[0];
}

/** IP del servidor que figura en el «from» de una línea Received. */
function receivedIp(r) {
  const part = receivedFrom(r);
  return ipOf((part.match(/\[([^\]]+)\]/) || [])[1]) || ipOf(part.replace(/^from\s+\S+/i, ''));
}

/** IP privada o local (de la propia red, no dice de dónde viene el correo). */
function privateIp(ip) {
  if (!ip) return true;
  if (ip.includes(':')) return /^(::1?$|fe80:|f[cd][0-9a-f]{2}:)/i.test(ip);
  const [a, b] = ip.split('.').map(Number);
  return a === 10 || a === 127 || a === 0 || (a === 169 && b === 254) || (a === 192 && b === 168) || (a === 172 && b >= 16 && b <= 31) || (a === 100 && b >= 64 && b <= 127);
}

/**
 * IP de origen del correo: la del servidor que lo entregó a nuestra organización (la registran el
 * filtro de Exchange / Microsoft 365 y SPF) o, si no consta, el primer salto con una IP pública.
 * `client`: la IP del equipo del remitente, si su servidor la indica (X-Originating-IP).
 */
function originIp(list) {
  const get = (n) => list.filter(([k]) => k.toLowerCase() === n).map(([, v]) => v);
  const pub = (ip) => (ip && !privateIp(ip) ? ip : '');
  let ip = '', source = '';
  const tries = [
    ['x-ms-exchange-organization-originalclientipaddress', (v) => ipOf(v), 'Exchange'],
    ['authentication-results', (v) => ipOf((v.match(/sender ip is\s+(\S+)/i) || [])[1]), 'Authentication-Results'],
    ['received-spf', (v) => ipOf((v.match(/client-ip=([^;\s]+)/i) || [])[1]), 'Received-SPF'],
  ];
  for (const [h, f, label] of tries) {
    for (const v of get(h)) { ip = pub(f(v)); if (ip) { source = label; break; } }
    if (ip) break;
  }
  if (!ip) {
    // Received: del más antiguo al más reciente; el primero con una IP pública en su «from»
    for (const r of get('received').reverse()) {
      ip = pub(receivedIp(r));
      if (ip) { source = 'Received'; break; }
    }
  }
  const client = pub(ipOf(get('x-originating-ip')[0]));
  return { ip, source, client: client !== ip ? client : '' };
}

function originHtml(o) {
  if (!o.ip && !o.client) return '';
  const box = (label, ip, hint) => `<div class="hd-ip"><span class="hd-ip-l">${label}</span><button class="hd-ip-v" data-ip="${esc(ip)}" title="Copiar">${esc(ip)}</button><span class="hint">${hint}</span></div>`;
  return `<div class="hd-ips">${o.ip ? box('IP de origen', o.ip, `Servidor que entregó el correo (según ${esc(o.source)})`) : ''}${o.client ? box('IP del remitente', o.client, 'Equipo desde el que se escribió (X-Originating-IP)') : ''}</div>`;
}

/** ¿Comprobar SPF, DKIM y DMARC desde el equipo (DNS) cuando la cabecera no lo dice? (Configuración) */
const authLocalOn = () => localStorage.getItem('authLocal') !== '0';

/**
 * SPF, DKIM y DMARC según lo que comprobó el servidor que recibió el correo, leído de la cabecera:
 * Authentication-Results; si no está, ARC-Authentication-Results y, para SPF, Received-SPF y
 * X-MS-Exchange-Organization-SenderIdResult (agente Sender ID de Exchange Server).
 * Devuelve por cada uno { res, domain, detail, sources, from: 'server' } (res vacío: la cabecera no lo dice).
 */
function authCheck(list) {
  const get = (n) => list.filter(([k]) => k.toLowerCase() === n).map(([, v]) => v);
  const sources = [['Authentication-Results', get('authentication-results')], ['ARC-Authentication-Results', get('arc-authentication-results')]];
  const dom = (s) => (s || '').replace(/^.*@/, '').replace(/[>;\s].*$/, '').toLowerCase();
  const prop = { spf: /smtp\.mailfrom=([^\s;]+)/i, dkim: /header\.d=([^\s;]+)/i, dmarc: /header\.from=([^\s;]+)/i };
  const src = (name) => [`Cabecera ${name}, escrita por el servidor que recibió el correo`];
  const out = {};
  for (const k of ['spf', 'dkim', 'dmarc']) {
    out[k] = { res: '', domain: '', detail: '', sources: [], from: 'server' };
    for (const [name, vals] of sources) {
      // Cada resultado va separado por «;»: «dkim=pass (…) header.d=dominio»
      const parts = vals.flatMap((v) => v.split(';')).map((p) => p.trim()).filter((p) => new RegExp(`^${k}=`, 'i').test(p));
      if (!parts.length) continue;
      // DKIM puede llevar varias firmas: vale si alguna es correcta
      const best = parts.find((p) => /=pass\b/i.test(p)) || parts[0];
      out[k] = { res: (best.match(/=([a-z]+)/i) || [])[1]?.toLowerCase() || '', domain: dom((best.match(prop[k]) || [])[1]), detail: '', sources: src(name), from: 'server' };
      if (k === 'spf' && !out[k].domain) out[k].domain = dom((best.match(/smtp\.helo=([^\s;]+)/i) || [])[1]);
      break;
    }
  }
  if (!out.spf.res) {
    const r = get('received-spf')[0];
    const sid = get('x-ms-exchange-organization-senderidresult')[0];
    if (r) out.spf = { res: r.trim().split(/[\s(]/)[0].toLowerCase(), domain: dom((r.match(/domain of\s+(\S+)/i) || [])[1]), detail: '', sources: src('Received-SPF'), from: 'server' };
    else if (sid) out.spf = { res: sid.trim().toLowerCase(), domain: '', detail: '', sources: src('X-MS-Exchange-Organization-SenderIdResult'), from: 'server' };
  }
  return out;
}

/** Lo que dice la cabecera y, para lo que no diga, lo comprobado por el programa (`local`, de auth_check). */
function authMerge(hdr, local) {
  const out = {};
  for (const k of ['spf', 'dkim', 'dmarc']) out[k] = hdr[k].res || !local ? hdr[k] : { ...local[k], from: 'local' };
  return out;
}

/** ¿Falta algo que pueda comprobar el programa? */
const authNeedsLocal = (hdr) => authLocalOn() && ['spf', 'dkim', 'dmarc'].some((k) => !hdr[k].res);

/**
 * Tarjetas de SPF, DKIM y DMARC: cumple, no cumple, dudoso o sin dato, con el dominio, qué significa
 * y de dónde sale cada dato. `pending`: el programa aún está comprobando lo que falta.
 */
function authHtml(a, pending = false) {
  const D = (d) => (d ? `«${esc(d)}»` : 'el dominio');
  const text = {
    spf: {
      ok: (d) => `El servidor que lo entregó está autorizado por ${D(d)} para enviar su correo.`,
      bad: (d) => `${D(d)} no autoriza al servidor que lo entregó.`,
      soft: (d) => `${D(d)} dice que el servidor que lo entregó probablemente no está autorizado (softfail).`,
      none: (d) => `${D(d)} no publica registro SPF.`,
      mid: (d) => `${D(d)} no dice si el servidor que lo entregó está autorizado.`,
    },
    dkim: {
      ok: (d) => `Firmado por ${D(d)} y sin cambios por el camino.`,
      bad: (d) => `La firma de ${D(d)} no es válida, o el mensaje se modificó por el camino.`,
      none: () => 'El mensaje no viene firmado.',
      mid: () => 'No se ha podido verificar la firma.',
    },
    dmarc: {
      ok: (d) => `El remitente que se ve (${D(d)}) está respaldado por SPF o DKIM.`,
      bad: (d) => `El remitente que se ve (${D(d)}) no está respaldado ni por SPF ni por DKIM: posible suplantación.`,
      none: (d) => `${D(d)} no publica política DMARC.`,
      mid: (d) => `No se ha podido comprobar la política DMARC de ${D(d)}.`,
    },
  };
  const card = (k) => {
    const { res, domain, detail, sources = [], from } = a[k];
    const waiting = !res && pending;
    // Estado de la tarjeta y su texto
    let st, label, why;
    if (waiting) { st = 'none'; label = 'Comprobando…'; why = 'Consultando el DNS del remitente…'; }
    else if (!res) { st = 'none'; label = 'Sin dato'; why = authLocalOn() ? 'El servidor que lo recibió no dejó este resultado en la cabecera.' : 'El servidor que lo recibió no dejó este resultado en la cabecera, y la comprobación desde el equipo está desactivada en Configuración.'; }
    else if (res === 'pass') { st = 'ok'; label = 'Cumple'; why = text[k].ok(domain); }
    else if (['fail', 'hardfail'].includes(res) || (k === 'spf' && res === 'permerror')) { st = 'bad'; label = 'No cumple'; why = res === 'permerror' ? `El registro SPF de ${D(domain)} está mal escrito.` : text[k].bad(domain); }
    else if (res === 'softfail') { st = 'mid'; label = 'Dudoso'; why = text.spf.soft(domain); }
    else if (res === 'none') { st = 'mid'; label = k === 'dkim' ? 'Sin firma' : 'No publicado'; why = text[k].none(domain); }
    else if (res === 'unverifiable') { st = 'mid'; label = 'No verificable'; why = text[k].mid(domain); }
    else if (res === 'temperror') { st = 'none'; label = 'No comprobado'; why = 'No se pudo consultar el DNS en este momento.'; }
    else { st = 'mid'; label = 'Dudoso'; why = text[k].mid(domain); }
    if (detail && !waiting) why += ` <span class="hd-chk-d">${esc(detail)}</span>`;
    const who = !res ? '' : from === 'local' ? 'Comprobado por Globex MailC' : 'Según el servidor';
    const src = sources.length && !waiting ? `<div class="hd-chk-s"><b>${who}.</b> Fuentes:<ul>${sources.map((s) => `<li>${esc(s)}</li>`).join('')}</ul></div>` : '';
    const mark = waiting ? '…' : { ok: '✓', bad: '✗', mid: '?', none: '–' }[st];
    // Una línea por tarjeta; el porqué y las fuentes, al desplegarla
    return `<details class="hd-chk ${st}"><summary class="hd-chk-h" title="Pulse para ver el detalle y las fuentes"><span class="hd-chk-m">${mark}</span><b>${k.toUpperCase()}</b><span class="hd-chk-l">${label}</span></summary>
      <div class="hd-chk-w">${why}</div>${src}</details>`;
  };
  return `<div class="hd-checks">${card('spf')}${card('dkim')}${card('dmarc')}</div>`;
}

/** Resumen legible: remitente, autenticación (SPF/DKIM/DMARC) y servidores por los que pasó. */
function headerSummary(list, auth = null, pending = false) {
  const origin = originIp(list);
  const get = (n) => list.filter(([k]) => k.toLowerCase() === n).map(([, v]) => v);
  const first = (n) => get(n)[0] || '';
  const hops = get('received').map((r) => {
    const from = (r.match(/from\s+(\S+)(?:\s+\(([^)]*)\))?/i) || []);
    const by = (r.match(/by\s+(\S+)/i) || [])[1] || '';
    const when = r.includes(';') ? r.slice(r.lastIndexOf(';') + 1).trim() : '';
    const t = Date.parse(when);
    return { from: from[1] || '', ip: receivedIp(r), by, t: isNaN(t) ? null : t };
  }).reverse();
  const rows = [['De', first('from')], ['Responder a', first('reply-to')], ['Return-Path', first('return-path')], ['Para', first('to')], ['CC', first('cc')],
    ['Asunto', first('subject')], ['Fecha', first('date')], ['Message-ID', first('message-id')], ['Programa', first('x-mailer') || first('user-agent')]].filter(([, v]) => v);
  // La dirección real va entre <…>; el nombre visible puede imitar otra dirección
  const fromAddr = first('from').match(/<([^>]+)>/)?.[1] || first('from');
  const fromDom = (fromAddr.match(/@([^>\s]+)/) || [])[1]?.toLowerCase();
  const retDom = (first('return-path').match(/@([^>\s]+)/) || [])[1]?.toLowerCase();
  const warn = fromDom && retDom && !retDom.endsWith(fromDom) && !fromDom.endsWith(retDom)
    ? `<div class="hd-warn">${icon('warning')} El dominio del remitente (${esc(fromDom)}) no coincide con el de Return-Path (${esc(retDom)}). Es habitual en boletines y servicios de envío, pero también en suplantaciones.</div>` : '';
  const fmt = (t) => new Date(t).toLocaleString('es-ES', { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit', second: '2-digit' });
  const hopsHtml = hops.length ? `<table class="hd-hops"><tr><th>#</th><th>Desde</th><th>Por</th><th>Hora</th><th>Retraso</th></tr>${hops.map((h, i) => {
    const prev = i ? hops[i - 1].t : null;
    const d = h.t && prev ? Math.max(0, Math.round((h.t - prev) / 1000)) : null;
    const o = h.ip && h.ip === origin.ip;
    return `<tr${o ? ' class="hd-origin"' : ''}><td>${i + 1}</td><td>${esc(h.from)}${h.ip ? ` <span class="${o ? 'hd-ip-mark' : 'hint'}">[${esc(h.ip)}]</span>` : ''}</td><td>${esc(h.by)}</td><td>${h.t ? esc(fmt(h.t)) : ''}</td><td>${d === null ? '' : d < 60 ? `${d} s` : `${Math.round(d / 60)} min`}</td></tr>`;
  }).join('')}</table>` : '';
  // A la vista solo remitente, asunto y fecha; el resto y la ruta, plegados para dejar sitio a la cabecera
  const kv = (rs) => `<div class="hd-kv">${rs.map(([k, v]) => `<b>${esc(k)}</b><span>${esc(v)}</span>`).join('')}</div>`;
  const main = rows.filter(([k]) => ['De', 'Asunto', 'Fecha'].includes(k));
  const more = rows.filter((r) => !main.includes(r));
  return `${kv(main)}
    ${more.length ? `<details class="hd-more"><summary>Más datos del mensaje (${more.map(([k]) => k).join(', ')})</summary>${kv(more)}</details>` : ''}
    ${authHtml(auth || authCheck(list), pending)}${warn}
    ${hopsHtml ? `<details class="hd-more"><summary>Ruta del mensaje (${hops.length} ${hops.length === 1 ? 'salto' : 'saltos'})</summary>${hopsHtml}</details>` : ''}`;
}

/** Tras mover o eliminar desde «Ver cabecera»: se quita de la lista o se cierra su ventana. */
function afterSpamAction(account, id, kind) {
  if (location.pathname.endsWith('view.html')) { closeWindow().catch(() => {}); return; }
  if (typeof removeFromList === 'function' && S.cur?.acc === account) {
    const it = S.items.find((m) => m.id === id);
    if (it && kind !== 'block') removeFromList([it]);
    setTimeout(() => loadList(false, true), 1500);
  }
  if (typeof loadToday === 'function' && PM?.mod === 'today') setTimeout(() => loadToday(true), 1500);
}

/**
 * La ventana «Ver cabecera» se puede redimensionar desde la esquina inferior derecha y recuerda
 * el último tamaño. Se coloca en una posición fija para que la esquina siga al ratón.
 */
function headersResizable(ov) {
  const dlg = $('.dialog', ov);
  if (!dlg || IS_MOBILE) return;
  dlg.classList.add('hd-dialog');
  ov.classList.add('hd-ov');
  let size = null;
  try { size = JSON.parse(localStorage.getItem('hdSize') || 'null'); } catch { /* tamaño guardado ilegible */ }
  const w = Math.min(size?.w || 900, innerWidth - 40);
  const h = Math.min(size?.h || Math.round(innerHeight * 0.85), innerHeight - 40);
  const left = Math.max(20, Math.round((innerWidth - w) / 2));
  const top = Math.max(20, Math.round((innerHeight - h) / 2));
  Object.assign(dlg.style, { width: `${w}px`, height: `${h}px`, left: `${left}px`, top: `${top}px`,
    maxWidth: `calc(100vw - ${left + 10}px)`, maxHeight: `calc(100vh - ${top + 10}px)` });
  let t;
  new ResizeObserver(() => {
    clearTimeout(t);
    t = setTimeout(() => {
      // Solo si el usuario lo ha cambiado (no el tamaño con el que se abrió, quizá recortado a la pantalla)
      if (!document.body.contains(dlg) || (Math.abs(dlg.offsetWidth - w) < 2 && Math.abs(dlg.offsetHeight - h) < 2)) return;
      localStorage.setItem('hdSize', JSON.stringify({ w: Math.round(dlg.offsetWidth), h: Math.round(dlg.offsetHeight) }));
    }, 300);
  }).observe(dlg);
}

/** Diálogo «Ver cabecera» de un mensaje, con su puntuación de spam y qué hacer con él. */
async function showHeaders(account, id, subject, folder) {
  let raw;
  try { raw = await invoke('get_headers', { account, id }); } catch (e) { return toast(`No se pudo obtener la cabecera: ${e}`, true); }
  if (!raw || !raw.trim()) {
    return dialog('Cabecera del mensaje', `<p>Este mensaje no tiene encabezados de Internet.</p><p class="hint">Es lo normal en los mensajes enviados desde este buzón, los borradores y los que se crearon dentro de la organización sin pasar por Internet.</p>`, [{ label: 'Cerrar', primary: true }], 460);
  }
  const parsed = parseHeaders(raw);
  // SPF/DKIM/DMARC: lo que diga la cabecera al momento; lo que falte, comprobado por el programa (DNS)
  const hdrAuth = authCheck(parsed);
  const pending = authNeedsLocal(hdrAuth);
  const sp = typeof spamScore === 'function' ? spamScore(parsed, hdrAuth) : null;
  const ctx = { account, id, folder, onDone: (kind) => afterSpamAction(account, id, kind) };
  const p = dialog(`Cabecera: ${subject || '(sin asunto)'}`, `<div class="hd-wrap"><div class="hd-info">${originHtml(originIp(parsed))}${sp ? spamPanelHtml(sp) : ''}${headerSummary(parsed, hdrAuth, pending)}</div>
    <div class="hd-sub">Cabecera completa</div><textarea class="hd-raw" readonly spellcheck="false">${esc(raw.trim())}</textarea></div>`,
    [...(sp ? [{ label: 'Aplicar', primary: true, onClick: async (close, el, ov) => { el.disabled = true; if (await applySpamChoice(ov, ctx)) close(true); else el.disabled = false; } }] : []),
      { label: 'Copiar', onClick: async (_c, el) => { await navigator.clipboard.writeText(raw.trim()).catch(() => {}); el.textContent = 'Copiado'; setTimeout(() => (el.textContent = 'Copiar'), 1500); } },
      { label: 'Cerrar', primary: !sp }], 900);
  const ov = $$('.overlay').pop();
  headersResizable(ov);
  if (pending) {
    // Si el usuario ya ha elegido qué hacer con el correo, no se le cambia la elección
    ov.addEventListener('change', (e) => { if (e.target.closest('.sp-actions')) ov._spTouched = true; });
    invoke('auth_check', { account, id, headers: raw })
      .then((local) => {
        if (!document.body.contains(ov)) return;
        const auth = authMerge(hdrAuth, local);
        // Las tarjetas que el usuario ya tenga desplegadas siguen desplegadas
        const open = $$('.hd-checks details', ov).map((d) => d.open);
        $('.hd-checks', ov).outerHTML = authHtml(auth);
        $$('.hd-checks details', ov).forEach((d, i) => { if (open[i]) d.open = true; });
        if (sp) spamPanelUpdate(ov, spamScore(parsed, auth));
      })
      .catch((err) => {
        if (!document.body.contains(ov)) return;
        $('.hd-checks', ov).outerHTML = authHtml(hdrAuth);
        $('.hd-checks', ov).insertAdjacentHTML('afterend', `<div class="hint">No se pudo comprobar desde el equipo: ${esc(String(err))}</div>`);
      });
  }
  // Pulsar la IP la copia
  document.querySelectorAll('.hd-ip-v').forEach((b) => b.addEventListener('click', async () => {
    await navigator.clipboard.writeText(b.dataset.ip).catch(() => {});
    const t = b.textContent; b.textContent = 'Copiada'; setTimeout(() => (b.textContent = t), 1200);
  }));
  return p;
}
