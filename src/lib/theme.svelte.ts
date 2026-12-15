// Designs (Test): "frost" = bisheriges Milchglas (Standard), "clear" = klares Glas mit Lichtbrechung,
// "dark" = dunkles Design mit Glas. Die Lichtbrechung wird nicht live per CSS-Filter berechnet
// (backdrop-filter: url(#svg) kann WebKitGTK nicht), sondern einmal pro Fenstergröße in ein Bild
// "eingebacken": Hintergrund auf ein Canvas malen, für jede Glasfläche den Ausschnitt dahinter mit
// verbogenem Rand (Linse) berechnen und als Hintergrundbild setzen. Läuft so in WebKitGTK und WebView2 gleich.

export type Theme = "frost" | "clear" | "dark";
export const THEMES: Theme[] = ["frost", "clear", "dark"];

const KEY = "theme";
const stored = typeof localStorage !== "undefined" ? localStorage.getItem(KEY) : null;
let current = $state<Theme>(THEMES.includes(stored as Theme) ? (stored as Theme) : "frost");

export function theme(): Theme {
  return current;
}
export function setTheme(t: Theme) {
  current = t;
  if (t === "frost") localStorage.removeItem(KEY);
  else localStorage.setItem(KEY, t);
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
    grid: 0.06,
  },
  dark: {
    base: ["#11131d", "#040509"],
    blobs: [
      { ...layout.a, color: "214,84,52", a: 0.5 },
      { ...layout.b, color: "52,86,214", a: 0.52 },
      { ...layout.c, color: "26,170,130", a: 0.34 },
    ],
    grid: 0.03,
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

  // feines Raster: macht die Lichtbrechung am Rand überhaupt erst sichtbar
  g.strokeStyle = `rgba(255,255,255,${p.grid})`;
  g.lineWidth = 1;
  g.beginPath();
  for (let x = 0.5; x < w; x += 48) { g.moveTo(x, 0); g.lineTo(x, h); }
  for (let y = 0.5; y < h; y += 48) { g.moveTo(0, y); g.lineTo(w, y); }
  g.stroke();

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

// ---------- Linse ----------

const BEVEL = 40; // Breite des „gewölbten“ Rands in CSS-Pixeln
const STRENGTH = 1.1;
const MAGNIFY = 0.985; // Fläche wirkt minimal vergrößert, wie eine flache Linse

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
      const sx = r.left + hw + qx0 * MAGNIFY, sy = r.top + hh + qy0 * MAGNIFY;
      let ox = 0, oy = 0;
      if (d < BEVEL) {
        const k = 1 - Math.max(d, 0) / BEVEL;
        const amt = BEVEL * STRENGTH * k * k;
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

/** Svelte-Action: backt die Lichtbrechung für diese Glasfläche ein (nur in „clear“ und „dark“). */
export function lens(el: HTMLElement, t: Theme) {
  let th = t;
  let url: string | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let gen = 0;

  function clear() {
    el.style.removeProperty("--lens");
    el.removeAttribute("data-lens");
    if (url) URL.revokeObjectURL(url);
    url = null;
  }
  async function render() {
    const my = ++gen;
    if (th === "frost") return clear();
    try {
      const u = await lensImage(th, el);
      if (my !== gen) { if (u) URL.revokeObjectURL(u); return; }
      if (url) URL.revokeObjectURL(url);
      url = u;
      if (u) {
        el.style.setProperty("--lens", `url("${u}")`);
        el.setAttribute("data-lens", "");
      } else clear();
    } catch {
      clear(); // dann bleibt das CSS-Glas als Rückfall
    }
  }
  function schedule() {
    clearTimeout(timer);
    timer = setTimeout(render, 120);
  }
  const ro = new ResizeObserver(schedule);
  ro.observe(el);
  window.addEventListener("resize", schedule);
  render();
  return {
    update(nt: Theme) {
      th = nt;
      render();
    },
    destroy() {
      gen++;
      clearTimeout(timer);
      ro.disconnect();
      window.removeEventListener("resize", schedule);
      clear();
    },
  };
}
