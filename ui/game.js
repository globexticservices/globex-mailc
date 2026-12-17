// «Defensa hexagonal»: juego escondido en Ayuda → Acerca de (pulsar 5 veces el icono, o escribir
// «globex» con la ventana abierta). Mata-marcianos de estilo retro con los colores del logo de
// Globex: oleadas de hexágonos facetados que bajan en formación, escudos con las letras G L O B E X
// que se van rompiendo, y el racimo de hexágonos del logo cruzando arriba como premio.
// Controles: ← → (o A D) moverse, Espacio disparar, P pausa, M sonido, Esc salir.

const GX = {
  W: 800, H: 600,
  colors: { red: '#E00010', orange: '#F09000', yellow: '#F0B030', green: '#40A020', blue: '#0090E0', navy: '#0070B0', purple: '#8E3FB8', teal: '#30A060' },
  font: {
    G: ['.###.', '#...#', '#....', '#.###', '#...#', '#...#', '.###.'],
    L: ['#....', '#....', '#....', '#....', '#....', '#....', '#####'],
    O: ['.###.', '#...#', '#...#', '#...#', '#...#', '#...#', '.###.'],
    B: ['####.', '#...#', '#...#', '####.', '#...#', '#...#', '####.'],
    E: ['#####', '#....', '#....', '####.', '#....', '#....', '#####'],
    X: ['#...#', '#...#', '.#.#.', '..#..', '.#.#.', '#...#', '#...#'],
  },
  st: null,
};
GX.letterColor = { G: GX.colors.red, L: GX.colors.orange, O: GX.colors.green, B: GX.colors.blue, E: '#C9CED8', X: GX.colors.purple };
// Filas de enemigos, de arriba abajo: color y puntos
GX.rows = [[GX.colors.purple, 40], [GX.colors.red, 30], [GX.colors.orange, 20], [GX.colors.green, 15], [GX.colors.blue, 10]];

function gxShade(hex, f) {
  const n = parseInt(hex.slice(1), 16);
  const ch = (v) => Math.max(0, Math.min(255, Math.round(f > 0 ? v + (255 - v) * f : v * (1 + f))));
  return `rgb(${ch(n >> 16)},${ch((n >> 8) & 255)},${ch(n & 255)})`;
}

// ---------------------------------------------------------------- sonido (sintetizado, sin archivos)
function gxSound(kind) {
  const s = GX.st;
  if (!s || s.muted) return;
  try {
    s.audio = s.audio || new (window.AudioContext || window.webkitAudioContext)();
    const a = s.audio, t = a.currentTime;
    const o = a.createOscillator(), g = a.createGain();
    o.connect(g); g.connect(a.destination);
    const P = {
      shot: ['square', 880, 440, 0.08, 0.05], hit: ['triangle', 520, 90, 0.16, 0.12], boom: ['sawtooth', 160, 30, 0.6, 0.18],
      step0: ['square', 110, 110, 0.06, 0.05], step1: ['square', 98, 98, 0.06, 0.05], bonus: ['sine', 660, 990, 0.35, 0.08],
      zap: ['square', 300, 200, 0.05, 0.02], life: ['sine', 523, 1046, 0.4, 0.1],
    }[kind];
    if (!P) return;
    const [type, f0, f1, dur, vol] = P;
    o.type = type;
    o.frequency.setValueAtTime(f0, t);
    o.frequency.exponentialRampToValueAtTime(Math.max(20, f1), t + dur);
    g.gain.setValueAtTime(vol, t);
    g.gain.exponentialRampToValueAtTime(0.0001, t + dur);
    o.start(t); o.stop(t + dur + 0.02);
  } catch { /* sin audio */ }
}

