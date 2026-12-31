// Imperative animations used by the interface: the block flip on buttons, block-by-block panel transitions
// and the copy effect. Each one is skipped when the user prefers reduced motion.
import { clamp, prefersReducedMotion } from './util';

/** Expo-out easing, shared with the Dendro Studios website. */
export const OUT = 'cubic-bezier(0.16, 1, 0.3, 1)';

export interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** The element's viewport rectangle, or null when the element is missing or has no size. */
export const boxOf = (element: Element | null | undefined): Box | null => {
  if (!element) return null;
  const r = element.getBoundingClientRect();
  if (r.width <= 0 || r.height <= 0) return null;
  return { left: r.left, top: r.top, width: r.width, height: r.height };
};

// --- Button hover: block flip ---
// A wave of square cells crosses the button from the side the pointer entered. Each cell flickers through
// intermediate colours (tinted with the accent at the leading edge) before it settles on the inverted
// button colours. Finished cells reveal an inverted copy of the label through a clip path; cells still in
// transition are drawn on a small canvas above it.

const ROWS = 4;
// Seconds for a full flip in and for a full flip back out.
const FLIP_IN = 0.42;
const FLIP_OUT = 0.34;
/** Fraction of the overall progress that each cell spends in transition. */
const TURN = 0.3;
const ACCENT: Rgb = [61, 139, 255];

type Rgb = [number, number, number];

const parseRgb = (value: string): Rgb => {
  const m = value.match(/[\d.]+/g)?.map(Number) ?? [0, 0, 0];
  return [m[0] ?? 0, m[1] ?? 0, m[2] ?? 0];
};
const mix = (a: Rgb, b: Rgb, t: number): Rgb => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
const rgb = (tone: Rgb): string => 'rgb(' + (tone[0] | 0) + ',' + (tone[1] | 0) + ',' + (tone[2] | 0) + ')';
/** Deterministic pseudo-random value in [0, 1) per cell, so the pattern is stable between frames. */
const hash = (c: number, r: number, k = 0) => {
  const s = Math.sin(c * 127.1 + r * 311.7 + k * 74.7) * 43758.5453;
  return s - Math.floor(s);
};

interface Cells {
  cols: number;
  w: number;
  h: number;
  base: Rgb;
  inv: Rgb;
}

/**
 * Attaches the block flip hover effect to a button. Expects the button's label, an empty layer styled
 * with the inverted colours and a canvas (see `Button` in components/ui.tsx). Returns a cleanup function.
 */
