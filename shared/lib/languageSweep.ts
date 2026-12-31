import { flushSync } from 'react-dom';
import type { Language } from './hub';
import { prefersReducedMotion } from './util';

/** Time for the line to travel from the top of the window to the bottom. */
const DURATION = 760;
const EASE = 'cubic-bezier(0.65, 0, 0.35, 1)';

let sweeping = false;

/** Copies the page as it is now. `cloneNode` leaves canvases empty and starts CSS animations again. */
const still = (root: HTMLElement): HTMLElement => {
  const ghost = root.cloneNode(true) as HTMLElement;
  ghost.setAttribute('aria-hidden', 'true');
  ghost.classList.add('dc-langscan-ghost');
  ghost.inert = true;
  const live = root.querySelectorAll('canvas');
  ghost.querySelectorAll('canvas').forEach((copy, index) => {
    if (live[index].width && live[index].height) copy.getContext('2d')?.drawImage(live[index], 0, 0);
  });
  document.body.append(ghost);
  for (const animation of ghost.getAnimations({ subtree: true })) {
    if (animation.effect?.getComputedTiming().endTime !== Infinity) animation.finish();
  }
  return ghost;
};

/** When the line reaches `y`, found by searching the easing curve, close to an ease-in-out cubic. */
const arrival = (y: number, height: number): number => {
  const target = Math.min(1, Math.max(0, (y + 12) / (height + 24)));
  let lo = 0;
  let hi = 1;
  for (let i = 0; i < 14; i += 1) {
    const mid = (lo + hi) / 2;
    const eased = mid < 0.5 ? 4 * mid ** 3 : 1 - (-2 * mid + 2) ** 3 / 2;
    if (eased < target) lo = mid;
    else hi = mid;
  }
  return lo * DURATION;
};

/**
 * Changes the language of the page under a line that sweeps it from top to bottom. A still copy of the
 * page in the old language is clipped away as the line goes down, and each text lights up as it passes.
 * `apply` sets the state that holds the language. It runs alone when there is nothing to watch.
 */
export const sweepLanguage = (language: Language, apply: () => void) => {
  const root = document.getElementById('root');
  // A window that is not shown (`data-away`) would play the sweep later, over another page.
  if (!root || sweeping || prefersReducedMotion() || document.documentElement.dataset.away !== undefined) {
    apply();
    return;
  }
  sweeping = true;
  const ghost = still(root);
  flushSync(apply);

  const height = window.innerHeight;
  const line = document.createElement('div');
  line.className = 'dc-langscan';
  line.setAttribute('aria-hidden', 'true');
  line.innerHTML = `<span class="dc-langscan__tag">${language.toUpperCase()}</span>`;
  document.body.append(line);

  const timing = { duration: DURATION, easing: EASE, fill: 'forwards' as const };
  ghost.animate([{ clipPath: 'inset(0 0 0 0)' }, { clipPath: 'inset(100% 0 0 0)' }], timing);
  const travel = line.animate(
    [
      { transform: 'translate3d(0, -12px, 0)', opacity: 0 },
      { opacity: 1, offset: 0.12 },
      { opacity: 1, offset: 0.88 },
      { transform: `translate3d(0, ${height + 12}px, 0)`, opacity: 0 },
    ],
    timing,
  );

  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const seen = new Set<Element>();
  for (let node = walker.nextNode(); node && seen.size < 400; node = walker.nextNode()) {
    const element = node.parentElement;
    if (!element || seen.has(element) || !node.textContent?.trim()) continue;
    seen.add(element);
    const box = element.getBoundingClientRect();
    if (box.width === 0 || box.bottom < 0 || box.top > height) continue;
    element.animate(
      [{ color: 'var(--accent)' }, { color: 'var(--accent-hi)' }, { color: getComputedStyle(element).color }],
      { duration: 560, delay: arrival(box.top, height), easing: 'cubic-bezier(0.16, 1, 0.3, 1)', fill: 'backwards' },
    );
  }

  travel.onfinish = () => {
    ghost.remove();
    line.remove();
    sweeping = false;
  };
};
