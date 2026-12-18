// Designs: "frost" = Milchglas (bis 0.4), "clear" = klares Glas mit Lichtbrechung,
// "dark" = dunkles Design mit Glas (Standard). Die Lichtbrechung wird nicht live per CSS-Filter berechnet
// (backdrop-filter: url(#svg) kann WebKitGTK nicht), sondern einmal pro Fenstergröße in ein Bild
// "eingebacken": Hintergrund auf ein Canvas malen, für jede Glasfläche den Ausschnitt dahinter mit
// verbogenem Rand (Linse) berechnen und als Hintergrundbild setzen. Läuft so in WebKitGTK und WebView2 gleich.

export type Theme = "frost" | "clear" | "dark";
export const THEMES: Theme[] = ["frost", "clear", "dark"];

const KEY = "theme";
const stored = typeof localStorage !== "undefined" ? localStorage.getItem(KEY) : null;
// Standard ist "dark" (Nutzerwunsch); wer etwas anderes wählt, bekommt es fest gespeichert.
export const DEFAULT_THEME: Theme = "dark";
let current = $state<Theme>(THEMES.includes(stored as Theme) ? (stored as Theme) : DEFAULT_THEME);

// Wie Listeneinträge/Kacheln (die scrollen) Glas bekommen:
// "fake" = fester Hintergrund scheint durch + Lichtkante (billig), "webgl" = echte Brechung pro Scroll-Frame.
export type ListGlass = "fake" | "webgl";
const LKEY = "listGlass";
let listMode = $state<ListGlass>(typeof localStorage !== "undefined" && localStorage.getItem(LKEY) === "webgl" ? "webgl" : "fake");
let glState = $state<"unknown" | "ok" | "failed">("unknown");
export function listGlass(): ListGlass {
  return listMode;
}
export function setListGlass(m: ListGlass) {
  listMode = m;
  if (m === "fake") localStorage.removeItem(LKEY);
  else localStorage.setItem(LKEY, m);
}
/** "failed", wenn WebGL hier nicht geht (dann wird automatisch Fast-Glas benutzt). */
export function webglState() {
  return glState;
}

export function theme(): Theme {
  return current;
}
export function setTheme(t: Theme) {
  current = t;
  localStorage.setItem(KEY, t);
}

// ---------- Hintergrund ----------

type Blob = { cx: (w: number, h: number) => number; cy: (w: number, h: number) => number; r: number; color: string; a: number };
type Palette = { base: [string, string]; blobs: Blob[]; grid: number };

// Gleiche Anordnung wie die CSS-Blobs im Standard-Design, damit sich beim Umschalten nichts verschiebt.
const layout = {
  a: { cx: (w: number) => w * 0.92 - 210, cy: () => 130, r: 210 },
  b: { cx: () => 180, cy: (_w: number, h: number) => h - 100, r: 260 },
  c: { cx: (w: number) => w - 90, cy: (_w: number, h: number) => h * 0.9 - 150, r: 150 },
};

const palettes: Record<Exclude<Theme, "frost">, Palette> = {
  clear: {
    base: ["#1d2550", "#0d1020"],
    blobs: [
      { ...layout.a, color: "255,122,89", a: 0.62 },
      { ...layout.b, color: "79,124,255", a: 0.62 },
      { ...layout.c, color: "47,211,166", a: 0.42 },
    ],
    grid: 0.07,
  },
  dark: {
    base: ["#11131d", "#040509"],
    blobs: [
      { ...layout.a, color: "214,84,52", a: 0.5 },
      { ...layout.b, color: "52,86,214", a: 0.52 },
      { ...layout.c, color: "26,170,130", a: 0.34 },
    ],
    grid: 0.05,
  },
};

const BLUR = 70; // entspricht filter: blur(70px) der CSS-Blobs

