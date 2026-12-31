import React, { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { OUT, blockBuild, boxOf, mountPixelFlip, type Box } from '../lib/motion';
import type { Toast } from '../lib/types';
import { prefersReducedMotion } from '../lib/util';
import { IconArrowRight, IconCheck, IconClose, IconWarning } from './icons';

/** Joins the truthy class names. */
export const cx = (...parts: Array<string | false | null | undefined>): string => parts.filter(Boolean).join(' ');

// --- Buttons ---

interface ButtonProps extends React.ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: 'primary' | 'quiet';
  size?: 'md' | 'sm';
  icon?: React.ReactNode;
  /** Shows a trailing arrow that shifts forward on hover. */
  arrow?: boolean;
  /** Replaces the icon with a busy indicator and disables the button. */
  busy?: boolean;
}

/**
 * Standard text button. On hover, `mountPixelFlip` swaps the label for its inverted copy with a
 * block animation; the inverted layer and the canvas exist only for that effect.
 */
export const Button = React.forwardRef<HTMLButtonElement, ButtonProps>(
  ({ variant = 'quiet', size = 'md', icon, arrow, busy, className, children, disabled, ...rest }, forwarded) => {
    const ref = useRef<HTMLButtonElement | null>(null);
    const labelRef = useRef<HTMLSpanElement | null>(null);
    const invRef = useRef<HTMLSpanElement | null>(null);
    const canvasRef = useRef<HTMLCanvasElement | null>(null);

    useEffect(() => {
      if (!ref.current || !labelRef.current || !invRef.current || !canvasRef.current) return undefined;
      return mountPixelFlip(ref.current, labelRef.current, invRef.current, canvasRef.current);
    }, []);

    return (
      <button
        type="button"
        {...rest}
        ref={(node) => {
          ref.current = node;
          if (typeof forwarded === 'function') forwarded(node);
          else if (forwarded) forwarded.current = node;
        }}
        disabled={disabled || busy}
        className={cx('dc-btn', `dc-btn--${variant}`, size === 'sm' && 'dc-btn--small', busy && 'is-busy', className)}
      >
        <span className="dc-btn__label" ref={labelRef}>
          {busy ? <BusyCube /> : icon}
          <span>{children}</span>
          {arrow && <IconArrowRight className="dc-arrow" size={14} />}
        </span>
        <span className="dc-btn__inv" ref={invRef} aria-hidden="true" />
        <canvas className="dc-btn__px" ref={canvasRef} aria-hidden="true" />
      </button>
    );
  },
);
Button.displayName = 'Button';

interface IconButtonProps extends React.ButtonHTMLAttributes<HTMLButtonElement> {
  label: string;
  active?: boolean;
}

export const IconButton = React.forwardRef<HTMLButtonElement, IconButtonProps>(
  ({ label, active, className, children, ...rest }, ref) => (
    <button
      type="button"
      {...rest}
      ref={ref}
      aria-label={label}
      title={label}
      className={cx('dc-iconbtn', active && 'is-active', className)}
    >
      {children}
    </button>
  ),
);
IconButton.displayName = 'IconButton';

/** Low-emphasis text button; its hover underline is drawn in CSS. */
export const TextButton = ({ className, children, ...rest }: React.ButtonHTMLAttributes<HTMLButtonElement>) => (
  <button type="button" {...rest} className={cx('dc-textbtn', className)}>
    {children}
  </button>
);

/** Busy indicator drawn as a small cube that rotates a quarter turn at a time (animated in CSS). */
export const BusyCube = ({ className }: { className?: string }) => (
  <span className={cx('dc-busy', className)} aria-hidden="true" />
);

// --- Form controls ---

interface ToggleProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label: string;
  disabled?: boolean;
}

export const Toggle = ({ checked, onChange, label, disabled }: ToggleProps) => (
  <button
    type="button"
    role="switch"
    aria-checked={checked}
    aria-label={label}
    disabled={disabled}
    className={cx('dc-toggle', checked && 'is-on')}
    onClick={() => onChange(!checked)}
  >
    <span className="dc-toggle__knob" />
  </button>
);

