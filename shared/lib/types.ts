export type ToastTone = 'info' | 'ok' | 'warn' | 'busy';

export interface Toast {
  id: number;
  tone: ToastTone;
  text: string;
}
