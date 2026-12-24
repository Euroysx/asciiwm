import scenes from './scenes.js';

const $ = id => document.getElementById(id);
const all = (what, where = document) => [...where.querySelectorAll(what)];
const make = (tag, props = {}, ...kids) => { const e = Object.assign(document.createElement(tag), props); e.append(...kids); return e; };
const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
const calm = matchMedia('(prefers-reduced-motion: reduce)').matches;
const REPO = 'https://github.com/Euroysx/asciiwm';

// The ten on the wall, and what each does with your mouse.
const LINES = {
  whale: 'follows the light you carry, and has to swim wide to turn.',
  dragon: 'hunts the burning pearl. You are the pearl.',
  spider: 'feels every touch of the web, and comes to look.',
  ufo: 'is yours to fly. Park the beam over a cow.',
  koi: 'come to the ripples. They think you have food.',
  matrix: 'has to flow around you.',
  eye: 'watches you. Only you.',
  kraken: 'reaches for the little submarine. Guess who steers it.',
  titan: 'looks over the wall. His eyes never leave you.',
  angler: 'comes closer when you hold still. You are the light on its line.',
};

// ------------------------------------------------------------------ whoever lives behind the windows
const live = $('live');
const number = name => scenes.findIndex(s => s[0] === name);
const order = [...Object.keys(LINES).map(number), ...scenes.keys()].filter((n, i, a) => n >= 0 && a.indexOf(n) === i);
let now = -1, chosen = false, worker;

function size() {
  // The scenes are drawn for a wide screen: small windows get a scaled one, huge ones are capped.
  const w = innerWidth, h = innerHeight;
  const k = Math.max((h > w ? 720 : 960) / w, Math.min(1, Math.sqrt(1920 * 1080 / (w * h))));
  return [Math.round(w * k), Math.round(h * k)];
}

function show(n) {
  if (n < 0 || n === now) return;
  now = n;
  const [name, accent] = scenes[n];
  document.documentElement.style.setProperty('--accent', accent);
  all('.sign').forEach(el => el.paint?.(accent));
  $('name').textContent = $('who').textContent = name;
  $('what').textContent = LINES[name] ?? 'knows where your mouse is. Move it.';
  document.body.style.backgroundImage = `url(media/${name}.webp)`;
  const strip = $('strip'), tile = strip.children[order.indexOf(n)];
  for (const b of strip.children) b.setAttribute('aria-pressed', b === tile);
  if (tile) strip.scrollTo({ left: tile.offsetLeft - strip.offsetLeft - (strip.clientWidth - tile.offsetWidth) / 2, behavior: calm ? 'auto' : 'smooth' });
  worker?.postMessage({ scene: n, size: size() });
}
const pick = n => { chosen = true; show(n); };
const step = by => pick(order[(order.indexOf(now) + by + order.length) % order.length]);

// The picture of the scene is behind the live one, so without that it just shows.
function still(why) {
  console.warn('live background unavailable:', why);
  live.hidden = true;
  worker = null;
}
try {
  const off = live.transferControlToOffscreen();
  worker = new Worker('worker.js');
  worker.onmessage = e => e.data.failed ? still(e.data.failed) : live.classList.add('on');
  worker.onerror = e => still(e.message);
  worker.postMessage({ canvas: off }, [off]);
} catch (e) {
  still(e);
}

// ------------------------------------------------------------------ the camera
const world = $('world'), BAR = 56;
const places = Object.fromEntries(all('.place').map(el => {
  const [x, y, w, h] = el.dataset.at.split(' ').map(Number);
  return [el.id, { el, x, y, w, h, scene: el.dataset.scene }];
}));
const TOUR = ['home', 'scenes', 'desktop', 'lock', 'install'];
const cam = { x: 0, y: 0, z: 1 };
let free = false, flight = 0, touring = 0, back = null, here = 'home';