interface SliderProps {
  value: number;
  min: number;
  max: number;
  step: number;
  onChange: (value: number) => void;
  label: string;
}

export const Slider = ({ value, min, max, step, onChange, label }: SliderProps) => {
  const fill = max > min ? ((value - min) / (max - min)) * 100 : 0;
  return (
    <input
      className="dc-slider"
      type="range"
      aria-label={label}
      min={min}
      max={max}
      step={step}
      value={value}
      style={{ '--fill': `${fill}%` } as React.CSSProperties}
      onChange={(event) => onChange(Number(event.target.value))}
    />
  );
};

interface SegmentedProps<T extends string> {
  value: T;
  options: Array<{ value: T; label: React.ReactNode }>;
  onChange: (value: T) => void;
  label: string;
}

/**
 * Segmented control with the semantics and the keys of a radio group. The plate under the selected
 * option is measured from the DOM and re-measured when the control resizes, since labels change width
 * with the language.
 */
export const Segmented = <T extends string>({ value, options, onChange, label }: SegmentedProps<T>) => {
  const ref = useRef<HTMLDivElement | null>(null);
  const [plate, setPlate] = useState<{ left: number; width: number } | null>(null);

  useLayoutEffect(() => {
    const root = ref.current;
    if (!root) return undefined;
    const place = () => {
      const active = root.querySelector<HTMLElement>('[aria-checked="true"]');
      setPlate(active ? { left: active.offsetLeft, width: active.offsetWidth } : null);
    };
    place();
    const observer = new ResizeObserver(place);
    observer.observe(root);
    return () => observer.disconnect();
  }, [value, options.length]);

  const at = options.findIndex((option) => option.value === value);
  const onKey = (event: React.KeyboardEvent) => {
    const last = options.length - 1;
    const moves: Record<string, number> = {
      ArrowRight: at === last ? 0 : at + 1,
      ArrowDown: at === last ? 0 : at + 1,
      ArrowLeft: at <= 0 ? last : at - 1,
      ArrowUp: at <= 0 ? last : at - 1,
      Home: 0,
      End: last,
    };
    if (!(event.key in moves)) return;
    event.preventDefault();
    const to = moves[event.key];
    ref.current?.querySelectorAll<HTMLElement>('[role="radio"]')[to]?.focus();
    if (to !== at) onChange(options[to].value);
  };

  return (
    <div className="dc-segmented" role="radiogroup" aria-label={label} ref={ref} onKeyDown={onKey}>
      {plate && <span className="dc-segmented__plate" style={{ transform: `translateX(${plate.left}px)`, width: plate.width }} />}
      {options.map((option, index) => (
        <button
          key={option.value}
          type="button"
          role="radio"
          aria-checked={option.value === value}
          tabIndex={index === Math.max(at, 0) ? 0 : -1}
          onClick={() => onChange(option.value)}
        >
          {option.label}
        </button>
      ))}
    </div>
  );
};

interface FieldProps extends React.InputHTMLAttributes<HTMLInputElement> {
  label: string;
  hint?: React.ReactNode;
  mono?: boolean;
}

export const Field = ({ label, hint, mono, className, ...rest }: FieldProps) => (
  <label className={cx('dc-field', className)}>
    <span className="dc-field__label">{label}</span>
    <input className={cx('dc-input', mono && 'dc-input--mono')} spellCheck={false} autoComplete="off" {...rest} />
    {hint && <span className="dc-field__hint">{hint}</span>}
  </label>
);

/** Renders a shortcut string such as `Ctrl+Shift+A` as one `<kbd>` per key. */
export const Keys = ({ shortcut, className }: { shortcut: string; className?: string }) => (
  <span className={cx('dc-keys', className)}>
    {shortcut
      .split('+')
      .filter(Boolean)
      .map((key, index) => (
        <kbd key={`${key}-${index}`}>{key}</kbd>
      ))}
  </span>
);

export const Tag = ({ children, className }: { children: React.ReactNode; className?: string }) => (
  <span className={cx('dc-tag', className)}>{children}</span>
);