// ---------------------------------------------------------------- dibujo
/** Hexágono facetado como los del logo: tres caras (arriba clara, izquierda, derecha oscura). `spin` alterna el sombreado. */
function gxHex(c, x, y, r, color, spin) {
  const pts = [];
  for (let i = 0; i < 6; i++) { const a = Math.PI / 6 + i * Math.PI / 3; pts.push([x + r * Math.cos(a), y + r * Math.sin(a)]); }
  // pts: 0 abajo-dcha, 1 abajo, 2 abajo-izq, 3 arriba-izq, 4 arriba, 5 arriba-dcha
  const faces = [[[x, y], pts[3], pts[4], pts[5]], [[x, y], pts[1], pts[2], pts[3]], [[x, y], pts[5], pts[0], pts[1]]];
  const shades = spin ? [-0.25, 0.35, 0] : [0.35, 0, -0.3];
  faces.forEach((f, i) => {
    c.beginPath(); c.moveTo(f[0][0], f[0][1]); for (let k = 1; k < f.length; k++) c.lineTo(f[k][0], f[k][1]); c.closePath();
    c.fillStyle = gxShade(color, shades[i]); c.fill();
  });
}

function gxShip(c, x, y, flash) {
  c.save();
  c.translate(x, y);
  // cuerpo
  c.beginPath(); c.moveTo(0, -18); c.lineTo(22, 10); c.lineTo(14, 14); c.lineTo(-14, 14); c.lineTo(-22, 10); c.closePath();
  const g = c.createLinearGradient(0, -18, 0, 14); g.addColorStop(0, '#2FA8F0'); g.addColorStop(1, GX.colors.navy);
  c.fillStyle = flash ? '#fff' : g; c.fill();
  // insignia «G» del icono de la aplicación
  c.beginPath(); c.arc(0, 2, 7, 0, Math.PI * 2); c.fillStyle = '#1d2a44'; c.fill();
  c.fillStyle = '#fff'; c.font = 'bold 10px "Segoe UI", sans-serif'; c.textAlign = 'center'; c.textBaseline = 'middle'; c.fillText('G', 0, 2.5);
  // motores
  c.fillStyle = GX.colors.orange; c.fillRect(-12, 14, 6, 3 + Math.random() * 3); c.fillRect(6, 14, 6, 3 + Math.random() * 3);
  c.restore();
}

function gxPixelText(c, text, x, y, px, colorOf) {
  let cx = x;
  for (const ch of text) {
    const bm = GX.font[ch];
    if (bm) {
      c.fillStyle = colorOf(ch);
      bm.forEach((row, j) => [...row].forEach((v, i) => { if (v === '#') c.fillRect(cx + i * px, y + j * px, px - 1, px - 1); }));
    }
    cx += 6 * px;
  }
}

// ---------------------------------------------------------------- estado
function gxShields() {
  // Seis escudos con las letras G L O B E X; cada «píxel» de la letra son 2×2 bloques destructibles de 4 px
  const out = [];
  const letters = 'GLOBEX';
  const cell = 4, sub = 2, lw = 5 * sub * cell, gap = (GX.W - 6 * lw) / 7;
  [...letters].forEach((L, n) => {
    const x0 = gap + n * (lw + gap), y0 = 452;
    GX.font[L].forEach((row, j) => [...row].forEach((v, i) => {
      if (v !== '#') return;
      for (let a = 0; a < sub; a++) for (let b = 0; b < sub; b++) out.push({ x: x0 + (i * sub + a) * cell, y: y0 + (j * sub + b) * cell, s: cell, color: GX.letterColor[L], hp: 2 });
    }));
  });
  return out;
}

function gxWave(s) {
  s.enemies = [];
  const cols = 10, top = 70 + Math.min(5, s.wave - 1) * 14;
  GX.rows.forEach(([color, pts], r) => {
    for (let i = 0; i < cols; i++) s.enemies.push({ x: 130 + i * 52, y: top + r * 42, color, pts, alive: true });
  });
  s.total = s.enemies.length;
  s.dir = 1; s.stepT = 0; s.spin = false; s.stepN = 0;
  s.eShots = []; s.shots = [];
  s.mother = null; s.motherT = 18 + Math.random() * 10;
  s.banner = `OLEADA ${s.wave}`; s.bannerT = 1.6;
}

