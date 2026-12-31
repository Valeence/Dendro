import React, { useCallback, useEffect, useRef, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { hub, useHub, usePresence, type Language } from '../lib/hub';
import type { Toast, ToastTone } from '../lib/types';
import { Bar } from './Bar';
import { ErrorBoundary } from './ErrorBoundary';
import '../styles/tokens.css';
import '../styles/ui.css';
import '../styles/shell.css';
import '../styles/bar.css';
import '../styles/module.css';

export interface PageProps {
  language: Language;
  /**
   * Whether the window is on screen. The page stays mounted when it leaves, so nothing is lost; it
   * mounts its view again when it comes back, which plays the entrance.
   */
  present: boolean;
}

interface ModuleOptions {
  id: string;
  title: { fr: string; en: string };
  Page: React.ComponentType<PageProps>;
}

const Shell = ({ id, Page }: ModuleOptions) => {
  const state = useHub();
  const present = usePresence();
  const started = state !== null;
  useEffect(() => {
    if (started) void document.fonts.ready.then(hub.ready);
  }, [started]);
  return (
    <div className="da-window">
      <Bar state={state} current={id} />
      <div className="da-body">{state && <Page language={state.language} present={present} />}</div>
    </div>
  );
};

/** Draws the window of a module: Dendro's bar, and the page of the module under it. */
export const mountModule = (options: ModuleOptions) => {
  createRoot(document.getElementById('root')!).render(
    // Dendro shows the window only once the page says it is ready.
    <ErrorBoundary name={options.title} onError={hub.ready}>
      <Shell {...options} />
    </ErrorBoundary>,
  );
};

/** The messages at the bottom of the window. Show them with `Toasts`, only while the page is there. */
export const useToasts = () => {
  const [toasts, setToasts] = useState<Toast[]>([]);
  const last = useRef(0);
  const notify = useCallback((tone: ToastTone, text: string) => {
    const id = ++last.current;
    // The same message said again replaces the previous one.
    setToasts((current) => [...current.filter((toast) => toast.text !== text), { id, tone, text }].slice(-3));
  }, []);
  const dismiss = useCallback((id: number) => setToasts((current) => current.filter((toast) => toast.id !== id)), []);
  return { toasts, notify, dismiss };
};
