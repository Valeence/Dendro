import { invoke as tauriInvoke } from '@tauri-apps/api/core';

export const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
export const invoke = <T,>(command: string, args?: Record<string, unknown>): Promise<T> =>
  isTauri ? tauriInvoke<T>(command, args) : Promise.reject(Error('Windows uniquement.'));