function gxNew() {
  const s = GX.st;
  Object.assign(s, { mode: 'play', score: 0, lives: 3, wave: 1, nextLife: 1500, px: GX.W / 2, dead: 0, sparks: [], floats: [] });
  s.shields = gxShields();
  gxWave(s);
}

// ---------------------------------------------------------------- lógica
function gxBoom(s, x, y, color, n = 14) {
  for (let i = 0; i < n; i++) {
    const a = Math.random() * Math.PI * 2, v = 60 + Math.random() * 160;
    s.sparks.push({ x, y, vx: Math.cos(a) * v, vy: Math.sin(a) * v, t: 0.5 + Math.random() * 0.4, color });
  }
}

function gxHitShield(s, x, y, w, h) {
  for (const b of s.shields) {
    if (b.hp > 0 && x < b.x + b.s && x + w > b.x && y < b.y + b.s && y + h > b.y) {
      b.hp--;
      // el impacto también desgasta lo de alrededor
      for (const o of s.shields) if (o !== b && o.hp > 0 && Math.abs(o.x - b.x) <= 4 && Math.abs(o.y - b.y) <= 4 && Math.random() < 0.4) o.hp--;
      return true;
    }
  }
  return false;
}

function gxUpdate(dt) {
  const s = GX.st;
  for (const p of s.sparks) { p.x += p.vx * dt; p.y += p.vy * dt; p.vy += 200 * dt; p.t -= dt; }
  s.sparks = s.sparks.filter((p) => p.t > 0);
  for (const f of s.floats) { f.y -= 30 * dt; f.t -= dt; }
  s.floats = s.floats.filter((f) => f.t > 0);
  if (s.bannerT > 0) s.bannerT -= dt;
  if (s.mode !== 'play') return;

  // Jugador
  if (s.dead > 0) {
    s.dead -= dt;
    if (s.dead <= 0) {
      if (s.lives <= 0) { s.mode = 'over'; gxSaveHigh(); return; }
      s.px = GX.W / 2; s.eShots = [];
    }
  } else {
    const k = s.keys;
    const v = 330;
    if (k.left) s.px -= v * dt;
    if (k.right) s.px += v * dt;
    s.px = Math.max(26, Math.min(GX.W - 26, s.px));
    s.cool -= dt;
    if (k.fire && s.cool <= 0 && s.shots.length < 1 + (s.wave >= 4 ? 1 : 0)) {
      s.shots.push({ x: s.px, y: GX.H - 64 });
      s.cool = 0.28;
      gxSound('shot');
    }
  }

  // Disparos del jugador
  for (const b of s.shots) b.y -= 620 * dt;
  s.shots = s.shots.filter((b) => {
    if (b.y < 30) return false;
    if (gxHitShield(s, b.x - 1, b.y - 8, 3, 10)) return false;
    for (const e of s.enemies) {
      if (e.alive && Math.abs(e.x - b.x) < 16 && Math.abs(e.y - b.y) < 16) {
        e.alive = false; s.score += e.pts; gxBoom(s, e.x, e.y, e.color); gxSound('hit');
        return false;
      }
    }
    if (s.mother && Math.abs(s.mother.x - b.x) < 34 && Math.abs(s.mother.y - b.y) < 18) {
      const pts = [100, 150, 200, 300][Math.floor(Math.random() * 4)];
      s.score += pts; s.floats.push({ x: s.mother.x, y: s.mother.y, text: `+${pts}`, t: 1.2 });
      gxBoom(s, s.mother.x, s.mother.y, GX.colors.yellow, 30); gxSound('bonus'); s.mother = null;
      return false;
    }
    for (const z of s.eShots) if (!z.gone && Math.abs(z.x - b.x) < 6 && Math.abs(z.y - b.y) < 10) { z.gone = true; gxSound('zap'); return false; }
    return true;
  });
  s.eShots = s.eShots.filter((z) => !z.gone);

  // Vida extra
  if (s.score >= s.nextLife) { s.lives = Math.min(6, s.lives + 1); s.nextLife += 2500; s.floats.push({ x: s.px, y: GX.H - 80, text: '¡Vida extra!', t: 1.5 }); gxSound('life'); }

  // Formación enemiga: avanza a saltos, más rápido cuantos menos quedan
  const alive = s.enemies.filter((e) => e.alive);
  if (!alive.length) { s.wave++; s.score += 100; gxWave(s); return; }
  const interval = Math.max(0.035, (0.08 + 0.75 * (alive.length / s.total)) * Math.pow(0.88, s.wave - 1));
  s.stepT += dt;
  if (s.stepT >= interval) {
    s.stepT = 0;
    s.spin = !s.spin;
    gxSound(s.stepN++ % 2 ? 'step1' : 'step0');
    const minX = Math.min(...alive.map((e) => e.x)), maxX = Math.max(...alive.map((e) => e.x));
    if ((s.dir > 0 && maxX + 10 > GX.W - 24) || (s.dir < 0 && minX - 10 < 24)) {
      s.dir = -s.dir;
      for (const e of alive) e.y += 18;
    } else for (const e of alive) e.x += 10 * s.dir;
    // Disparan los de abajo de cada columna
    const maxShots = Math.min(6, 2 + s.wave);
    if (s.eShots.length < maxShots && Math.random() < Math.min(0.75, 0.4 + 0.06 * s.wave)) {
      const cols = {};
      for (const e of alive) { const k = Math.round(e.x); if (!cols[k] || cols[k].y < e.y) cols[k] = e; }
      const bottom = Object.values(cols);
      // Prefiere al que está encima del jugador
      const near = bottom.filter((e) => Math.abs(e.x - s.px) < 60);
      const pool = near.length && Math.random() < 0.35 ? near : bottom;
      const shooter = pool[Math.floor(Math.random() * pool.length)];
      if (shooter) s.eShots.push({ x: shooter.x, y: shooter.y + 14, color: shooter.color, ph: Math.random() * 6, v: 190 + 18 * s.wave + Math.random() * 60 });
    }
  }
  // Los enemigos se comen los escudos al pasar y, si llegan abajo, se acabó
  for (const e of alive) {
    for (const b of s.shields) if (b.hp > 0 && Math.abs(b.x - e.x) < 16 && Math.abs(b.y - e.y) < 16) b.hp = 0;
    if (e.y > GX.H - 80) { s.lives = 0; s.dead = 1.2; gxBoom(s, s.px, GX.H - 50, GX.colors.blue, 40); gxSound('boom'); s.enemies.forEach((x) => (x.alive = false)); return; }
  }

  // Disparos enemigos
  for (const z of s.eShots) { z.y += z.v * dt; z.ph += dt * 20; }
  s.eShots = s.eShots.filter((z) => {
    if (z.y > GX.H - 20) return false;
    if (gxHitShield(s, z.x - 2, z.y - 6, 4, 10)) return false;
    if (s.dead <= 0 && Math.abs(z.x - s.px) < 18 && z.y > GX.H - 62 && z.y < GX.H - 30) {
      s.lives--; s.dead = 1.4; gxBoom(s, s.px, GX.H - 46, GX.colors.blue, 40); gxSound('boom');
      return false;
    }
    return true;
  });

  // Racimo de hexágonos (premio)
  s.motherT -= dt;
  if (!s.mother && s.motherT <= 0 && alive.length > 6) {
    const fromLeft = Math.random() < 0.5;
    s.mother = { x: fromLeft ? -40 : GX.W + 40, y: 46, v: fromLeft ? 120 : -120, rot: 0 };
    s.motherT = 20 + Math.random() * 12;
  }
  if (s.mother) {
    s.mother.x += s.mother.v * dt; s.mother.rot += dt;
    if (s.mother.x < -60 || s.mother.x > GX.W + 60) s.mother = null;
  }
}