function look() {
  world.style.transform = `translate(${innerWidth / 2}px, ${(innerHeight + BAR) / 2}px) scale(${cam.z}) translate(${-cam.x}px, ${-cam.y}px)`;
  $('zoom').textContent = Math.round(cam.z * 100) + '%';
  world.classList.toggle('far', cam.z < .5);
  let best = Infinity, near = here;
  for (const [id, p] of Object.entries(places)) {
    const d = Math.hypot((p.x - cam.x) / p.w, (p.y - cam.y) / p.h);
    if (d < best) best = d, near = id;
  }
  here = near;
  for (const a of all('#bar nav a, #bar .brand')) {
    const on = a.hash === '#' + (near === 'stage' ? 'scenes' : near) && cam.z > .4;
    on ? a.setAttribute('aria-current', 'true') : a.removeAttribute('aria-current');
  }
  glow();
}

const fit = ({ x, y, w, h }, most = 1.5) => ({ x, y, z: Math.min(most, (innerWidth - 48) / w, (innerHeight - BAR - 32) / h) });
function everything() {
  const p = Object.values(places);
  const l = Math.min(...p.map(q => q.x - q.w / 2)), r = Math.max(...p.map(q => q.x + q.w / 2));
  const t = Math.min(...p.map(q => q.y - q.h / 2)), b = Math.max(...p.map(q => q.y + q.h / 2));
  return fit({ x: (l + r) / 2, y: (t + b) / 2, w: r - l + 200, h: b - t + 120 });
}

// Van Wijk and Nuij, "Smooth and efficient zooming and panning" (2003): pull back, travel, dive in.
// The same path the real camera takes, see lib/tour.py.
function path(a, b) {
  const rho = 1.35, w0 = innerWidth / a.z, w1 = innerWidth / b.z, dx = b.x - a.x, dy = b.y - a.y, u = Math.hypot(dx, dy);
  if (u < 1) {
    const S = Math.abs(Math.log(w1 / w0)) / rho, k = w1 < w0 ? -1 : 1;
    return [S, s => ({ x: b.x, y: b.y, z: innerWidth / (w0 * Math.exp(k * rho * s)) })];
  }
  const r2 = rho * rho, r = (w, sign) => {
    const n = (w1 * w1 - w0 * w0 + sign * r2 * r2 * u * u) / (2 * w * r2 * u);
    return Math.log(Math.sqrt(n * n + 1) - n);
  };
  const r0 = r(w0, 1), S = (r(w1, -1) - r0) / rho;
  return [S, s => {
    const q = rho * s + r0, f = w0 / (r2 * u) * (Math.cosh(r0) * Math.tanh(q) - Math.sinh(r0));
    return { x: a.x + f * dx, y: a.y + f * dy, z: innerWidth * Math.cosh(q) / (w0 * Math.cosh(r0)) };
  }];
}
const land = () => { cancelAnimationFrame(flight); flight = 0; world.classList.remove('moving'); };

function fly(to, half) {
  if (!free) return Promise.resolve();
  land();
  const [S, at] = path({ ...cam }, to), ms = clamp(S * 640, 380, 2600), begun = performance.now();
  if (calm) { Object.assign(cam, to); half?.(); look(); return Promise.resolve(); }
  world.classList.add('moving');
  return new Promise(done => {
    (function frame(t) {
      const k = clamp((t - begun) / ms, 0, 1);
      if (k > .4 && half) half(), half = null;
      Object.assign(cam, k < 1 ? at(S * k * k * k * (k * (k * 6 - 15) + 10)) : to);
      look();
      if (k < 1) flight = requestAnimationFrame(frame);
      else land(), done();
    })(begun);
  });
}

