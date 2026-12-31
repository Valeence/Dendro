// What a terminal expects for each key. The letters come from the text field instead, with the
// accents and the layout of the PC.

export interface Press {
  key: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
  /** The right Alt of many European keyboards, which Windows also announces as Ctrl+Alt. */
  altGraph: boolean;
}

const ESC = '\x1b';
const arrows: Record<string, string> = {
  ArrowUp: 'A', ArrowDown: 'B', ArrowRight: 'C', ArrowLeft: 'D', End: 'F', Home: 'H',
};
const numbered: Record<string, number> = {
  Insert: 2, Delete: 3, PageUp: 5, PageDown: 6,
  F5: 15, F6: 17, F7: 18, F8: 19, F9: 20, F10: 21, F11: 23, F12: 24,
};
const functions: Record<string, string> = { F1: 'P', F2: 'Q', F3: 'R', F4: 'S' };

/** The bytes of a key, or null when it is a letter or means nothing here. */
export const encode = (press: Press, appCursor: boolean): string | null => {
  const { key, ctrlKey, altKey, shiftKey, metaKey } = press;
  if (metaKey) return null;
  const held = 1 + Number(shiftKey) + 2 * Number(altKey) + 4 * Number(ctrlKey);
  const letter = arrows[key];
  if (letter) return held > 1 ? `${ESC}[1;${held}${letter}` : `${ESC}${appCursor ? 'O' : '['}${letter}`;
  if (numbered[key]) return `${ESC}[${numbered[key]}${held > 1 ? `;${held}` : ''}~`;
  if (functions[key]) return held > 1 ? `${ESC}[1;${held}${functions[key]}` : `${ESC}O${functions[key]}`;
  const before = altKey ? ESC : '';
  if (key === 'Enter') return `${before}\r`;
  if (key === 'Escape') return ESC;
  if (key === 'Tab') return shiftKey ? `${ESC}[Z` : '\t';
  // With Ctrl, the whole word.
  if (key === 'Backspace') return ctrlKey ? '\x17' : `${before}\x7f`;
  if (press.altGraph || [...key].length !== 1) return null;
  if (ctrlKey && !altKey) {
    if (key === ' ') return '\0';
    const code = key.toUpperCase().charCodeAt(0);
    return code >= 64 && code < 96 ? String.fromCharCode(code & 31) : null;
  }
  return altKey && !ctrlKey ? `${ESC}${key}` : null;
};

/** Text to paste, without anything that could act on the terminal. */
export const pasted = (text: string, bracketed: boolean): string => {
  const clean = text
    .replace(/\r\n?|\n/g, '\r')
    // eslint-disable-next-line no-control-regex
    .replace(/[\x00-\x08\x0b\x0c\x0e-\x1f\x7f-\x9f]/g, '');
  return bracketed ? `${ESC}[200~${clean}${ESC}[201~` : clean;
};