function gxSaveHigh() {
  const s = GX.st;
  if (s.score > s.high) { s.high = s.score; s.newHigh = true; localStorage.setItem('gxHigh', String(s.high)); }
}

function gxDraw() {
  const s = GX.st, c = s.ctx;
  // Fondo: azul noche con estrellas
  const g = c.createLinearGradient(0, 0, 0, GX.H); g.addColorStop(0, '#070b18'); g.addColorStop(1, '#101a33');
  c.fillStyle = g; c.fillRect(0, 0, GX.W, GX.H);
  for (const st of s.stars) {
    st.y += st.v * (s.mode === 'paused' ? 0 : 1 / 60); if (st.y > GX.H) { st.y = 0; st.x = Math.random() * GX.W; }
    c.fillStyle = `rgba(255,255,255,${st.a})`; c.fillRect(st.x, st.y, st.s, st.s);
  }

  if (s.mode === 'title') return gxDrawTitle(c, s);

  // Marcador
  c.font = 'bold 16px "Segoe UI", sans-serif'; c.textBaseline = 'top'; c.textAlign = 'left';
  c.fillStyle = '#9fb3d9'; c.fillText('PUNTOS', 18, 10); c.fillStyle = '#fff'; c.fillText(String(s.score).padStart(5, '0'), 86, 10);
  c.textAlign = 'center'; c.fillStyle = '#9fb3d9'; c.fillText(`RÉCORD  `, GX.W / 2 - 30, 10); c.fillStyle = GX.colors.yellow; c.fillText(String(Math.max(s.high, s.score)).padStart(5, '0'), GX.W / 2 + 34, 10);
  c.textAlign = 'right'; c.fillStyle = '#9fb3d9'; c.fillText(`OLEADA ${s.wave}`, GX.W - 18, 10);

  // Escudos
  for (const b of s.shields) if (b.hp > 0) { c.fillStyle = b.hp > 1 ? b.color : gxShade(b.color, -0.45); c.fillRect(b.x, b.y, b.s, b.s); }
  // Enemigos
  for (const e of s.enemies) if (e.alive) gxHex(c, e.x, e.y, 15, e.color, s.spin);
  // Racimo del logo
  if (s.mother) {
    const m = s.mother, sp = Math.floor(m.rot * 4) % 2 === 0;
    [[0, 0, GX.colors.red], [-17, 8, GX.colors.orange], [17, 8, GX.colors.green], [-9, -12, GX.colors.yellow], [9, -12, GX.colors.blue], [0, 16, GX.colors.purple]]
      .forEach(([dx, dy, col]) => gxHex(c, m.x + dx, m.y + dy, 10, col, sp));
  }
  // Disparos
  c.fillStyle = '#fff6c2';
  for (const b of s.shots) c.fillRect(b.x - 1.5, b.y - 10, 3, 12);
  for (const z of s.eShots) {
    c.strokeStyle = z.color; c.lineWidth = 2.5; c.beginPath();
    for (let k = 0; k < 4; k++) c.lineTo(z.x + (k % 2 ? 3 : -3) * Math.sin(z.ph), z.y - 10 + k * 4);
    c.stroke();
  }
  // Jugador
  if (s.dead <= 0) gxShip(c, s.px, GX.H - 50, false);
  else if (s.lives > 0 && Math.floor(s.dead * 8) % 2) gxShip(c, GX.W / 2, GX.H - 50, false);
  // Suelo y vidas
  c.fillStyle = GX.colors.navy; c.fillRect(0, GX.H - 26, GX.W, 2);
  for (let i = 0; i < Math.max(0, s.lives - (s.dead > 0 ? 0 : 1)); i++) { c.save(); c.translate(30 + i * 34, GX.H - 12); c.scale(0.55, 0.55); gxShip(c, 0, 0, false); c.restore(); }
  c.textAlign = 'right'; c.textBaseline = 'middle'; c.font = '12px "Segoe UI", sans-serif'; c.fillStyle = '#5f7299';
  c.fillText(`P pausa · M sonido ${s.muted ? 'no' : 'sí'} · Esc salir`, GX.W - 14, GX.H - 12);
  // Chispas y textos
  for (const p of s.sparks) { c.globalAlpha = Math.max(0, Math.min(1, p.t * 2)); c.fillStyle = p.color; c.fillRect(p.x, p.y, 3, 3); }
  c.globalAlpha = 1;
  c.textAlign = 'center'; c.font = 'bold 18px "Segoe UI", sans-serif';
  for (const f of s.floats) { c.globalAlpha = Math.min(1, f.t); c.fillStyle = GX.colors.yellow; c.fillText(f.text, f.x, f.y); }
  c.globalAlpha = 1;
  if (s.bannerT > 0 && s.mode === 'play') gxCenter(c, s.banner, 'Prepárese', GX.colors.blue);
  if (s.mode === 'paused') gxCenter(c, 'PAUSA', 'P o Espacio para seguir', GX.colors.orange);
  if (s.mode === 'over') gxCenter(c, 'FIN DE LA PARTIDA', `${s.score} puntos${s.newHigh ? ' · ¡nuevo récord!' : ''} · Espacio para jugar otra vez`, GX.colors.red);
}