export const mountPixelFlip = (
  button: HTMLElement,
  label: HTMLElement,
  inv: HTMLElement,
  canvas: HTMLCanvasElement,
): (() => void) => {
  if (prefersReducedMotion() || !matchMedia('(hover: hover)').matches) return () => undefined;
  const ctx = canvas.getContext('2d');
  let p = 0;
  let target = 0;
  let dir = 1;
  let raf = 0;
  let last = 0;
  let cells: Cells | null = null;

  const measure = (): Cells => {
    const w = inv.offsetWidth;
    const h = inv.offsetHeight;
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
    ctx?.setTransform(dpr, 0, 0, dpr, 0, 0);
    return {
      cols: Math.max(2, Math.round(w / (h / ROWS))),
      w,
      h,
      base: parseRgb(getComputedStyle(button).backgroundColor),
      inv: parseRgb(getComputedStyle(inv).backgroundColor),
    };
  };

  const start = (g: Cells, c: number, r: number) => {
    const along = dir > 0 ? c / (g.cols - 1) : 1 - c / (g.cols - 1);
    return along * (1 - TURN) * 0.62 + hash(c, r) * (1 - TURN) * 0.38;
  };

  const draw = () => {
    const g = cells;
    if (!g || !ctx) return;
    const cw = g.w / g.cols;
    const ch = g.h / ROWS;
    ctx.clearRect(0, 0, g.w, g.h);
    let path = '';
    let flipped = 0;
    for (let r = 0; r < ROWS; r += 1)
      for (let c = 0; c < g.cols; c += 1) {
        const u = (p - start(g, c, r)) / TURN;
        const x = Math.floor(c * cw);
        const y = Math.floor(r * ch);
        const cx = Math.ceil((c + 1) * cw) - x;
        const cy = Math.ceil((r + 1) * ch) - y;
        if (u >= 1) {
          path += `M${x} ${y}h${cx}v${cy}h${-cx}z`;
          flipped += 1;
          continue;
        }
        if (u <= 0) continue;
        const flicker = 0.82 + hash(c, r, Math.floor(u * 4)) * 0.36;
        let tone = mix(g.base, g.inv, Math.min(1, u * flicker));
        if (u < 0.35) tone = mix(tone, ACCENT, 0.32 * (1 - u / 0.35));
        ctx.fillStyle = rgb(tone);
        ctx.fillRect(x, y, cx, cy);
      }
    const all = g.cols * ROWS;
    inv.style.clipPath = flipped === all ? 'none' : flipped === 0 ? 'inset(0 0 100% 0)' : `path('${path}')`;
  };

  const tick = (now: number) => {
    raf = 0;
    const dt = Math.min(0.05, (now - last) / 1000);
    last = now;
    const speed = 1 / (target > p ? FLIP_IN : FLIP_OUT);
    p = target > p ? Math.min(target, p + dt * speed) : Math.max(target, p - dt * speed);
    draw();
    if (p !== target) raf = requestAnimationFrame(tick);
    else if (p === 0) button.classList.remove('is-px');
  };

  const go = (to: number, fromX: number | null) => {
    if (to === target) return;
    if ((button as HTMLButtonElement).disabled && to === 1) return;
    if (p === 0 && to === 1) {
      // Copy the label on each flip, since its content can change.
      inv.replaceChildren(...[...label.childNodes].map((node) => node.cloneNode(true)));
      button.classList.add('is-px');
      cells = measure();
    }
    if (fromX !== null && (p === 0 || p === 1)) {
      const box = button.getBoundingClientRect();
      const left = fromX < box.left + box.width / 2;
      dir = (left ? 1 : -1) * (to === 0 ? -1 : 1);
    }
    target = to;
    if (!raf) {
      last = performance.now();
      raf = requestAnimationFrame(tick);
    }
  };

  const enter = (event: PointerEvent) => {
    if (event.pointerType !== 'touch') go(1, event.clientX);
  };
  const leave = (event: PointerEvent) => {
    if (event.pointerType !== 'touch') go(0, event.clientX);
  };
  const focus = () => {
    if (button.matches(':focus-visible')) go(1, null);
  };
  const blur = () => {
    if (!button.matches(':hover')) go(0, null);
  };
  button.addEventListener('pointerenter', enter);
  button.addEventListener('pointerleave', leave);
  button.addEventListener('focus', focus);
  button.addEventListener('blur', blur);
  return () => {
    cancelAnimationFrame(raf);
    button.removeEventListener('pointerenter', enter);
    button.removeEventListener('pointerleave', leave);
    button.removeEventListener('focus', focus);
    button.removeEventListener('blur', blur);
    button.classList.remove('is-px');
  };
};

// --- Panels: block build ---
// The same cell effect at panel scale. The wave spreads from the element that opened the panel, or from
// the panel's centre.

/** Cell size in CSS pixels. */
const CELL = 34;
const BUILD_TURN = 0.3;

/** Reads a colour custom property (hex or rgb()) as RGB, or returns `fallback` when it is not set. */
const cssRgb = (element: Element, property: string, fallback: Rgb): Rgb => {
  const value = getComputedStyle(element).getPropertyValue(property).trim();
  if (!value) return fallback;
  if (value.startsWith('#')) {
    const hex = value.slice(1);
    const full = hex.length === 3 ? hex.split('').map((c) => c + c).join('') : hex;
    return [parseInt(full.slice(0, 2), 16), parseInt(full.slice(2, 4), 16), parseInt(full.slice(4, 6), 16)];
  }
  return parseRgb(value);
};

/** Fixed-position canvas over `box`, scaled for the device pixel ratio (capped at 2). */
const overlayCanvas = (box: Box, zIndex: number): { canvas: HTMLCanvasElement; ctx: CanvasRenderingContext2D | null } => {
  const canvas = document.createElement('canvas');
  const dpr = Math.min(2, window.devicePixelRatio || 1);
  canvas.width = Math.max(1, Math.round(box.width * dpr));
  canvas.height = Math.max(1, Math.round(box.height * dpr));
  canvas.setAttribute('aria-hidden', 'true');
  Object.assign(canvas.style, {
    position: 'fixed',
    left: box.left + 'px',
    top: box.top + 'px',
    width: box.width + 'px',
    height: box.height + 'px',
    zIndex: String(zIndex),
    pointerEvents: 'none',
  });
  const ctx = canvas.getContext('2d');
  ctx?.setTransform(dpr, 0, 0, dpr, 0, 0);
  document.body.append(canvas);
  return { canvas, ctx };
};