// --- Hover plate ---

/**
 * Moves a highlight element (`plateRef`) under the item the pointer is over. Items are the elements
 * inside `containerRef` that match `selector`. The plate is styled directly rather than through
 * React state, so pointer movement does not re-render the container.
 */
export const useHoverPlate = (selector: string, axis: 'x' | 'y' = 'x') => {
  const containerRef = useRef<HTMLElement | null>(null);
  const plateRef = useRef<HTMLSpanElement | null>(null);

  useEffect(() => {
    const container = containerRef.current;
    const plate = plateRef.current;
    if (!container || !plate) return undefined;
    let hovered: HTMLElement | null = null;
    const place = (item: HTMLElement, jump: boolean) => {
      const side = axis === 'x' ? 'width' : 'height';
      const size = `${axis === 'x' ? item.offsetWidth : item.offsetHeight}px`;
      const shift = axis === 'x' ? `translateX(${item.offsetLeft}px)` : `translateY(${item.offsetTop}px)`;
      if (plate.style[side] === size && plate.style.transform === shift) return;
      if (jump) plate.style.transition = 'none';
      plate.style[side] = size;
      plate.style.transform = shift;
      if (jump) {
        void plate.offsetWidth;
        plate.style.transition = '';
      }
    };
    const over = (event: PointerEvent) => {
      const item = (event.target as Element).closest<HTMLElement>(selector);
      if (!item || !container.contains(item)) return;
      // When the plate appears, place it without a transition so it does not slide in from where it
      // was last hidden. Reading offsetWidth forces a reflow before the transition is restored.
      place(item, !hovered);
      hovered = item;
      plate.style.opacity = '1';
    };
    const leave = () => {
      hovered = null;
      plate.style.opacity = '0';
    };
    // An item added or removed next to the hovered one moves it under a still pointer.
    const observer = new ResizeObserver(() => {
      if (hovered && container.contains(hovered)) place(hovered, true);
      else leave();
    });
    observer.observe(container);
    container.addEventListener('pointerover', over);
    container.addEventListener('pointerleave', leave);
    return () => {
      observer.disconnect();
      container.removeEventListener('pointerover', over);
      container.removeEventListener('pointerleave', leave);
    };
  }, [axis, selector]);

  return { containerRef, plateRef };
};

interface HoverRowProps extends React.HTMLAttributes<HTMLElement> {
  as?: 'nav' | 'div';
}

/** Row of buttons with a hover plate. The row must be positioned in CSS. */
export const HoverRow = ({ as: Row = 'nav', children, ...rest }: HoverRowProps) => {
  const { containerRef, plateRef } = useHoverPlate('button', 'x');
  return (
    <Row
      {...rest}
      ref={(node: HTMLElement | null) => {
        containerRef.current = node;
      }}
    >
      <span className="dc-nav__plate" ref={plateRef} />
      {children}
    </Row>
  );
};

// --- Rolling cube ---

/**
 * Lit cube under the current item of a bar, found with the `current` selector. The bar is the
 * parent of the cube and must be positioned. The cube rolls a quarter turn towards the new item when
 * that item changes; when the same item only moves (fonts, language, window size), it follows at once.
 */
