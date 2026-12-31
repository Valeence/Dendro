import { useEffect, useRef, useState } from 'react';
import { CubeField, IDENTITY, MASCOT_VIEW, VIEW, formVoxels, sampleText, type FormName } from '../scene/cubes';
import { prefersReducedMotion } from '../lib/util';
import { IconCube } from './icons';
import { cx } from './ui';

interface CubeStageProps {
  form: FormName;
  /** Non-zero values flash the cubes, on mount and on every change. The app passes the capture count. */
  flash?: number;
  className?: string;
}

/**
 * Voxel illustration rendered with WebGL. It morphs into a new shape when `form` changes and tilts
 * toward the pointer. A static icon is shown if the WebGL context cannot be created.
 */
export const CubeStage = ({ form, flash, className }: CubeStageProps) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const fieldRef = useRef<CubeField | null>(null);
  const shownForm = useRef<FormName | null>(null);
  const [failed, setFailed] = useState(false);
  // A disposed canvas cannot be drawn on again, so each scene has its own.
  const [scene, setScene] = useState(0);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return undefined;
    let field: CubeField;
    try {
      field = new CubeField(canvas);
    } catch {
      setFailed(true);
      return undefined;
    }
    field.setZoom(0.84);
    fieldRef.current = field;
    // The graphics driver was updated or restarted.
    const onRestored = () => setScene((value) => value + 1);
    canvas.addEventListener('webglcontextrestored', onRestored);
    const onMove = (event: PointerEvent) => {
      const box = canvas.getBoundingClientRect();
      if (box.width === 0) return;
      const x = (event.clientX - (box.left + box.width / 2)) / (window.innerWidth / 2);
      const y = (event.clientY - (box.top + box.height / 2)) / (window.innerHeight / 2);
      field.setPointer(Math.max(-1, Math.min(1, x)), Math.max(-1, Math.min(1, y)));
    };
    const onLeave = () => field.setPointer(0, 0);
    if (!prefersReducedMotion()) {
      window.addEventListener('pointermove', onMove);
      document.documentElement.addEventListener('pointerleave', onLeave);
    }
    return () => {
      canvas.removeEventListener('webglcontextrestored', onRestored);
      window.removeEventListener('pointermove', onMove);
      document.documentElement.removeEventListener('pointerleave', onLeave);
      field.dispose();
      fieldRef.current = null;
      shownForm.current = null;
    };
  }, [scene]);

  useEffect(() => {
    const field = fieldRef.current;
    if (!field || shownForm.current === form) return;
    const first = shownForm.current === null;
    shownForm.current = form;
    // The first shape expands from a single point; later shapes morph from the current one.
    field.form(form, {
      burst: first,
      quat: form === 'mascot' ? MASCOT_VIEW : VIEW,
      duration: prefersReducedMotion() ? 0 : first ? 1500 : 1250,
    });
  }, [form, failed, scene]);

  useEffect(() => {
    if (flash) fieldRef.current?.flash();
  }, [flash]);

  return (
    <div className={cx('dc-cubes', className)} aria-hidden="true">
      {failed ? <IconCube className="dc-cubes__still" size={120} /> : <canvas key={scene} ref={canvasRef} />}
    </div>
  );
};

interface IntroProps {
  /** Called when the app UI can start its entrance, shortly before the intro overlay leaves. */
  onReveal: () => void;
  onDone: () => void;
}

const TIMING = { open: 340, hold: 180, scan: 200, collapse: 820, rest: 120 };

/**
 * Startup animation. A line expands to reveal the app name, a scan line converts the name into
 * cubes, and the cubes collapse into a single cube before the UI is revealed. Any pointer press or
 * non-modifier key skips it.
 */