function go(id, touch = true) {
  const p = places[id];
  if (!p) return Promise.resolve();
  if (touch) touring = 0;
  back = null;
  if (!free) {
    (id === 'stage' ? scrollTo({ top: 0 }) : p.el.scrollIntoView());
    return Promise.resolve();
  }
  return fly(fit(p), () => p.scene && !chosen && show(number(p.scene)));
}
function overview() {
  touring = 0;
  if (back) { const to = back; back = null; return fly(to); }
  back = { ...cam };
  return fly(everything());
}
async function tour() {
  if (touring) { touring = 0; return; }
  const mine = touring = performance.now();
  chosen = false;
  for (const id of [...TOUR.slice(1), 'home']) {
    await go(id, false);
    if (touring !== mine) return;
    await new Promise(r => setTimeout(r, 2300));
    if (touring !== mine) return;
  }
  touring = 0;
}
// Any hand on the camera ends a flight or a tour where it is.
const take = () => { land(); touring = 0; back = null; };
function zoomAt(k, x, y) {
  const z = clamp(cam.z * k, .08, 2.5), cx = x - innerWidth / 2, cy = y - (innerHeight + BAR) / 2;
  cam.x += cx / cam.z - cx / z;
  cam.y += cy / cam.z - cy / z;
  cam.z = z;
}
function rein() {
  cam.x = clamp(cam.x, -5200, 5400);
  cam.y = clamp(cam.y, -3600, 4400);
  look();
}

let wheel = { at: 0, zoom: false };
addEventListener('wheel', e => {
  if (!free) return;
  const list = e.target.closest('[data-scroll]');
  if (list && !e.ctrlKey && (list.scrollHeight > list.clientHeight + 1 || list.scrollWidth > list.clientWidth + 1)) return;
  e.preventDefault();
  take();
  const unit = e.deltaMode === 1 ? 33 : e.deltaMode === 2 ? 400 : 1, dx = e.deltaX * unit, dy = e.deltaY * unit;
  // A mouse wheel comes in big straight steps and zooms; two fingers on a trackpad push the canvas.
  if (e.timeStamp - wheel.at > 180) wheel.zoom = !dx && Math.abs(dy) >= 50;
  wheel.at = e.timeStamp;
  if (e.ctrlKey) zoomAt(Math.exp(-dy * .01), e.clientX, e.clientY);
  else if (wheel.zoom) zoomAt(Math.exp(-dy * .0016), e.clientX, e.clientY);
  else cam.x += dx / cam.z, cam.y += dy / cam.z;
  rein();
}, { passive: false });

let grip = null;
addEventListener('pointerdown', e => {
  if (!free || e.button > 1 || e.target.closest('#bar, footer')) return;
  const win = e.target.closest('.win'), title = e.target.closest('.title');
  if (win) raise(win);
  if (e.button === 0 && e.target.closest('a, button, input')) return;
  if (win && cam.z < .5) { e.preventDefault(); go(win.closest('.place').id); return; }
  if (win && !title && e.button === 0) return;
  e.preventDefault();
  document.activeElement?.blur();
  take();
  grip = { win: title ? win : null, x: e.clientX, y: e.clientY, vx: 0, vy: 0, t: e.timeStamp };
  document.body.classList.add('held');
});
addEventListener('pointermove', e => {
  if (!grip) return;
  const dx = e.clientX - grip.x, dy = e.clientY - grip.y, dt = Math.max(1, e.timeStamp - grip.t);
  Object.assign(grip, { x: e.clientX, y: e.clientY, t: e.timeStamp, vx: grip.vx * .6 + dx / dt * .4, vy: grip.vy * .6 + dy / dt * .4 });
  if (grip.win) {
    grip.win.style.left = parseFloat(grip.win.style.left) + dx / cam.z + 'px';
    grip.win.style.top = parseFloat(grip.win.style.top) + dy / cam.z + 'px';
  } else {
    cam.x -= dx / cam.z;
    cam.y -= dy / cam.z;
    rein();
  }
});
function release(e) {
  if (!grip) return;
  let { win, vx, vy, t } = grip;
  grip = null;
  document.body.classList.remove('held');
  if (win || calm || e.timeStamp - t > 60 || Math.hypot(vx, vy) < .15) return;
  let last = performance.now();
  (function drift(at) { // let go while moving and it glides on
    const dt = Math.min(40, at - last), slow = Math.exp(-dt / 260);
    last = at;
    cam.x -= vx * dt / cam.z;
    cam.y -= vy * dt / cam.z;
    vx *= slow, vy *= slow;
    rein();
    if (Math.hypot(vx, vy) > .02) flight = requestAnimationFrame(drift);
  })(last);
}
addEventListener('pointerup', release);
addEventListener('pointercancel', release);