interface BuildOptions {
  /** Box the wave starts from, in viewport coordinates. Defaults to the panel's centre. */
  from?: Box | null;
  /** Run the effect backwards to hide the panel, ending at `from`. */
  reverse?: boolean;
  onDone?: () => void;
}

/**
 * Reveals a panel block by block, or hides it with `reverse`. Finished blocks show the panel itself
 * through a clip path; blocks in transition are drawn on an overlay canvas. Returns a function that stops
 * the animation and removes the clip without calling `onDone`.
 */
export const blockBuild = (panel: HTMLElement, options: BuildOptions = {}): (() => void) => {
  const { from = null, reverse = false, onDone } = options;
  if (prefersReducedMotion()) {
    onDone?.();
    return () => undefined;
  }
  const rect = panel.getBoundingClientRect();
  const box: Box = { left: rect.left, top: rect.top, width: rect.width, height: rect.height };
  const cols = Math.max(2, Math.round(box.width / CELL));
  const rows = Math.max(2, Math.round(box.height / CELL));
  const cw = box.width / cols;
  const ch = box.height / rows;
  const ox = from ? clamp(from.left + from.width / 2 - box.left, 0, box.width) : box.width / 2;
  const oy = from ? clamp(from.top + from.height / 2 - box.top, 0, box.height) : box.height / 2;
  const reach = Math.max(
    Math.hypot(ox, oy),
    Math.hypot(box.width - ox, oy),
    Math.hypot(ox, box.height - oy),
    Math.hypot(box.width - ox, box.height - oy),
  );
  const starts = new Float32Array(cols * rows);
  for (let r = 0; r < rows; r += 1)
    for (let c = 0; c < cols; c += 1) {
      const d = Math.hypot((c + 0.5) * cw - ox, (r + 0.5) * ch - oy) / reach;
      starts[r * cols + c] = d * (1 - BUILD_TURN) * 0.68 + hash(c, r) * (1 - BUILD_TURN) * 0.32;
    }
  const dark = parseRgb(getComputedStyle(panel).backgroundColor);
  const light = cssRgb(panel, '--text', [236, 235, 230]);
  const { canvas, ctx } = overlayCanvas(box, 70);
  const duration = reverse ? 340 : 620;
  const began = performance.now();
  let raf = 0;
  let stopped = false;

  const draw = (p: number) => {
    ctx?.clearRect(0, 0, box.width, box.height);
    let path = '';
    for (let r = 0; r < rows; r += 1) {
      const y = Math.floor(r * ch);
      const h = Math.ceil((r + 1) * ch) - y;
      let run = -1;
      for (let c = 0; c <= cols; c += 1) {
        const u = c < cols ? (p - starts[r * cols + c]) / BUILD_TURN : 0;
        const built = c < cols && u >= 1;
        // Merge runs of adjacent finished blocks into one rectangle to keep the clip path short.
        if (built && run < 0) run = c;
        if (!built && run >= 0) {
          const x = Math.floor(run * cw);
          const end = Math.ceil(c * cw);
          path += 'M' + x + ' ' + y + 'h' + (end - x) + 'v' + h + 'h' + (x - end) + 'z';
          run = -1;
        }
        if (c === cols || built || u <= 0 || !ctx) continue;
        const flicker = 0.82 + hash(c, r, Math.floor(u * 4)) * 0.36;
        let tone = mix(light, dark, Math.min(1, u * flicker));
        if (u < 0.35) tone = mix(tone, ACCENT, 0.3 * (1 - u / 0.35));
        const x = Math.floor(c * cw);
        ctx.fillStyle = rgb(tone);
        ctx.fillRect(x, y, Math.ceil((c + 1) * cw) - x, h);
      }
    }
    panel.style.clipPath = path ? "path('" + path + "')" : 'inset(0 0 100% 0)';
  };

  const finish = () => {
    if (stopped) return;
    stopped = true;
    cancelAnimationFrame(raf);
    canvas.remove();
    if (!reverse) panel.style.clipPath = '';
    onDone?.();
  };
  const tick = (now: number) => {
    const t = Math.min(1, (now - began) / duration);
    draw(reverse ? 1 - t : t);
    if (t < 1) raf = requestAnimationFrame(tick);
    else finish();
  };
  draw(reverse ? 1 : 0);
  raf = requestAnimationFrame(tick);
  return () => {
    if (stopped) return;
    stopped = true;
    cancelAnimationFrame(raf);
    canvas.remove();
    panel.style.clipPath = '';
  };
};

