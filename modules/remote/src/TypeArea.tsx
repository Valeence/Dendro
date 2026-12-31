import React, { useEffect, useRef } from 'react';

interface TypeAreaProps {
  label: string;
  className?: string;
  style?: React.CSSProperties;
  /** What was typed, once it is final: a dead key or a word being composed waits. */
  onText: (text: string) => void;
}

/** An invisible field that has the keyboard, so that Windows writes the letters as it does elsewhere. */
export const TypeArea = React.forwardRef<HTMLTextAreaElement, TypeAreaProps>(
  ({ label, className, style, onText }, forwarded) => {
    const field = useRef<HTMLTextAreaElement | null>(null);
    const tell = useRef(onText);
    tell.current = onText;

    useEffect(() => {
      const area = field.current;
      if (!area) return undefined;
      let composing = false;
      const take = () => {
        if (composing || !area.value) return;
        const text = area.value;
        area.value = '';
        tell.current(text);
      };
      const start = () => {
        composing = true;
        area.dataset.composing = '';
      };
      const end = () => {
        composing = false;
        delete area.dataset.composing;
        take();
      };
      area.addEventListener('input', take);
      area.addEventListener('compositionstart', start);
      area.addEventListener('compositionend', end);
      return () => {
        area.removeEventListener('input', take);
        area.removeEventListener('compositionstart', start);
        area.removeEventListener('compositionend', end);
      };
    }, []);

    return (
      <textarea
        ref={(node) => {
          field.current = node;
          if (typeof forwarded === 'function') forwarded(node);
          else if (forwarded) forwarded.current = node;
        }}
        className={className}
        style={style}
        aria-label={label}
        rows={1}
        autoComplete="off"
        autoCorrect="off"
        autoCapitalize="off"
        spellCheck={false}
      />
    );
  },
);
TypeArea.displayName = 'TypeArea';