// ------------------------------------------------------------------ windows, drawn like the real ones
const RAMP = '=+*x%#@', mouse = { x: -1e4, y: -1e4 };
const probe = make('span', { textContent: '='.repeat(20), style: 'position:absolute;visibility:hidden;font:700 13px var(--mono)' });
document.body.append(probe);
const CW = probe.getBoundingClientRect().width / 20;
probe.remove();
let top = 1;

const windows = all('.win').map(el => {
  const text = make('span', { ariaHidden: 'true' });
  const shut = make('button', { type: 'button', textContent: '[x]', ariaLabel: `Close ${el.dataset.title}` });
  const title = make('div', { className: 'title' }, text, shut);
  el.setAttribute('aria-label', el.dataset.title);
  el.prepend(title);
  shut.onclick = () => { el.hidden = true; count(); };
  return { el, title, text, plain: '', hot: false };
});
function count() {
  const n = windows.filter(w => w.el.hidden).length;
  $('closed').hidden = !n;
  $('closed').textContent = `bring back ${n} window${n > 1 ? 's' : ''}`;
}
function restore() { windows.forEach(w => { w.el.hidden = false; }); count(); titles(); }
$('closed').onclick = restore;

function raise(win) {
  win.style.zIndex = ++top;
  if (win.classList.contains('front')) return;
  windows.forEach(w => w.el.classList.toggle('front', w.el === win));
  titles();
}
function titles() {
  for (const w of windows) {
    const wide = Math.floor(w.el.offsetWidth / CW), rule = w.el.classList.contains('front') ? '=' : '-';
    const head = `+${rule}${rule}[ ${w.el.dataset.title} ]`, end = free ? `[x]${rule}+` : `${rule}+`;
    w.plain = head + rule.repeat(Math.max(0, wide - head.length - end.length)) + end;
    w.text.textContent = w.plain;
    w.hot = false;
  }
  glow();
}
// The rule swells through heavier characters where the pointer is nearest.
function glow() {
  for (const w of windows) {
    if (w.el.hidden) continue;
    const r = w.title.getBoundingClientRect(), k = r.height / 28 || 1;
    const x = (mouse.x - r.left) / k, y = (mouse.y - r.top) / k;
    const near = Math.abs(y - 14) < 170 && x > -170 && x < r.width / k + 170;
    if (!near && !w.hot) continue;
    w.hot = near;
    w.title.style.setProperty('--gx', near ? x + 'px' : '-99rem');
    w.title.style.setProperty('--gy', y + 'px');
    w.text.textContent = near ? w.plain.replace(/[=-]/g, (c, i) => {
      const heat = Math.exp(-(((i + .5) * CW - x) ** 2 + (y - 14) ** 2) / 5200);
      return heat < .16 ? c : RAMP[Math.min(6, Math.floor(heat * 7))];
    }) : w.plain;
  }
}