function gxCenter(c, big, small, color) {
  c.fillStyle = 'rgba(7,11,24,0.72)'; c.fillRect(0, GX.H / 2 - 60, GX.W, 110);
  c.textAlign = 'center'; c.textBaseline = 'middle';
  c.font = 'bold 40px "Segoe UI", sans-serif'; c.fillStyle = color; c.fillText(big, GX.W / 2, GX.H / 2 - 18);
  c.font = '16px "Segoe UI", sans-serif'; c.fillStyle = '#d6def0'; c.fillText(small, GX.W / 2, GX.H / 2 + 24);
}

function gxDrawTitle(c, s) {
  const px = 12, w = 6 * 6 * px - px;
  gxPixelText(c, 'GLOBEX', (GX.W - w) / 2, 90, px, (ch) => GX.letterColor[ch]);
  c.textAlign = 'center'; c.textBaseline = 'middle';
  c.font = 'bold 30px "Segoe UI", sans-serif'; c.fillStyle = '#fff'; c.fillText('DEFENSA HEXAGONAL', GX.W / 2, 216);
  const t = performance.now() / 400;
  GX.rows.forEach(([col, pts], i) => {
    const y = 278 + i * 40;
    gxHex(c, GX.W / 2 - 70, y, 14, col, Math.floor(t + i) % 2 === 0);
    c.font = '18px "Segoe UI", sans-serif'; c.fillStyle = '#d6def0'; c.textAlign = 'left'; c.fillText(`= ${pts} puntos`, GX.W / 2 - 40, y);
  });
  c.textAlign = 'center';
  c.fillStyle = '#9fb3d9'; c.font = '15px "Segoe UI", sans-serif';
  c.fillText('← →  moverse     Espacio  disparar     P  pausa     M  sonido     Esc  salir', GX.W / 2, 500);
  if (Math.floor(t) % 2 === 0) { c.font = 'bold 20px "Segoe UI", sans-serif'; c.fillStyle = GX.colors.yellow; c.fillText('Pulse Espacio para empezar', GX.W / 2, 540); }
  if (s.high) { c.font = '14px "Segoe UI", sans-serif'; c.fillStyle = '#9fb3d9'; c.fillText(`Récord: ${s.high} puntos`, GX.W / 2, 572); }
}

