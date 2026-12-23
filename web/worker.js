// Runs one scene at a time off the page's thread, with the timing of lib/eye/eye.c:
// a sample every tick() ms while something moves, and nothing at all once it has settled.
let ctx, code, scene, memory, sheet, w, h, timer = 0, at = null, turn = 0;
const failed = e => postMessage({ failed: String(e) });

function draw() {
  const box = scene.paint();              // first: painting can grow the memory and replace its buffer
  const [x0, y0, x1, y1] = new Int32Array(memory.buffer, box, 4);
  if (x1 <= x0 || y1 <= y0) return;
  const px = new Uint8ClampedArray(memory.buffer, sheet, w * h * 4);
  ctx.putImageData(new ImageData(px, w, h), 0, 0, x0, y0, x1 - x0, y1 - y0);
}

function step() {
  timer = 0;
  const t = performance.now();
  try {
    if (!scene.point(at.x, at.y)) return;
    draw();
  } catch (e) {
    return failed(e);
  }
  timer = setTimeout(step, Math.max(0, scene.tick() - (performance.now() - t)));
}

async function open(n, size) {
  const mine = ++turn;
  const built = await WebAssembly.instantiate(await code, {
    page: {
      now: () => performance.now() * 1000,
      day: () => { const d = new Date(); return d.getHours() * 3600 + d.getMinutes() * 60 + d.getSeconds() + d.getMilliseconds() / 1000; },
    },
    wasi_snapshot_preview1: { proc_exit(c) { throw new Error(`the scene stopped (${c})`); } },
  });
  if (mine !== turn) return;              // another scene was picked meanwhile
  clearTimeout(timer);
  timer = 0;
  scene = built.exports;
  memory = scene.memory;
  [w, h] = size;
  sheet = scene.open(n, w, h);
  ctx.canvas.width = w;
  ctx.canvas.height = h;
  if (at) scene.point(at.x, at.y);
  draw();
  postMessage({ ready: n });
  if (at) step();
}

onmessage = ({ data }) => {
  if (data.canvas) {
    ctx = data.canvas.getContext('2d', { alpha: false });
    code = fetch('scenes.wasm').then(r => {
      if (!r.ok) throw new Error(`scenes.wasm: ${r.status}`);
      return r.arrayBuffer();
    }).then(b => WebAssembly.compile(b));
    code.catch(failed);
  } else if ('scene' in data) {
    open(data.scene, data.size).catch(failed);
  } else {
    at = data;
    if (scene && !timer) step();
  }
};