// ------------------------------------------------------------------ signs: letters made of letters
function sign(el) {
  const text = el.dataset.text, rows = 13, deep = 4, wide = .6, px = 200;
  const ctx = make('canvas').getContext('2d', { willReadFrequently: true });
  const font = `900 ${px}px "DejaVu Sans", Verdana, "Segoe UI", sans-serif`;
  ctx.font = font;
  const m = ctx.measureText(text), high = m.actualBoundingBoxAscent + m.actualBoundingBoxDescent;
  const cols = Math.ceil((m.width / high) * rows / wide);
  ctx.canvas.width = cols;
  ctx.canvas.height = rows;
  ctx.font = font;
  ctx.scale(cols / m.width, rows / high);
  ctx.fillText(text, 0, m.actualBoundingBoxAscent);
  const ink = ctx.getImageData(0, 0, cols, rows).data;
  const face = (i, j) => i >= 0 && j >= 0 && i < cols && j < rows && ink[(j * cols + i) * 4 + 3] > 110;
  // Cell by cell, so it looks the same with any font.
  const words = 'infinite_canvas:pan;zoom(camera)=>ascii{x,y,z}/*keep_moving*/', cells = [];
  for (let j = 0; j < rows + deep / 2; j++) for (let i = 0; i < cols + deep; i++) {
    let layer = -1; // an oblique body, down and to the right, as in lib/eye/play.h
    for (let q = 0; q <= deep && layer < 0; q++) if (face(i - q, j - (q + 1 >> 1))) layer = q;
    if (layer > 0) cells.push([i, j, .16, .45, '/']);
    else if (!layer) cells.push(face(i, j - 1) ? [i, j, .58, 1.4, words[(i + j * 23) % words.length]] : [i, j, .72, 2, '=']);
  }
  el.cols = cols + deep;
  const paper = make('canvas', { width: el.cols * 12, height: (rows + deep / 2) * 20, ariaHidden: 'true' }), pen = paper.getContext('2d');
  paper.style.cssText = `width:${el.cols * .6}em;height:${rows + deep / 2}em`;
  el.append(paper);
  el.paint = accent => {
    const rgb = [1, 3, 5].map(n => parseInt(accent.slice(n, n + 2), 16)), night = [4, 7, 13];
    const mix = k => `rgb(${rgb.map((v, n) => Math.round(k <= 1 ? night[n] + (v - night[n]) * k : v + (255 - v) * (k - 1)))})`;
    pen.font = '700 19px "DejaVu Sans Mono", ui-monospace, Menlo, Consolas, monospace';
    pen.textAlign = 'center';
    for (const [i, j, back, ink, c] of cells) {
      pen.fillStyle = mix(back);
      pen.fillRect(i * 12, j * 20, 12, 20);
      pen.fillStyle = mix(ink);
      pen.fillText(c, i * 12 + 6, j * 20 + 16);
    }
  };
  el.paint(now < 0 ? '#5fd8d0' : scenes[now][1]);
}
all('.sign').forEach(sign);

// The faint characters on the empty part of every window, as one tile.
{
  const c = make('canvas', { width: 256, height: 252 }), ctx = c.getContext('2d');
  ctx.font = '10px "DejaVu Sans Mono", monospace';
  ctx.fillStyle = 'rgb(150 175 230 / .075)';
  for (let y = 0; y < 18; y++) for (let x = 0; x < 32; x++) {
    const v = .5 + .5 * Math.sin(x * Math.PI / 16 * 2 + 1.6 * Math.sin(y * Math.PI / 9)) * Math.cos(y * Math.PI / 9 * 2);
    ctx.fillText('.:-=+*x%#'[Math.floor(v * 8.99)], x * 8, y * 14 + 11);
  }
  document.documentElement.style.setProperty('--paper', `url(${c.toDataURL()})`);
}

// Films load when they first come into view and rest when they are not. Without motion the poster stays.
if (!calm) {
  const seen = new IntersectionObserver(found => found.forEach(({ target: film, isIntersecting }) => {
    if (!isIntersecting) return film.pause();
    if (!film.src) film.src = film.dataset.src;
    film.play().catch(() => {});
  }));
  all('video').forEach(film => seen.observe(film));
}