// ---------------------------------------------------------------- ventana del juego
function openGame() {
  if (GX.st) return;
  const ov = document.createElement('div');
  ov.className = 'gx-overlay';
  ov.innerHTML = `<div class="gx-frame"><canvas width="${GX.W}" height="${GX.H}"></canvas><button class="gx-close" title="Salir (Esc)">✕</button></div>`;
  document.body.appendChild(ov);
  const canvas = ov.querySelector('canvas');
  const s = GX.st = {
    ov, ctx: canvas.getContext('2d'), mode: 'title', keys: {}, cool: 0, high: +localStorage.getItem('gxHigh') || 0,
    muted: localStorage.getItem('gxMuted') === '1', sparks: [], floats: [], shields: [], enemies: [], shots: [], eShots: [],
    stars: Array.from({ length: 90 }, () => ({ x: Math.random() * GX.W, y: Math.random() * GX.H, v: 6 + Math.random() * 24, s: Math.random() < 0.2 ? 2 : 1, a: 0.3 + Math.random() * 0.6 })),
  };
  const keymap = { ArrowLeft: 'left', a: 'left', A: 'left', ArrowRight: 'right', d: 'right', D: 'right', ' ': 'fire' };
  s.onKey = (e) => {
    // El juego se queda con todas las teclas mientras está abierto
    e.stopImmediatePropagation();
    const down = e.type === 'keydown';
    if (keymap[e.key]) { e.preventDefault(); s.keys[keymap[e.key]] = down; }
    if (!down) return;
    if (e.key === 'Escape') { e.preventDefault(); return closeGame(); }
    if (e.key === 'm' || e.key === 'M') { s.muted = !s.muted; localStorage.setItem('gxMuted', s.muted ? '1' : '0'); }
    if ((e.key === 'p' || e.key === 'P') && (s.mode === 'play' || s.mode === 'paused')) s.mode = s.mode === 'play' ? 'paused' : 'play';
    if (e.key === ' ' && !e.repeat) {
      if (s.mode === 'title' || s.mode === 'over') { gxNew(); s.keys.fire = false; s.cool = 0.3; }
      else if (s.mode === 'paused') s.mode = 'play';
    }
  };
  s.onBlur = () => { s.keys = {}; if (s.mode === 'play') s.mode = 'paused'; };
  window.addEventListener('keydown', s.onKey, true);
  window.addEventListener('keyup', s.onKey, true);
  window.addEventListener('blur', s.onBlur);
  ov.querySelector('.gx-close').addEventListener('click', closeGame);
  let last = performance.now(), acc = 0;
  const loop = (now) => {
    if (GX.st !== s) return;
    acc += Math.min(0.25, (now - last) / 1000);
    last = now;
    while (acc >= 1 / 60) { gxUpdate(1 / 60); acc -= 1 / 60; }
    gxDraw();
    s.raf = requestAnimationFrame(loop);
  };
  s.raf = requestAnimationFrame(loop);
}