export const RollingCube = ({ current }: { current: string }) => {
  const ref = useRef<HTMLSpanElement | null>(null);
  const last = useRef<{ item: HTMLElement; x: number } | null>(null);
  const turns = useRef(0);

  const place = useCallback(() => {
    const cube = ref.current;
    const bar = cube?.parentElement;
    if (!cube || !bar) return;
    const item = bar.querySelector<HTMLElement>(current);
    // Nothing can be measured while the bar is hidden. The cube keeps its position until then.
    if (item && !item.offsetWidth) return;
    cube.hidden = !item;
    if (!item) {
      last.current = null;
      return;
    }
    // Offsets ignore transforms, so an entrance still playing in the bar does not shift the result.
    let x = item.offsetWidth / 2;
    for (let node: Element | null = item; node instanceof HTMLElement && node !== bar; node = node.offsetParent) {
      x += node.offsetLeft;
    }
    x = Math.round(x);
    const before = last.current;
    if (before?.item === item && before.x === x) return;
    last.current = { item, x };
    const rolls = before !== null && before.item !== item;
    if (rolls) turns.current += x > before.x ? 1 : -1;
    else cube.style.transition = 'none';
    cube.style.setProperty('--x', `${x}px`);
    cube.style.setProperty('--r', `${turns.current * 90}deg`);
    if (!rolls) {
      void cube.offsetWidth;
      cube.style.transition = '';
    }
  }, [current]);

  useLayoutEffect(place);
  useEffect(() => {
    const bar = ref.current?.parentElement;
    if (!bar) return undefined;
    void document.fonts?.ready.then(place);
    const observer = new ResizeObserver(place);
    observer.observe(bar);
    return () => observer.disconnect();
  }, [place]);

  return <span className="dc-nav__cube" ref={ref} aria-hidden="true" />;
};

// --- Dialogs ---

interface DialogProps {
  open: boolean;
  onClose: () => void;
  /** Element the dialog builds out of when it opens and back into when it closes. */
  origin?: () => Element | null | undefined;
  /** Text shown in the dialog's title bar. */
  label?: React.ReactNode;
  className?: string;
  /** Renders without the title bar and padding (used by the capture viewer). */
  bare?: boolean;
  /** Ignores backdrop clicks and Escape, for example while a service is being connected. */
  locked?: boolean;
  children: React.ReactNode;
}

/** Open dialogs in stacking order, topmost last. Used to route Escape to the top dialog only. */
const openDialogs: object[] = [];

/**
 * Whether at least `depth` dialogs are open. Views use it to leave keyboard input to a dialog
 * opened on top of them.
 */
export const isDialogOpen = (depth = 1): boolean => openDialogs.length >= depth;

/**
 * Returns `value`, or the last non-empty value it had. Dialog content uses this to keep rendering
 * while the dialog plays its closing animation after the value has been cleared.
 */
export const useRetained = <T,>(value: T | null | undefined): T | null => {
  const last = useRef<T | null>(null);
  if (value) last.current = value;
  return value ?? last.current;
};

/**
 * Modal dialog rendered in a portal. It stays mounted after `open` turns false until its closing
 * animation has finished.
 */
