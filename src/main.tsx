import React from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './App';
import '@dendro/styles/tokens.css';
import '@dendro/styles/ui.css';
import '@dendro/styles/shell.css';
import '@dendro/styles/bar.css';
import './styles/hub.css';

/** Shows a plain message instead of an empty window when the page cannot be drawn. */
class ErrorBoundary extends React.Component<{ children: React.ReactNode }, { error: Error | null }> {
  state: { error: Error | null } = { error: null };

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  render() {
    const { error } = this.state;
    if (!error) return this.props.children;
    const fr = document.documentElement.lang !== 'en';
    return (
      <div className="dc-booterror">
        <div>
          <h1>{fr ? 'Dendro n’a pas pu s’afficher' : 'Dendro could not be displayed'}</h1>
          <p>
            {fr
              ? 'Quitte Dendro depuis son icône près de l’horloge, puis ouvre-le à nouveau.'
              : 'Quit Dendro from its icon next to the clock, then open it again.'}
          </p>
          <small>{error.message}</small>
        </div>
      </div>
    );
  }
}

createRoot(document.getElementById('root')!).render(
  <ErrorBoundary>
    <App />
  </ErrorBoundary>,
);