function paintBackdrop(t: Exclude<Theme, "frost">, w: number, h: number, s: number): HTMLCanvasElement {
  const p = palettes[t];
  const c = document.createElement("canvas");
  c.width = Math.max(1, Math.round(w * s));
  c.height = Math.max(1, Math.round(h * s));
  const g = c.getContext("2d")!;
  g.scale(s, s);
  const R = Math.hypot(w * 0.8, h * 0.9) * 0.6;
  const base = g.createRadialGradient(w * 0.2, h * 0.1, 0, w * 0.2, h * 0.1, R);
  base.addColorStop(0, p.base[0]);
  base.addColorStop(1, p.base[1]);
  g.fillStyle = base;
  g.fillRect(0, 0, w, h);

  for (const b of p.blobs) {
    const cx = b.cx(w, h), cy = b.cy(w, h);
    const outer = b.r + BLUR * 1.3;
    const grad = g.createRadialGradient(cx, cy, 0, cx, cy, outer);
    grad.addColorStop(0, `rgba(${b.color},${b.a})`);
    grad.addColorStop(Math.max(0, (b.r - BLUR * 0.7) / outer), `rgba(${b.color},${b.a * 0.92})`);
    grad.addColorStop(b.r / outer, `rgba(${b.color},${b.a * 0.5})`);
    grad.addColorStop(1, `rgba(${b.color},0)`);
    g.fillStyle = grad;
    g.fillRect(0, 0, w, h);
  }
  // Bögen mit Rille + Lichtlinie: Ohne klare Linien im Hintergrund sieht man keine Brechung
  // (weiche Farbflecken sehen verbogen genauso aus wie vorher).
  const cx = -w * 0.25, cy = h * 1.35;
  const far = Math.hypot(w - cx, cy);
  for (let rr = Math.hypot(w * 0.2, h * 0.5); rr < far; rr += 70) {
    g.save();
    g.beginPath();
    g.arc(cx, cy, rr, 0, Math.PI * 2);
    g.strokeStyle = `rgba(0,0,0,${p.grid * 3})`;
    g.lineWidth = 9;
    g.shadowColor = `rgba(0,0,0,${p.grid * 4})`;
    g.shadowBlur = 14;
    g.stroke();
    g.restore();
    g.beginPath();
    g.arc(cx, cy, rr + 5, 0, Math.PI * 2);
    g.strokeStyle = `rgba(200,230,255,${p.grid * 2.2})`;
    g.lineWidth = 1.3;
    g.stroke();
  }
  return c;
}

let cache: { key: string; canvas: HTMLCanvasElement; data: ImageData; url: string } | null = null;

function scale() {
  return Math.min(window.devicePixelRatio || 1, 1.5);
}

function backdrop(t: Exclude<Theme, "frost">) {
  const w = window.innerWidth, h = window.innerHeight, s = scale();
  const key = `${t}:${w}x${h}@${s}`;
  if (cache?.key === key) return cache;
  const canvas = paintBackdrop(t, w, h, s);
  const data = canvas.getContext("2d")!.getImageData(0, 0, canvas.width, canvas.height);
  cache = { key, canvas, data, url: canvas.toDataURL("image/png") };
  return cache;
}

/** Hintergrund des Fensters als Bild-URL (für .backdrop), oder "" im Standard-Design. */
export function backdropUrl(t: Theme): string {
  if (t === "frost" || typeof window === "undefined") return "";
  return backdrop(t).url;
}

// ---------- Linse (eingebacken) ----------

const BEVEL = 18; // Breite des „gewölbten“ Rands großer Flächen in CSS-Pixeln (schmal, sonst wirkt es kaputt)
const STRENGTH = 0.9;
const SMALL_MAX = 120; // bis zu dieser Höhe/Breite gilt eine Fläche als Button/Eintrag (Glasstab-Profil)
const SMALL_STRENGTH = 1.6; // Buttons/Einträge: ganze Fläche gewölbt wie ein Glasstab