function closeGame() {
  const s = GX.st;
  if (!s) return;
  if (s.mode === 'play' || s.mode === 'paused') gxSaveHigh();
  cancelAnimationFrame(s.raf);
  window.removeEventListener('keydown', s.onKey, true);
  window.removeEventListener('keyup', s.onKey, true);
  window.removeEventListener('blur', s.onBlur);
  try { s.audio?.close(); } catch { /* */ }
  s.ov.remove();
  GX.st = null;
}

/** Enlaza el acceso escondido en la ventana «Acerca de»: 5 pulsaciones en el icono o escribir «globex». */
function wireGameEgg(ov) {
  const ico = ov.querySelector('#aboutIcon');
  let clicks = 0, timer = 0, typed = '';
  ico?.addEventListener('click', () => {
    clicks++;
    clearTimeout(timer);
    timer = setTimeout(() => (clicks = 0), 1500);
    ico.style.transform = `rotate(${clicks * 72}deg)`;
    if (clicks >= 5) { clicks = 0; ico.style.transform = ''; openGame(); }
  });
  const onType = (e) => {
    if (!document.body.contains(ov)) return window.removeEventListener('keydown', onType, true);
    if (GX.st || e.key.length !== 1) return;
    typed = (typed + e.key.toLowerCase()).slice(-6);
    if (typed === 'globex') { typed = ''; openGame(); }
  };
  window.addEventListener('keydown', onType, true);
}
