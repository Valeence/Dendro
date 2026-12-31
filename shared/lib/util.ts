/** Extracts a readable message from an Error, a string, or any object with a `message` field. */
export const errorMessage = (error: unknown, fallback = ''): string => {
  if (error instanceof Error && error.message.trim()) return error.message.trim();
  if (typeof error === 'string' && error.trim()) return error.trim();
  if (error && typeof error === 'object' && 'message' in error) {
    const message = String((error as { message?: unknown }).message || '').trim();
    if (message) return message;
  }
  return fallback;
};

export const clamp = (value: number, min: number, max: number): number => Math.max(min, Math.min(max, value));

export const prefersReducedMotion = (): boolean =>
  typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
