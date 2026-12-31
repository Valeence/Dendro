import { useState } from 'react';
import { Segmented } from '@dendro/components/ui';
import type { Bank, Memory, MouseReading, MouseTune, Problem } from '../lib/devices';
import { useDraft } from '../lib/draft';
import { linkOf, ratesOf } from '../lib/tune';
import { ClickFeel } from './ClickFeel';
import { MemoryPanel } from './MemoryPanel';
import { Blocked, Foot, Head, type Tools } from './Page';
import { Sensitivity } from './Sensitivity';
import { Battery, Row } from './parts';

interface MousePageProps extends Tools {
  reading: MouseReading;
  memory: Memory | Problem | null;
  letters: number[];
  undo: boolean;
  onApply: (wanted: MouseTune) => void;
  onUndo: () => void;
  onMemory: () => void;
  onActivate: (place: number) => void;
  onProgram: (bank: Bank) => Promise<boolean>;
}

export const MousePage = (props: MousePageProps) => {
  const { t, reading, working, blocked, hold } = props;
  const [section, setSection] = useState<keyof typeof t.mouse>('pointer');
  const draft = useDraft(reading.tune, hold);
  const tune = draft.value;
  const change = (patch: Partial<MouseTune>) => draft.set({ ...tune, ...patch });
  const link = linkOf(reading);

  return (
    <section className="dm-main">
      <Head
        t={t}
        kind="mouse"
        detail={
          <>
            {reading.wireless ? t.wireless : t.wired}
            {reading.battery !== null && <Battery percent={reading.battery} t={t} />}
          </>
        }
        section={section}
        sections={t.mouse}
        onSection={setSection}
      />
      <Blocked t={t} why={blocked} />
      {section === 'memory' ? (
        <MemoryPanel {...props} />
      ) : (
        <>
          <div className="dm-scroll dv-scroll" key={section}>
            <fieldset className="dv-fields" disabled={blocked !== null || working !== null}>
              {section === 'pointer' ? (
                <>
                  <Sensitivity t={t} sensor={tune.sensor} grid={reading.dpi} onChange={(sensor) => change({ sensor })} />
                  <Row title={t.rate} hint={t.rateHint}>
                    <Segmented
                      label={t.rate}
                      value={String(tune.rate[link])}
                      options={ratesOf(reading, link).map((hz) => ({ value: String(hz), label: hz }))}
                      onChange={(hz) => {
                        const rate: MouseTune['rate'] = [...tune.rate];
                        rate[link] = Number(hz);
                        change({ rate });
                      }}
                    />
                  </Row>
                  <Row title={t.surface} hint={t.surfaceHint}>
                    <Segmented
                      label={t.surface}
                      value={String(tune.surface)}
                      options={t.surfaces.map((label, index) => ({ value: String(index), label }))}
                      onChange={(surface) => change({ surface: Number(surface) })}
                    />
                  </Row>
                </>
              ) : (
                <ClickFeel t={t} clicks={tune.clicks} onChange={(clicks) => change({ clicks })} />
              )}
            </fieldset>
          </div>
          <Foot
            {...props}
            changed={draft.changed}
            note={reading.onboard ? t.onboard(reading.profile) : t.live}
            onApply={() => props.onApply(tune)}
            onCancel={draft.reset}
          />
        </>
      )}
    </section>
  );
};