export const Dialog = ({ open, onClose, origin, label, className, bare, locked, children }: DialogProps) => {
  const [mounted, setMounted] = useState(open);
  const [shown, setShown] = useState(false);
  const panelRef = useRef<HTMLDivElement | null>(null);
  const originBox = useRef<Box | null>(null);
  const closing = useRef(false);
  const stopBuild = useRef<(() => void) | null>(null);

  useLayoutEffect(() => {
    if (open) {
      closing.current = false;
      originBox.current = boxOf(origin?.());
      setMounted(true);
    } else if (mounted && !closing.current) {
      closing.current = true;
      setShown(false);
      const panel = panelRef.current;
      if (!panel) {
        setMounted(false);
        return;
      }
      stopBuild.current?.();
      // Animate the panel back into its origin. If the dialog reopens before the animation ends,
      // `closing` is reset and the panel stays mounted.
      stopBuild.current = blockBuild(panel, {
        from: boxOf(origin?.()) ?? originBox.current,
        reverse: true,
        onDone: () => {
          if (closing.current) setMounted(false);
        },
      });
    }
    // `origin` is only read when the dialog opens or closes, so it is not a dependency.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  useLayoutEffect(() => {
    if (!mounted || !open) return undefined;
    const panel = panelRef.current;
    if (!panel) return undefined;
    setShown(true);
    stopBuild.current?.();
    // Build the panel out of its origin in blocks and fade the content in once the panel has
    // started to form.
    stopBuild.current = blockBuild(panel, { from: originBox.current });
    if (!prefersReducedMotion()) {
      (panel.firstElementChild as HTMLElement | null)?.animate(
        [
          { opacity: 0, filter: 'blur(6px)' },
          { opacity: 1, filter: 'blur(0)' },
        ],
        { duration: 420, delay: 160, easing: OUT, fill: 'backwards' },
      );
    }
    const opener = document.activeElement as HTMLElement | null;
    // Tab stays in the dialog. Messages can still be closed.
    const behind = [...document.body.children].filter(
      (element) => !element.contains(panel) && !element.matches('.dc-toasts, [inert]'),
    );
    behind.forEach((element) => element.setAttribute('inert', ''));
    const focusable = panel.querySelector<HTMLElement>('[data-autofocus], input, textarea');
    const timer = window.setTimeout(() => (focusable ?? panel).focus({ preventScroll: true }), 60);
    return () => {
      window.clearTimeout(timer);
      behind.forEach((element) => element.removeAttribute('inert'));
      // React ends its update by focusing again what had the focus before it.
      queueMicrotask(() => opener?.focus({ preventScroll: true }));
    };
  }, [mounted, open]);

  // With stacked dialogs, Escape closes only the topmost one.
  const token = useRef({});
  const latest = useRef({ onClose, locked });
  latest.current = { onClose, locked };
  useEffect(() => {
    if (!open) return undefined;
    const mine = token.current;
    openDialogs.push(mine);
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented || latest.current.locked) return;
      if (openDialogs[openDialogs.length - 1] !== mine) return;
      event.preventDefault();
      latest.current.onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
      const at = openDialogs.lastIndexOf(mine);
      if (at >= 0) openDialogs.splice(at, 1);
    };
  }, [open]);

  if (!mounted) return null;
  return createPortal(
    <div className={cx('dc-dialog', shown && 'is-open')} role="dialog" aria-modal="true">
      <div className="dc-dialog__veil" onClick={() => !locked && onClose()} />
      <div className={cx('dc-dialog__panel', bare && 'dc-dialog__panel--bare', className)} ref={panelRef} tabIndex={-1}>
        <div className="dc-dialog__inner">
          {!bare && (
            <div className="dc-dialog__bar">
              <span className="dc-mono">{label}</span>
              <button
                type="button"
                className="dc-close"
                onClick={onClose}
                aria-label={document.documentElement.lang === 'en' ? 'Close' : 'Fermer'}
              >
                <IconClose size={14} />
              </button>
            </div>
          )}
          {children}
        </div>
      </div>
    </div>,
    document.body,
  );
};

// --- Menu ---

export interface MenuItem {
  id: string;
  label: React.ReactNode;
  icon?: React.ReactNode;
  disabled?: boolean;
  danger?: boolean;
  /** Marks the item as the current choice; the menu shows its cube indicator next to it. */
  current?: boolean;
  onSelect: () => void;
}

interface MenuProps {
  items: MenuItem[];
  /** Renders the trigger button. Focus returns to its ref when the menu closes from inside. */
  trigger: (props: { open: boolean; toggle: () => void; ref: React.RefObject<HTMLButtonElement> }) => React.ReactNode;
  align?: 'left' | 'right';
  placement?: 'down' | 'up';
}