// ------------------------------------------------------------------ the wall and the strip
for (const name of Object.keys(LINES)) {
  const n = number(name);
  if (n < 0) continue;
  const img = make('img', { src: `media/${name}.webp`, alt: '', width: 480, height: 270 });
  const b = make('button', { type: 'button' }, img, make('span', {}, make('b', { textContent: name }), LINES[name]));
  b.style.setProperty('--tint', scenes[n][1]);
  const film = on => { if (!calm) img.src = on ? `media/clips/${name}.webp` : `media/${name}.webp`; };
  b.onpointerenter = () => film(true);
  b.onpointerleave = () => film(false);
  b.onclick = () => { pick(n); go('stage'); };
  $('wall').append(b);
}
for (const n of order) {
  const b = make('button', { type: 'button', title: scenes[n][0] }, make('img', { src: `media/${scenes[n][0]}.webp`, alt: scenes[n][0], loading: 'lazy' }));
  b.onclick = () => pick(n);
  $('strip').append(b);
}

// ------------------------------------------------------------------ the terminal
const log = all('.log')[0], line = $('line'), past = [];
let at = 0, signs = 0;
const say = (...parts) => { log.append(...parts, '\n'); while (log.childNodes.length > 400) log.firstChild.remove(); log.scrollTop = log.scrollHeight; };
const strong = t => make('b', { textContent: t });
const link = (t, f) => make('button', { type: 'button', textContent: t, onclick: f });
const names = () => scenes.map(s => s[0]);
const COMMANDS = {
  help: ['what you are reading', () => {
    for (const [k, [what]] of Object.entries(COMMANDS)) if (what) say(strong(k.padEnd(9)), what);
  }],
  ls: ['every creature', () => say(names().join('  '))],
  meet: ['NAME   let one in', a => {
    const n = number((a[0] ?? '').toLowerCase());
    if (n < 0) return say('Who? Try ', link('ls', () => run('ls')), '.');
    pick(n);
    say(strong(names()[n]), ' ', LINES[names()[n]] ?? 'is behind you now.');
  }],
  tour: ['fly through every place', () => { say(free ? 'Hold on.' : 'The tour needs a bigger window.'); if (free) tour(); }],
  zoom: ['out, in, or a number like 50', a => {
    if (!free) return say('Not on this screen.');
    if (!a[0] || a[0] === 'out') return overview();
    const z = a[0] === 'in' ? cam.z * 1.5 : parseFloat(a[0]) / 100;
    z ? fly({ ...cam, z: clamp(z, .08, 2.5) }) : say('zoom out, zoom in or zoom 50');
  }],
  go: [TOUR.join(', '), a => places[a[0]] ? go(a[0]) : say('Places: ' + TOUR.join(', '))],
  sign: ['TEXT   put a sign on the floor', a => {
    const text = a.join(' ').slice(0, 14);
    if (!text) return say('sign HELLO');
    if (!free) return say('Signs need a bigger window.');
    const el = make('div', { className: 'sign' });
    el.dataset.text = text;
    sign(el);
    const w = el.cols * 9 * .6, h = 15 * 9, y = -640 - 190 * signs++; // the empty floor above home
    el.style.cssText = `position:absolute;font-size:9px;left:${-w / 2}px;top:${y - h / 2}px`;
    world.append(el);
    say('Done. ', link('Back to the terminal', () => go('home')));
    fly({ x: 0, y, z: Math.min(1.1, innerWidth * .8 / w) });
  }],
  fetch: ['this machine, as far as a page can tell', () => {
    const facts = { os: /Linux/.test(navigator.userAgent) ? 'Linux. Good.' : 'Not Linux, yet', screen: `${screen.width}x${screen.height} at ${devicePixelRatio}x`,
      threads: navigator.hardwareConcurrency ?? 'unknown', behind: names()[now], canvas: free ? 'infinite' : 'a bit narrow' };
    for (const [k, v] of Object.entries(facts)) say(strong(k.padEnd(9)), String(v));
  }],
  install: ['get the real one', () => { say($('lines').textContent); say(link('Take me there', () => go('install'))); }],
  star: ['open it on GitHub', () => { open(REPO, '_blank', 'noopener'); say('Thank you.'); }],
  clear: ['forget all this', () => log.replaceChildren()],
  restore: ['', restore],
  sudo: ['', () => say('You are already in charge here.')],
  lock: ['the screen that watches back', () => go('lock')],
  exit: ['', () => say('An infinite canvas has no exit. Try ', link('tour', () => run('tour')), '.')],
  vim: ['', () => say('And how were you going to leave?')],
};
function run(text) {
  const [cmd, ...rest] = text.trim().split(/\s+/);
  say(make('span', { className: 'you', textContent: '$ ' + text.trim() }));
  if (!cmd) return;
  const name = cmd.toLowerCase(), known = Object.hasOwn(COMMANDS, name);
  if (known) COMMANDS[name][1](rest);
  else if (number(name) >= 0) COMMANDS.meet[1]([name]);
  else say(`${cmd}: not found. Try `, link('help', () => run('help')), '.');
}
$('shell').querySelector('form').onsubmit = e => {
  e.preventDefault();
  if (line.value.trim()) past.push(line.value);
  at = past.length;
  run(line.value);
  line.value = '';
};
line.addEventListener('keydown', e => {
  if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
    e.preventDefault();
    at = clamp(at + (e.key === 'ArrowUp' ? -1 : 1), 0, past.length);
    line.value = past[at] ?? '';
  } else if (e.key === 'Tab' && line.value.trim() && !e.shiftKey) {
    const words = line.value.split(' '), last = words.pop();
    const hit = [...(words.length ? [] : Object.keys(COMMANDS)), ...names(), ...(words.length ? TOUR : [])].filter(n => last && n.startsWith(last));
    if (hit.length) e.preventDefault(), line.value = [...words, hit[0]].join(' ');
  } else if (e.key === 'Escape') line.blur();
});
log.parentElement.addEventListener('click', () => { if (free && !getSelection().toString() && document.activeElement === document.body) line.focus({ preventScroll: true }); });
say('This is a small copy of the desktop.');
say('Try ', link('meet titan', () => run('meet titan')), ', ', link('tour', () => run('tour')), ' or ', link('help', () => run('help')), '.');

