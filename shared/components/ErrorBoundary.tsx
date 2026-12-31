import React from 'react';

interface ErrorBoundaryProps {
  /** What could not be displayed, such as `Dendro` or the title of a module. */
  name: { fr: string; en: string };
  /** Added at the end of the advice. */
  note?: { fr: string; en: string };
  onError?: () => void;
  children: React.ReactNode;
}

/** Shows a plain message instead of an empty window when the page cannot be drawn. */
export class ErrorBoundary extends React.Component<ErrorBoundaryProps, { error: Error | null }> {
  state: { error: Error | null } = { error: null };

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  componentDidCatch() {
    this.props.onError?.();
  }

  render() {
    const { error } = this.state;
    if (!error) return this.props.children;
    const { name, note } = this.props;
    const fr = document.documentElement.lang !== 'en';
    return (
      <div className="dc-booterror">
        <div>
          <h1>{fr ? `${name.fr} n’a pas pu s’afficher` : `${name.en} could not be displayed`}</h1>
          <p>
            {fr
              ? 'Quitte Dendro depuis son icône près de l’horloge, puis ouvre-le à nouveau.'
              : 'Quit Dendro from its icon next to the clock, then open it again.'}
            {note && ` ${fr ? note.fr : note.en}`}
          </p>
          <small>{error.message}</small>
        </div>
      </div>
    );
  }
}