/** Dropdown menu with arrow-key navigation. The opening animation and item stagger are in CSS. */
export const Menu = ({ items, trigger, align = 'right', placement = 'down' }: MenuProps) => {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement | null>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const { containerRef, plateRef } = useHoverPlate('[role="menuitem"]', 'y');
  const currentIndex = items.findIndex((item) => item.current);

  useEffect(() => {
    if (!open) return undefined;
    const onDown = (event: PointerEvent) => {
      if (!rootRef.current?.contains(event.target as Node)) setOpen(false);
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return;
      event.preventDefault();
      event.stopPropagation();
      setOpen(false);
      buttonRef.current?.focus({ preventScroll: true });
    };
    document.addEventListener('pointerdown', onDown);
    window.addEventListener('keydown', onKey, true);
    return () => {
      document.removeEventListener('pointerdown', onDown);
      window.removeEventListener('keydown', onKey, true);
    };
  }, [open]);

  const onPanelKey = (event: React.KeyboardEvent) => {
    const options = [...(rootRef.current?.querySelectorAll<HTMLElement>('[role="menuitem"]:not(:disabled)') ?? [])];
    const index = options.indexOf(document.activeElement as HTMLElement);
    const moves: Record<string, number> = { ArrowDown: index + 1, ArrowUp: index - 1, Home: 0, End: options.length - 1 };
    if (!(event.key in moves) || options.length === 0) return;
    event.preventDefault();
    options[(moves[event.key] + options.length) % options.length].focus({ preventScroll: true });
  };

  return (
    <div className={cx('dc-menu', open && 'is-open', `dc-menu--${align}`, `dc-menu--${placement}`)} ref={rootRef}>
      {trigger({ open, toggle: () => setOpen((value) => !value), ref: buttonRef })}
      {/* React 18 has no typing for `inert`; an empty string renders the boolean attribute. */}
      <div className="dc-menu__panel" role="menu" onKeyDown={onPanelKey} {...(open ? {} : { inert: '' as unknown as undefined })}>
        <div className="dc-menu__list" ref={containerRef as React.RefObject<HTMLDivElement>}>
          <span className="dc-menu__plate" ref={plateRef} />
          {currentIndex >= 0 && <span className="dc-menu__cube" style={{ '--i': currentIndex } as React.CSSProperties} />}
          {items.map((item, index) => (
            <button
              key={item.id}
              type="button"
              role="menuitem"
              disabled={item.disabled}
              aria-current={item.current || undefined}
              className={cx('dc-menu__item', item.danger && 'is-danger')}
              style={{ '--i': index } as React.CSSProperties}
              onClick={() => {
                setOpen(false);
                buttonRef.current?.focus({ preventScroll: true });
                item.onSelect();
              }}
            >
              {item.icon}
              <span>{item.label}</span>
            </button>
          ))}
        </div>
      </div>
    </div>
  );
};

// --- Toasts ---

interface ToastsProps {
  items: Toast[];
  onDismiss: (id: number) => void;
}

export const Toasts = ({ items, onDismiss }: ToastsProps) =>
  createPortal(
    <div className="dc-toasts" role="status" aria-live="polite">
      {items.map((toast) => (
        <ToastRow key={toast.id} toast={toast} onDismiss={onDismiss} />
      ))}
    </div>,
    document.body,
  );

const ToastRow = ({ toast, onDismiss }: { toast: Toast; onDismiss: (id: number) => void }) => {
  const [leaving, setLeaving] = useState(false);
  const dismiss = useCallback(() => {
    setLeaving(true);
    // Remove the toast once its leave animation has played.
    window.setTimeout(() => onDismiss(toast.id), 260);
  }, [onDismiss, toast.id]);

  useEffect(() => {
    if (toast.tone === 'busy') return undefined;
    const timer = window.setTimeout(dismiss, toast.tone === 'warn' ? 6500 : 3200);
    return () => window.clearTimeout(timer);
  }, [dismiss, toast.tone, toast.text]);

  return (
    <div className={cx('dc-toast', `dc-toast--${toast.tone}`, leaving && 'is-leaving')} onClick={dismiss}>
      <span className="dc-toast__mark">
        {toast.tone === 'busy' ? (
          <BusyCube />
        ) : toast.tone === 'warn' ? (
          <IconWarning size={14} />
        ) : toast.tone === 'ok' ? (
          <IconCheck size={14} />
        ) : (
          <span className="dc-toast__dot" />
        )}
      </span>
      <span>{toast.text}</span>
    </div>
  );
};

// --- Animated heading ---

/** Heading whose lines slide up from behind a mask, staggered by line index. */
export const Lines = ({ lines, as: Heading = 'h1', className }: { lines: string[]; as?: 'h1' | 'h2'; className?: string }) => (
  <Heading className={cx('dc-lines', className)}>
    {lines.map((line, index) => (
      <span className="dc-line" key={`${index}-${line}`} style={{ '--i': index } as React.CSSProperties}>
        <span>{line}</span>
      </span>
    ))}
  </Heading>
);