// ------------------------------------------------------------------ hands
let touched = false;
const point = (x, y) => worker?.postMessage({ x, y });
let glowing = 0;
addEventListener('pointermove', e => {
  touched = true;
  mouse.x = e.clientX, mouse.y = e.clientY;
  point(e.clientX / innerWidth, e.clientY / innerHeight);
  glowing ||= requestAnimationFrame(() => { glowing = 0; glow(); });
}, { passive: true });

// Until somebody moves a mouse, a slow made-up one shows what happens.
if (!calm) {
  const start = performance.now();
  (function wander(t) {
    if (touched) return;
    const s = (t - start) / 1000;
    if (s > .5) point(.52 + .34 * Math.sin(s * .9), .36 + .2 * Math.sin(s * 1.7));
    requestAnimationFrame(wander);
  })(start);
}

$('next').onclick = $('on').onclick = () => step(1);
$('prev').onclick = () => step(-1);
$('tour').onclick = tour;
$('all').onclick = overview;
$('copy').onclick = async () => {
  try {
    await navigator.clipboard.writeText($('lines').textContent);
    $('copy').textContent = 'Copied';
  } catch {
    getSelection().selectAllChildren($('lines'));
    $('copy').textContent = 'Press Ctrl C';
  }
  setTimeout(() => { $('copy').textContent = 'Copy'; }, 1600);
};
addEventListener('keydown', e => {
  if (e.ctrlKey || e.metaKey || e.altKey || e.target.closest?.('input')) return;
  const key = e.key.toLowerCase();
  if (key === 'b') return step(1);
  if (!free) return;
  const turn = TOUR.indexOf(here === 'stage' ? 'scenes' : here);
  const act = {
    t: tour, w: overview, 0: () => go('home'), escape: take,
    '/': () => go('home').then(() => line.focus({ preventScroll: true })),
    arrowright: () => go(TOUR[(turn + 1) % TOUR.length]), arrowleft: () => go(TOUR[(turn + TOUR.length - 1) % TOUR.length]),
    '+': () => fly({ ...cam, z: clamp(cam.z * 1.3, .08, 2.5) }), '-': () => fly({ ...cam, z: clamp(cam.z / 1.3, .08, 2.5) }),
  }[key];
  if (act) e.preventDefault(), act();
});
// Tab into a place that is out of view and the camera follows.
addEventListener('focusin', e => {
  if (!free) return;
  scrollTo(0, 0);
  document.body.scrollTo(0, 0);
  const id = e.target.closest('.place')?.id;
  if (id && e.target.matches(':focus-visible') && (id !== here || cam.z < .5) && !flight) go(id);
});