function lensImage(t: Exclude<Theme, "frost">, el: HTMLElement): Promise<string | null> {
  const r = el.getBoundingClientRect();
  if (r.width < 4 || r.height < 4) return Promise.resolve(null);
  const s = scale();
  const bd = backdrop(t);
  const src = bd.data.data, sw = bd.data.width, sh = bd.data.height;
  const ow = Math.round(r.width * s), oh = Math.round(r.height * s);
  const out = new ImageData(ow, oh);
  const o = out.data;
  const rad = Math.min(parseFloat(getComputedStyle(el).borderTopLeftRadius) || 0, r.width / 2, r.height / 2);
  const hw = r.width / 2, hh = r.height / 2;
  const ix = hw - rad, iy = hh - rad;
  // kleine Flächen (Buttons) bekommen einen schmaleren Rand, sonst ist alles nur Rand
  const small = Math.min(r.width, r.height) <= SMALL_MAX;
  const bevel = small ? Math.min(r.width, r.height) * 0.5 : BEVEL;
  const strength = small ? SMALL_STRENGTH : STRENGTH;

  for (let py = 0; py < oh; py++) {
    const y = (py + 0.5) / s;
    const qy0 = y - hh;
    const ay = Math.abs(qy0) - iy;
    for (let px = 0; px < ow; px++) {
      const x = (px + 0.5) / s;
      const qx0 = x - hw;
      const ax = Math.abs(qx0) - ix;
      // Abstand zum Rand (abgerundetes Rechteck) und Normale nach außen
      let d: number, nx: number, ny: number;
      if (ax > 0 && ay > 0) {
        const l = Math.hypot(ax, ay) || 1;
        d = rad - l;
        nx = (ax / l) * Math.sign(qx0);
        ny = (ay / l) * Math.sign(qy0);
      } else if (ax > ay) {
        d = rad - ax;
        nx = Math.sign(qx0); ny = 0;
      } else {
        d = rad - ay;
        nx = 0; ny = Math.sign(qy0);
      }
      const sx = r.left + x, sy = r.top + y;
      let ox = 0, oy = 0;
      if (d < bevel) {
        const k = 1 - Math.max(d, 0) / bevel;
        // große Flächen: k³ für einen weichen Übergang ohne sichtbare Knickkante
        const amt = bevel * strength * (small ? k * k : k * k * k);
        ox = nx * amt; oy = ny * amt;
      }
      const i = (py * ow + px) * 4;
      // leichte Farbsäume (Rot bricht weniger als Blau), wie bei echtem Glas
      for (let ch = 0; ch < 3; ch++) {
        const f = ch === 0 ? 0.88 : ch === 1 ? 1 : 1.14;
        let tx = Math.round((sx + ox * f) * s), ty = Math.round((sy + oy * f) * s);
        tx = tx < 0 ? 0 : tx >= sw ? sw - 1 : tx;
        ty = ty < 0 ? 0 : ty >= sh ? sh - 1 : ty;
        o[i + ch] = src[(ty * sw + tx) * 4 + ch];
      }
      o[i + 3] = 255;
    }
  }
  const c = document.createElement("canvas");
  c.width = ow;
  c.height = oh;
  c.getContext("2d")!.putImageData(out, 0, 0);
  return new Promise((res) => c.toBlob((b) => res(b ? URL.createObjectURL(b) : null), "image/png"));
}

function lensFor(el: HTMLElement) {
  let url: string | null = null;
  let gen = 0;
  return {
    clear() {
      gen++;
      el.style.removeProperty("--lens");
      el.removeAttribute("data-lens");
      if (url) URL.revokeObjectURL(url);
      url = null;
    },
    async render(th: Theme) {
      const my = ++gen;
      if (th === "frost") return this.clear();
      try {
        const u = await lensImage(th, el);
        if (my !== gen) { if (u) URL.revokeObjectURL(u); return; }
        if (url) URL.revokeObjectURL(url);
        url = u;
        if (u) {
          el.style.setProperty("--lens", `url("${u}")`);
          el.setAttribute("data-lens", "");
        } else this.clear();
      } catch {
        this.clear(); // dann bleibt das CSS-Glas als Rückfall
      }
    },
  };
}