// --- Content swaps: block wipe ---

// Only one block transition runs at a time. A call made during one swaps immediately.
let transitionBusy = false;

/**
 * Swaps an area's content behind a block wipe. Blocks cover the area from the left, `swap` runs while it is
 * fully covered, then the blocks clear.
 */
export const blockTransition = (area: HTMLElement, swap: () => void) => {
  if (prefersReducedMotion() || transitionBusy) {
    swap();
    return;
  }
  transitionBusy = true;
  const rect = area.getBoundingClientRect();
  const box: Box = { left: rect.left, top: rect.top, width: rect.width, height: rect.height };
  const cols = Math.max(2, Math.round(box.width / CELL));
  const rows = Math.max(2, Math.round(box.height / CELL));
  const cw = box.width / cols;
  const ch = box.height / rows;
  const dark = cssRgb(area, '--bg', [11, 11, 10]);
  const light = cssRgb(area, '--text', [236, 235, 230]);
  const { canvas, ctx } = overlayCanvas(box, 40);
  const COVER = 230;
  const OPEN = 340;
  const began = performance.now();
  let swapped = false;

  const draw = (p: number, opening: boolean) => {
    if (!ctx) return;
    ctx.clearRect(0, 0, box.width, box.height);
    for (let r = 0; r < rows; r += 1)
      for (let c = 0; c < cols; c += 1) {
        const start = (c / (cols - 1)) * (1 - BUILD_TURN) * 0.66 + hash(c, r, opening ? 3 : 0) * (1 - BUILD_TURN) * 0.34;
        const u = (p - start) / BUILD_TURN;
        // While covering, a cell goes from empty to solid; while clearing, from solid to empty.
        if (opening ? u >= 1 : u <= 0) continue;
        let tone = dark;
        if (u > 0 && u < 1) {
          const flicker = 0.8 + hash(c, r, Math.floor(u * 4)) * 0.4;
          tone = mix(dark, light, Math.sin(Math.PI * u) * 0.42 * flicker);
          if (u < 0.35) tone = mix(tone, ACCENT, 0.3 * (1 - u / 0.35));
        }
        const x = Math.floor(c * cw);
        const y = Math.floor(r * ch);
        ctx.fillStyle = rgb(tone);
        ctx.fillRect(x, y, Math.ceil((c + 1) * cw) - x, Math.ceil((r + 1) * ch) - y);
      }
  };

  const tick = (now: number) => {
    const elapsed = now - began;
    if (elapsed < COVER) {
      draw(elapsed / COVER, false);
    } else {
      if (!swapped) {
        swapped = true;
        draw(1, false);
        swap();
      }
      const t = Math.min(1, (elapsed - COVER) / OPEN);
      draw(t, true);
      if (t >= 1) {
        canvas.remove();
        transitionBusy = false;
        return;
      }
    }
    requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
};

// --- Copy feedback ---

/**
 * Copy feedback. The visible part of an image or video splits into blocks that fly into `target` and
 * shrink, nearest blocks first, then `target` pulses. Purely visual; it does not delay the copy itself.
 */
export const absorbInto = (
  picture: HTMLImageElement | HTMLVideoElement | null | undefined,
  target: Element | null | undefined,
) => {
  if (!picture || !target || prefersReducedMotion()) return;
  const isVideo = picture instanceof HTMLVideoElement;
  const naturalWidth = isVideo ? picture.videoWidth : picture.naturalWidth;
  const naturalHeight = isVideo ? picture.videoHeight : picture.naturalHeight;
  if (naturalWidth === 0 || (isVideo ? picture.readyState < 2 : !picture.complete)) return;
  const box = picture.getBoundingClientRect();
  // Videos use object-fit: contain, so only the letterboxed frame is used.
  const fit = isVideo ? Math.min(box.width / naturalWidth, box.height / naturalHeight) : 0;
  const full = isVideo
    ? new DOMRect(
        box.left + (box.width - naturalWidth * fit) / 2,
        box.top + (box.height - naturalHeight * fit) / 2,
        naturalWidth * fit,
        naturalHeight * fit,
      )
    : box;
  const frame = isVideo ? full : picture.parentElement?.getBoundingClientRect() ?? full;
  // Clip to the visible part, since a zoomed image can be larger than its container.
  const left = Math.max(full.left, frame.left);
  const top = Math.max(full.top, frame.top);
  const right = Math.min(full.right, frame.right);
  const bottom = Math.min(full.bottom, frame.bottom);
  if (right - left < 8 || bottom - top < 8) return;
  const goal = target.getBoundingClientRect();
  const gx = goal.left + goal.width / 2;
  const gy = goal.top + goal.height / 2;
  const { canvas, ctx } = overlayCanvas({ left: 0, top: 0, width: window.innerWidth, height: window.innerHeight }, 90);
  if (!ctx) {
    canvas.remove();
    return;
  }
  const rows = Math.max(4, Math.min(9, Math.round((bottom - top) / 56)));
  const size = (bottom - top) / rows;
  const cols = Math.max(3, Math.round((right - left) / size));
  const cw = (right - left) / cols;
  const sx = naturalWidth / full.width;
  const sy = naturalHeight / full.height;
  let far = 1;
  for (const [x, y] of [[left, top], [right, top], [left, bottom], [right, bottom]]) far = Math.max(far, Math.hypot(x - gx, y - gy));
  const LIFE = 0.5;
  const DURATION = 760;
  const began = performance.now();
  let landed = false;

  const tick = (now: number) => {
    const p = Math.min(1, (now - began) / DURATION);
    ctx.clearRect(0, 0, window.innerWidth, window.innerHeight);
    // Brief flash over the source area.
    if (p < 0.22) {
      ctx.fillStyle = 'rgba(236,235,230,' + (0.14 * (1 - p / 0.22)).toFixed(3) + ')';
      ctx.fillRect(left, top, right - left, bottom - top);
    }
    for (let r = 0; r < rows; r += 1)
      for (let c = 0; c < cols; c += 1) {
        const x0 = left + c * cw;
        const y0 = top + r * size;
        const cx = x0 + cw / 2;
        const cy = y0 + size / 2;
        const near = Math.hypot(cx - gx, cy - gy) / far;
        const u = (p - (near * 0.36 + hash(c, r) * 0.14)) / LIFE;
        if (u <= 0 || u >= 1) continue;
        const e = u * u * u;
        // Quadratic Bezier with its control point above the start, so blocks lift before falling into place.
        const mx = cx + (gx - cx) * 0.25;
        const my = cy + (gy - cy) * 0.25 - 46 * (0.4 + hash(c, r, 5));
        const k = 1 - e;
        const x = k * k * cx + 2 * k * e * mx + e * e * gx;
        const y = k * k * cy + 2 * k * e * my + e * e * gy;
        const scale = 1 - 0.9 * e;
        ctx.save();
        ctx.translate(x, y);
        ctx.rotate((hash(c, r, 9) - 0.5) * 1.4 * e);
        ctx.globalAlpha = u > 0.86 ? (1 - u) / 0.14 : 1;
        const w = cw * scale;
        const h = size * scale;
        try {
          ctx.drawImage(picture, (x0 - full.left) * sx, (y0 - full.top) * sy, cw * sx, size * sy, -w / 2, -h / 2, w, h);
        } catch {
          // Skip the block if the source cannot be drawn.
        }
        ctx.fillStyle = 'rgba(61,139,255,' + (0.6 * e).toFixed(3) + ')';
        ctx.fillRect(-w / 2, -h / 2, w, h);
        ctx.restore();
      }
    if (!landed && p > 0.5) {
      landed = true;
      (target as HTMLElement).animate(
        [
          { transform: 'scale(1)', boxShadow: '0 0 0 0 rgba(61,139,255,0.9)' },
          { transform: 'scale(0.94)', boxShadow: '0 0 0 3px rgba(61,139,255,0.9)', offset: 0.25 },
          { transform: 'scale(1.05)', boxShadow: '0 0 0 6px rgba(61,139,255,0)', offset: 0.6 },
          { transform: 'scale(1)', boxShadow: '0 0 0 0 rgba(61,139,255,0)' },
        ],
        { duration: 520, easing: OUT },
      );
    }
    if (p < 1) requestAnimationFrame(tick);
    else canvas.remove();
  };
  requestAnimationFrame(tick);
};