export const Intro = ({ onReveal, onDone }: IntroProps) => {
  const nameRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [phase, setPhase] = useState<'wait' | 'open' | 'cubes' | 'leaving'>('wait');

  useEffect(() => {
    const timers: number[] = [];
    let raf = 0;
    let field: CubeField | null = null;
    let finished = false;
    let revealed = false;
    const later = (ms: number, run: () => void) => timers.push(window.setTimeout(run, ms));
    const reveal = () => {
      if (revealed) return;
      revealed = true;
      onReveal();
    };
    const finish = () => {
      if (finished) return;
      finished = true;
      reveal();
      setPhase('leaving');
      later(420, onDone);
    };

    const toCubes = () => {
      const canvas = canvasRef.current;
      const name = nameRef.current;
      if (!canvas || !name) return finish();
      try {
        field = new CubeField(canvas);
      } catch {
        return finish();
      }
      field.setTiltAmount(0);
      const stage = canvas.getBoundingClientRect();
      const units = field.unitsPerPixel;
      const voxels = sampleText(name, stage, units, 9);
      if (voxels.length < 20) return finish();
      const box = name.getBoundingClientRect();
      const worldY = (pageY: number) => (stage.top + stage.height / 2 - pageY) * units;
      const band = box.height * units * 0.22;
      field.show(voxels, IDENTITY);
      field.setScan(worldY(box.top) + band, band);
      setPhase('cubes');

      const start = performance.now();
      const scan = (now: number) => {
        const t = Math.min(1, (now - start) / TIMING.scan);
        const e = t < 0.5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2;
        const y = box.top - 6 + e * (box.height + 12);
        field?.setScan(worldY(y), band);
        // Clip the DOM text above the scan line, where the voxel copy has replaced it.
        name.style.clipPath = `inset(${Math.max(0, y - box.top)}px -10% -10% -10%)`;
        if (t < 1) {
          raf = requestAnimationFrame(scan);
          return;
        }
        name.style.visibility = 'hidden';
        field?.setScan(null);
        // This canvas covers the whole window, which is larger than a CubeStage canvas, so the cube
        // is scaled down.
        const k = 0.6;
        const cube = formVoxels('cube').map((v) => ({ ...v, x: v.x * k, y: v.y * k, z: v.z * k, s: v.s * k }));
        field?.morph(cube, { duration: TIMING.collapse, quat: VIEW, onDone: () => later(TIMING.rest, finish) });
        later(TIMING.collapse * 0.62, reveal);
      };
      raf = requestAnimationFrame(scan);
    };

    const begin = () => {
      setPhase('open');
      later(TIMING.open + TIMING.hold, toCubes);
    };
    // The name is sampled into voxels from the rendered text, so wait (up to 900 ms) for the
    // Archivo font to avoid sampling a fallback font.
    const fonts = document.fonts?.load('600 40px Archivo') ?? Promise.resolve();
    void Promise.race([fonts, new Promise((resolve) => window.setTimeout(resolve, 900))]).then(() => {
      if (!finished) begin();
    });

    const skip = (event: Event) => {
      if (event instanceof KeyboardEvent && (event.ctrlKey || event.metaKey || event.altKey || event.key === 'Shift')) return;
      finish();
    };
    window.addEventListener('pointerdown', skip);
    window.addEventListener('keydown', skip);
    // Fallback in case an animation step does not complete.
    later(4200, finish);

    return () => {
      timers.forEach((timer) => window.clearTimeout(timer));
      cancelAnimationFrame(raf);
      window.removeEventListener('pointerdown', skip);
      window.removeEventListener('keydown', skip);
      field?.dispose();
    };
    // Run once on mount; a change of callbacks must not restart the intro.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <div className={cx('dc-intro', `is-${phase}`)} aria-hidden="true">
      <div className="dc-intro__mark">
        <div className="dc-intro__name" ref={nameRef}>
          Dendro
        </div>
        <span className="dc-intro__shade dc-intro__shade--top" />
        <span className="dc-intro__shade dc-intro__shade--bottom" />
      </div>
      <canvas className="dc-intro__canvas" ref={canvasRef} />
    </div>
  );
};

export type { FormName };