/** Svelte-Action: backt die Lichtbrechung für diese Glasfläche ein (nur in „clear“ und „dark“). */
export function lens(el: HTMLElement, t: Theme) {
  let th = t;
  const l = lensFor(el);
  let timer: ReturnType<typeof setTimeout> | undefined;
  const schedule = () => {
    clearTimeout(timer);
    timer = setTimeout(() => l.render(th), 120);
  };
  const ro = new ResizeObserver(schedule);
  ro.observe(el);
  window.addEventListener("resize", schedule);
  l.render(th);
  return {
    update(nt: Theme) {
      th = nt;
      l.render(th);
    },
    destroy() {
      clearTimeout(timer);
      ro.disconnect();
      window.removeEventListener("resize", schedule);
      l.clear();
    },
  };
}

/**
 * Svelte-Action für einen Bereich mit Bedienelementen (Buttons, Suchfeld, Tabs): Jedes Element,
 * das auf `selector` passt, bekommt seine eingebackene Linse. Buttons bewegen sich nur, wenn sich
 * das Layout ändert (Fenstergröße, Text im Button), dann wird alles im Bereich neu berechnet.
 */
export function lensGroup(root: HTMLElement, opts: { theme: Theme; selector: string }) {
  let o = opts;
  const items = new Map<HTMLElement, ReturnType<typeof lensFor>>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  const ro = new ResizeObserver(() => schedule());

  function scan() {
    const found = new Set(Array.from(root.querySelectorAll<HTMLElement>(o.selector)));
    for (const [el, l] of items) if (!found.has(el)) { l.clear(); ro.unobserve(el); items.delete(el); }
    for (const el of found) if (!items.has(el)) { items.set(el, lensFor(el)); ro.observe(el); }
  }
  function renderAll() {
    scan();
    for (const l of items.values()) l.render(o.theme);
  }
  function schedule() {
    clearTimeout(timer);
    timer = setTimeout(renderAll, 120);
  }
  const mo = new MutationObserver(schedule);
  mo.observe(root, { childList: true, subtree: true });
  ro.observe(root);
  window.addEventListener("resize", schedule);
  root.addEventListener("scroll", schedule, true);
  renderAll();
  return {
    update(n: typeof opts) {
      o = n;
      renderAll();
    },
    destroy() {
      clearTimeout(timer);
      mo.disconnect();
      ro.disconnect();
      window.removeEventListener("resize", schedule);
      root.removeEventListener("scroll", schedule, true);
      for (const l of items.values()) l.clear();
      items.clear();
    },
  };
}

// ---------- Liste: echte Brechung per WebGL ----------

const VS = `
attribute vec2 pos;
uniform vec4 view; // Canvas: x, y, w, h (CSS-Pixel im Fenster)
varying vec2 vPos;
void main() {
  vPos = pos;
  vec2 c = (pos - view.xy) / view.zw;
  gl_Position = vec4(c.x * 2.0 - 1.0, 1.0 - c.y * 2.0, 0.0, 1.0);
}`;
const FS = `
precision mediump float;
uniform sampler2D tex;
uniform vec2 vp;      // Fenstergröße
uniform vec4 rect;    // Eintrag: x, y, w, h
uniform float rad;
uniform float bevel;
uniform float strength;
uniform float cubic;  // 1.0: große Fläche (schmaler Rand, k³), 0.0: Glasstab (k²)
varying vec2 vPos;
void main() {
  vec2 hs = rect.zw * 0.5;
  vec2 c = rect.xy + hs;
  vec2 q = vPos - c;
  vec2 a = abs(q) - (hs - rad);
  vec2 sg = vec2(q.x < 0.0 ? -1.0 : 1.0, q.y < 0.0 ? -1.0 : 1.0);
  float d; vec2 n;
  if (a.x > 0.0 && a.y > 0.0) { float l = length(a); d = rad - l; n = a / max(l, 0.001) * sg; }
  else if (a.x > a.y) { d = rad - a.x; n = vec2(sg.x, 0.0); }
  else { d = rad - a.y; n = vec2(0.0, sg.y); }
  if (d < 0.0) discard;
  float k = 1.0 - clamp(d / bevel, 0.0, 1.0);
  vec2 off = n * bevel * strength * k * k * mix(1.0, k, cubic);
  vec2 p = vPos;
  float r = texture2D(tex, (p + off * 0.88) / vp).r;
  float g = texture2D(tex, (p + off) / vp).g;
  float b = texture2D(tex, (p + off * 1.14) / vp).b;
  gl_FragColor = vec4(r, g, b, 1.0);
}`;

