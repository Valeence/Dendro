import { createRoot } from 'react-dom/client';
import { ErrorBoundary } from '@dendro/components/ErrorBoundary';
import { App } from './App';
import '@dendro/styles/tokens.css';
import '@dendro/styles/ui.css';
import '@dendro/styles/shell.css';
import '@dendro/styles/bar.css';
import './styles/hub.css';

createRoot(document.getElementById('root')!).render(
  <ErrorBoundary name={{ fr: 'Dendro', en: 'Dendro' }}>
    <App />
  </ErrorBoundary>,
);
