import React, { useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { Bar } from '@dendro/components/Bar';
import { hub, useHub } from '@dendro/lib/hub';
import { CaptureModule } from './App';
import { RecordingControls } from './windows/RecordingControls';
import '@dendro/styles/tokens.css';
import '@dendro/styles/ui.css';
import '@dendro/styles/shell.css';
import '@dendro/styles/bar.css';
import './styles/app.css';
import './styles/views.css';
import './styles/setup.css';
import './styles/editor.css';
import './styles/video-editor.css';

// The controls shown during a recording are a window of their own, opened by the controller.
const controls = new URLSearchParams(window.location.search).get('recordingControls') === '1';

const Page = () => {
  const state = useHub();
  const started = state !== null;
  useEffect(() => {
    if (started) void document.fonts.ready.then(hub.ready);
  }, [started]);
  return (
    <div className="da-window">
      <Bar state={state} current="capture" />
      <div className="da-body">{state && <CaptureModule language={state.language} />}</div>
    </div>
  );
};

/** Shows a plain message instead of an empty window when the page cannot be drawn. */
class ErrorBoundary extends React.Component<{ children: React.ReactNode }, { error: Error | null }> {
  state: { error: Error | null } = { error: null };

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  componentDidCatch() {
    // Dendro shows the window only once the page says it is ready.
    if (!controls) hub.ready();
  }

  render() {
    const { error } = this.state;
    if (!error) return this.props.children;
    const fr = document.documentElement.lang !== 'en';
    return (
      <div className="dc-booterror">
        <div>
          <h1>{fr ? 'Capture n’a pas pu s’afficher' : 'Capture could not be displayed'}</h1>
          <p>
            {fr
              ? 'Quitte Dendro depuis son icône près de l’horloge, puis ouvre-le à nouveau. Tes captures sont intactes.'
              : 'Quit Dendro from its icon next to the clock, then open it again. Your captures are safe.'}
          </p>
          <small>{error.message}</small>
        </div>
      </div>
    );
  }
}

createRoot(document.getElementById('root')!).render(
  <ErrorBoundary>{controls ? <RecordingControls /> : <Page />}</ErrorBoundary>,
);
