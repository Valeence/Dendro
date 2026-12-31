import React from 'react';
import { openUrl } from '@tauri-apps/plugin-opener';
import { IconArrowUpRight } from '@dendro/components/icons';
import { Segmented, TextButton, Toggle } from '@dendro/components/ui';
import { hub, type HubState, type Language } from '@dendro/lib/hub';
import { isTauri } from '@dendro/lib/native';
import { texts } from '../lib/texts';

const REPOSITORY = 'https://github.com/Valeence/Dendro';

const visit = (address: string) => {
  if (isTauri) void openUrl(address).catch((error) => console.warn(address, error));
  else window.open(address);
};

const LANGUAGES: Array<{ value: Language; label: string }> = [
  { value: 'fr', label: 'Français' },
  { value: 'en', label: 'English' },
];

export const Preferences = ({ state, version }: { state: HubState; version: string }) => {
  const t = texts[state.language].preferences;
  return (
    <>
      <header className="hub-head">
        <h1>{t.title}</h1>
      </header>
      <ul className="hub-list">
        <Row index={0} title={t.language}>
          <Segmented value={state.language} options={LANGUAGES} onChange={hub.language} label={t.language} />
        </Row>
        <Row index={1} title={t.startup} hint={t.startupHint}>
          <Toggle checked={state.startup} label={t.startup} onChange={hub.startup} />
        </Row>
        <Row index={2} title={t.closing} hint={t.closingHint} />
        <Row index={3} title={`Dendro ${version}`} hint={t.about}>
          <span className="hub-links">
            <TextButton onClick={() => visit(REPOSITORY)}>
              {t.github} <IconArrowUpRight size={12} />
            </TextButton>
            <TextButton onClick={() => visit(`${REPOSITORY}/issues/new`)}>
              {t.report} <IconArrowUpRight size={12} />
            </TextButton>
          </span>
        </Row>
      </ul>
    </>
  );
};

interface RowProps {
  index: number;
  title: string;
  hint?: string;
  /** The control, at the end of the row. */
  children?: React.ReactNode;
}

const Row = ({ index, title, hint, children }: RowProps) => (
  <li className="hub-row" style={{ '--i': index } as React.CSSProperties}>
    <div className="hub-row__head">
      <span className="hub-row__name">
        <strong>{title}</strong>
        {hint && <small>{hint}</small>}
      </span>
      {children}
    </div>
  </li>
);