// ------------------------------------------------------------------ addresses: #install is a place, #dragon is a creature
function arrive() {
  const id = decodeURIComponent(location.hash.slice(1));
  if (places[id]) return go(id);
  if (number(id) >= 0) { pick(number(id)); return go('stage'); }
}
addEventListener('click', e => {
  const a = e.target.closest('a[href^="#"]');
  if (!a || e.ctrlKey || e.metaKey) return;
  e.preventDefault();
  history.replaceState(null, '', a.hash);
  arrive();
});
addEventListener('hashchange', arrive);

// ------------------------------------------------------------------ one page, two shapes
function shape() {
  const was = free;
  free = innerWidth >= 960 && innerHeight >= 540 && matchMedia('(hover: hover) and (pointer: fine)').matches;
  document.body.classList.toggle('free', free);
  for (const el of all('[data-box]')) {
    const [x, y, w] = el.dataset.box.split(' ').map(Number);
    if (!free) el.style.left = el.style.top = el.style.width = '';
    else if (!was) Object.assign(el.style, { left: x + 'px', top: y + 'px', width: w ? w + 'px' : '' });
  }
  for (const [, p] of Object.entries(places))
    Object.assign(p.el.style, free ? { left: p.x - p.w / 2 + 'px', top: p.y - p.h / 2 + 'px', width: p.w + 'px', height: p.h + 'px' } : { left: '', top: '', width: '', height: '' });
  for (const el of all('.sign[data-box]')) el.style.fontSize = Math.min(free ? 99 : 11, (free ? el.dataset.box.split(' ')[2] : Math.min(document.documentElement.clientWidth, 736) - 34) / (el.cols * .6)) + 'px';
  if (!free) world.style.transform = '';
  titles();
  if (free) look();
  return was;
}
let wait;
addEventListener('resize', () => {
  clearTimeout(wait);
  wait = setTimeout(() => {
    const was = shape();
    if (now >= 0) worker?.postMessage({ scene: now, size: size() });
    if (free) Object.assign(cam, was ? cam : fit(places.home)), look();
  }, 150);
});

shape();
raise($('shell'));
if (!free) {
  const seen = new IntersectionObserver(found => found.forEach(f => {
    if (!f.isIntersecting || free) return;
    const scene = places[f.target.id].scene;
    if (scene && !chosen) show(number(scene));
  }), { rootMargin: '-45% 0px' });
  Object.values(places).forEach(p => seen.observe(p.el));
}
if (location.hash.length > 1 && (places[location.hash.slice(1)] || number(location.hash.slice(1)) >= 0)) {
  if (free) Object.assign(cam, fit(places.home, 1));
  arrive();
  if (now < 0) show(number('dragon'));
} else {
  show(number('dragon'));
  if (free) {
    // The first look: all of it from far away, then down to where you start.
    Object.assign(cam, calm ? fit(places.home) : everything());
    look();
    if (!calm) setTimeout(() => { if (!touring && !flight && !grip && cam.z === everything().z) fly(fit(places.home)); }, 1100);
  }
}
