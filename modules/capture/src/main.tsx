import { useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { Bar } from '@dendro/components/Bar';
import { ErrorBoundary } from '@dendro/components/ErrorBoundary';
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

createRoot(document.getElementById('root')!).render(
  <ErrorBoundary
    name={{ fr: 'Capture', en: 'Capture' }}
    note={{ fr: 'Tes captures sont intactes.', en: 'Your captures are safe.' }}
    // Dendro shows the window only once the page says it is ready.
    onError={() => !controls && hub.ready()}
  >
    {controls ? <RecordingControls /> : <Page />}
  </ErrorBoundary>,
);
