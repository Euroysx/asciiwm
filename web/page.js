import scenes from './scenes.js';

const $ = id => document.getElementById(id);
const canvas = $('live'), strip = $('strip');
const calm = matchMedia('(prefers-reduced-motion: reduce)').matches;
const order = [...scenes.keys()];
let now = -1, touched = false, worker;

function size() {
  // The scenes are drawn for a wide screen: small windows get a scaled one, huge ones are capped.
  const r = canvas.getBoundingClientRect();
  const k = Math.max(960 / r.width, Math.min(1, Math.sqrt(1920 * 1080 / (r.width * r.height))));
  return [Math.round(r.width * k), Math.round(r.height * k)];
}

function show(n) {
  n = (n + scenes.length) % scenes.length;
  if (n === now) return;
  strip.children[now]?.setAttribute('aria-pressed', 'false');
  now = n;
  const [name, accent] = scenes[n], tile = strip.children[n];
  tile.setAttribute('aria-pressed', 'true');
  strip.scrollTo({ left: tile.offsetLeft - strip.offsetLeft - (strip.clientWidth - tile.offsetWidth) / 2 });
  document.documentElement.style.setProperty('--accent', accent);
  $('name').textContent = name;
  $('stage').style.backgroundImage = `url(media/${name}.webp)`;
  worker?.postMessage({ scene: n, size: size() });
}

for (const n of order) {
  const [name] = scenes[n], b = document.createElement('button');
  b.type = 'button';
  b.title = name;
  b.setAttribute('aria-pressed', 'false');
  b.innerHTML = `<img src="media/${name}.webp" alt="${name}" width="240" height="130" ${n > 14 ? 'loading="lazy"' : ''}>`;
  b.onclick = () => show(n);
  strip.append(b);
}

// The stage always has the picture of the scene behind it, so without the live one it just shows.
function still(why) {
  console.warn('live background unavailable:', why);
  $('hint').lastChild.textContent = ', one of its backgrounds, as a picture: this browser cannot run them live.';
  canvas.hidden = true;
  worker = null;
}

try {
  const off = canvas.transferControlToOffscreen();
  worker = new Worker('worker.js');
  worker.onmessage = e => e.data.failed ? still(e.data.failed) : canvas.classList.add('on');
  worker.onerror = e => still(e.message);
  worker.postMessage({ canvas: off }, [off]);
} catch (e) {
  still(e);
}
if (matchMedia('(pointer: coarse)').matches)
  $('hint').lastChild.textContent = ', one of its backgrounds, running live. Slide a finger over it.';
show(Math.max(0, scenes.findIndex(s => s[0] === (location.hash.slice(1) || 'letters'))));

const point = (x, y) => worker?.postMessage({ x, y });
addEventListener('pointermove', e => {
  const r = canvas.getBoundingClientRect();
  if (e.clientY > r.bottom) return;
  touched = true;
  point((e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height);
}, { passive: true });

// Until somebody moves a mouse, a slow made-up one shows what happens.
if (!calm) {
  const start = performance.now();
  (function wander(t) {
    if (touched) return;
    const s = (t - start) / 1000;
    if (s > .8) point(.5 + .36 * Math.sin(s * .9), .46 + .22 * Math.sin(s * 1.7));
    requestAnimationFrame(wander);
  })(start);
}

$('next').onclick = () => show(now + 1);
addEventListener('keydown', e => {
  if (e.ctrlKey || e.metaKey || e.altKey) return;
  if (e.key === 'b' || e.key === 'B' || e.key === 'ArrowRight') show(now + 1);
  if (e.key === 'ArrowLeft') show(now - 1);
});
let wait;
addEventListener('resize', () => {
  clearTimeout(wait);
  wait = setTimeout(() => worker?.postMessage({ scene: now, size: size() }), 150);
});
$('copy').onclick = async () => {
  try {
    await navigator.clipboard.writeText($('install').textContent);
    $('copy').textContent = 'Copied';
  } catch {
    getSelection().selectAllChildren($('install'));
    $('copy').textContent = 'Press Ctrl C';
  }
  setTimeout(() => { $('copy').textContent = 'Copy'; }, 1600);
};