function compile(gl: WebGLRenderingContext, type: number, src: string) {
  const sh = gl.createShader(type)!;
  gl.shaderSource(sh, src);
  gl.compileShader(sh);
  if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(sh) || "shader");
  return sh;
}

/**
 * Svelte-Action für die scrollende Mod-Liste. Modus "webgl": eine Canvas hinter der Liste malt bei
 * jedem Scroll-Frame für jeden sichtbaren Eintrag den Hintergrund mit verbogenem Rand.
 * Modus "fake" (oder WebGL geht nicht): nichts tun, das CSS zeigt den festen Hintergrund durch.
 */
export function listGlassAction(list: HTMLElement, opts: { theme: Theme; mode: ListGlass }) {
  let o = opts;
  let canvas: HTMLCanvasElement | null = null;
  let gl: WebGLRenderingContext | null = null;
  let prog: WebGLProgram | null = null;
  let buf: WebGLBuffer | null = null;
  let texKey = "";
  let raf = 0;
  const loc: Record<string, WebGLUniformLocation | null> = {};

  function teardown() {
    cancelAnimationFrame(raf);
    list.classList.remove("gl-on");
    canvas?.remove();
    canvas = null;
    gl = null;
    texKey = "";
  }
  function setup(): boolean {
    if (gl) return true;
    try {
      canvas = document.createElement("canvas");
      canvas.className = "gl-lens";
      canvas.setAttribute("aria-hidden", "true");
      const g = canvas.getContext("webgl", { premultipliedAlpha: true, alpha: true, antialias: false });
      if (!g) throw new Error("kein WebGL");
      const p = g.createProgram()!;
      g.attachShader(p, compile(g, g.VERTEX_SHADER, VS));
      g.attachShader(p, compile(g, g.FRAGMENT_SHADER, FS));
      g.linkProgram(p);
      if (!g.getProgramParameter(p, g.LINK_STATUS)) throw new Error(g.getProgramInfoLog(p) || "link");
      g.useProgram(p);
      for (const u of ["view", "tex", "vp", "rect", "rad", "bevel", "strength", "cubic"]) loc[u] = g.getUniformLocation(p, u);
      buf = g.createBuffer();
      g.bindBuffer(g.ARRAY_BUFFER, buf);
      const a = g.getAttribLocation(p, "pos");
      g.enableVertexAttribArray(a);
      g.vertexAttribPointer(a, 2, g.FLOAT, false, 0, 0);
      g.bindTexture(g.TEXTURE_2D, g.createTexture());
      g.texParameteri(g.TEXTURE_2D, g.TEXTURE_MIN_FILTER, g.LINEAR);
      g.texParameteri(g.TEXTURE_2D, g.TEXTURE_MAG_FILTER, g.LINEAR);
      g.texParameteri(g.TEXTURE_2D, g.TEXTURE_WRAP_S, g.CLAMP_TO_EDGE);
      g.texParameteri(g.TEXTURE_2D, g.TEXTURE_WRAP_T, g.CLAMP_TO_EDGE);
      g.uniform1i(loc.tex, 0);
      gl = g;
      prog = p;
      const parent = list.parentElement!;
      if (getComputedStyle(parent).position === "static") parent.style.position = "relative";
      parent.insertBefore(canvas, list);
      list.classList.add("gl-on");
      glState = "ok";
      return true;
    } catch (e) {
      console.warn("WebGL-Glas nicht verfügbar:", e);
      glState = "failed";
      teardown();
      return false;
    }
  }

  function draw() {
    raf = 0;
    if (!gl || !canvas || !prog || o.theme === "frost") return;
    const th = o.theme;
    const bd = backdrop(th);
    if (texKey !== bd.key) {
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, bd.canvas);
      texKey = bd.key;
    }
    const s = window.devicePixelRatio || 1;
    const lr = list.getBoundingClientRect();
    const pr = list.parentElement!.getBoundingClientRect();
    canvas.style.left = `${lr.left - pr.left - list.parentElement!.clientLeft}px`;
    canvas.style.top = `${lr.top - pr.top - list.parentElement!.clientTop}px`;
    canvas.style.width = `${lr.width}px`;
    canvas.style.height = `${lr.height}px`;
    const cw = Math.max(1, Math.round(lr.width * s)), ch = Math.max(1, Math.round(lr.height * s));
    if (canvas.width !== cw || canvas.height !== ch) { canvas.width = cw; canvas.height = ch; }
    gl.viewport(0, 0, cw, ch);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.uniform4f(loc.view, lr.left, lr.top, lr.width, lr.height);
    gl.uniform2f(loc.vp, window.innerWidth, window.innerHeight);
    for (const el of list.querySelectorAll<HTMLElement>(".row, .tile")) {
      const r = el.getBoundingClientRect();
      if (r.bottom < lr.top || r.top > lr.bottom || r.width < 2) continue;
      const rad = Math.min(parseFloat(getComputedStyle(el).borderTopLeftRadius) || 0, r.width / 2, r.height / 2);
      gl.uniform4f(loc.rect, r.left, r.top, r.width, r.height);
      gl.uniform1f(loc.rad, rad);
      // wie bei den eingebackenen Linsen: nur kleine Einträge sind ein ganzer Glasstab. Ausgeklappte
      // Einträge (Konflikt-Details) sind groß, da würde ein Rand von halber Höhe alles hunderte Pixel verschieben.
      // Kacheln behalten ihren Glasstab-Look (die klappen nie auf).
      const small = el.classList.contains("tile") || Math.min(r.width, r.height) <= SMALL_MAX;
      gl.uniform1f(loc.bevel, small ? Math.min(r.width, r.height) * 0.5 : BEVEL);
      gl.uniform1f(loc.strength, small ? SMALL_STRENGTH : STRENGTH);
      gl.uniform1f(loc.cubic, small ? 0 : 1);
      const x0 = r.left, y0 = r.top, x1 = r.right, y1 = r.bottom;
      gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([x0, y0, x1, y0, x0, y1, x0, y1, x1, y0, x1, y1]), gl.STREAM_DRAW);
      gl.drawArrays(gl.TRIANGLES, 0, 6);
    }
  }
  function frame() {
    if (!raf) raf = requestAnimationFrame(draw);
  }
  function apply() {
    if (o.mode === "webgl" && o.theme !== "frost") {
      if (setup()) frame();
    } else teardown();
  }

  // Die Liste kann sich auch verschieben, ohne ihre Größe zu ändern (Banner darüber, Kopfzeile bricht um):
  // deshalb auch Elternteil und Geschwister beobachten.
  const ro = new ResizeObserver(frame);
  ro.observe(list);
  const parent = list.parentElement;
  if (parent) {
    ro.observe(parent);
    for (const sib of Array.from(parent.children)) if (sib !== list) ro.observe(sib);
  }
  const mo = new MutationObserver(frame);
  mo.observe(list, { childList: true, subtree: true, attributes: true, attributeFilter: ["open", "class"] });
  if (parent) mo.observe(parent, { childList: true });
  list.addEventListener("scroll", frame, { passive: true });
  list.addEventListener("transitionend", frame);
  window.addEventListener("resize", frame);
  apply();
  return {
    update(n: typeof opts) {
      o = n;
      apply();
    },
    destroy() {
      ro.disconnect();
      mo.disconnect();
      list.removeEventListener("scroll", frame);
      list.removeEventListener("transitionend", frame);
      window.removeEventListener("resize", frame);
      teardown();
    },
  };
}
