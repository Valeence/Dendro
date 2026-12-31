import React from 'react';
import { IconExternal } from '@dendro/components/icons';
import { Button, cx } from '@dendro/components/ui';
import type { Part } from './lib/parts';
import { makers, type Texts } from './lib/texts';

interface PartViewProps {
  t: Texts;
  /** What kind of part it is. */
  name: string;
  icon: React.ReactNode;
  part: Part;
  onSupport: (maker: string) => void;
}

/** One part of the PC, or the parts of one kind. */
export const PartView = ({ t, name, icon, part, onSupport }: PartViewProps) => (
  <div className="dm-scroll">
    <div className="dk-view">
      <header className="dk-head">
        <span className="dk-icon dk-icon--large">{icon}</span>
        <div>
          <h2>{part.title}</h2>
          {part.title !== name && <p>{name}</p>}
        </div>
      </header>
      {part.short ? (
        part.groups.map((group, index) => (
          <div key={index} className={cx('dk-group', part.list && 'dk-group--list')}>
            {group.title && <h3>{group.title}</h3>}
            <dl>
              {group.rows.map(([label, value], row) => (
                <div key={row}>
                  <dt>{label}</dt>
                  <dd>{value}</dd>
                </div>
              ))}
            </dl>
            {group.support && (
              <Button size="sm" icon={<IconExternal size={14} />} onClick={() => onSupport(group.support!)}>
                {t.support(makers[group.support])}
              </Button>
            )}
          </div>
        ))
      ) : (
        <p className="dk-quiet">{t.unknownHint}</p>
      )}
    </div>
  </div>
);
