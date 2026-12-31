import { useState } from 'react';
import { Button, Dialog, Field, useRetained } from '@dendro/components/ui';
import type { Language } from '@dendro/lib/hub';
import { bytes, lasting, memory, percent } from './lib/format';
import type { Metrics, Power } from './lib/remote';
import type { Problem, Texts } from './lib/texts';

interface OverviewProps {
  t: Texts;
  language: Language;
  metrics: Metrics | null;
  /** The last readings of the processor. */
  cpu: number[];
  onPower: (action: Power, password: string) => Promise<void>;
  say: (problem: unknown) => void;
}

export const Overview = ({ t, language, metrics, cpu, onPower, say }: OverviewProps) => {
  const [asking, setAsking] = useState<Exclude<Power, 'sleep'> | null>(null);
  const [busy, setBusy] = useState(false);
  const words = t.overview;

  const sleep = async () => {
    setBusy(true);
    await onPower('sleep', '').catch(say);
    setBusy(false);
  };
  const about = metrics && [metrics.os, metrics.chip, metrics.uptime !== null && words.since(lasting(metrics.uptime, language))];
  return (
    <>
      <div className="dm-scroll dr-overview">
        <p className="dr-about">{about && about.filter(Boolean).join(' · ')}</p>
        <section className="dr-cpu">
          <div>
            <h2>{words.cpu}</h2>
            <small>{metrics?.cores ? words.cores(metrics.cores) : ''}</small>
          </div>
          <strong>{metrics && (metrics.cpu === null ? '–' : percent(metrics.cpu, language))}</strong>
          <Curve values={cpu} label={words.history} />
        </section>
        <div className="dr-measures">
          <Measure
            title={words.memory}
            share={metrics?.used != null && metrics.ram ? metrics.used / metrics.ram : null}
            value={metrics?.used != null ? memory(metrics.used, language) : null}
            detail={metrics?.ram ? words.of(memory(metrics.ram, language)) : ''}
            ready={metrics !== null}
            unread={words.unread}
          />
          <Measure
            title={words.disk}
            share={metrics?.free != null && metrics.disk ? 1 - metrics.free / metrics.disk : null}
            value={metrics?.free != null ? words.free(bytes(metrics.free, language)) : null}
            detail={metrics?.disk ? words.of(bytes(metrics.disk, language)) : ''}
            ready={metrics !== null}
            unread={words.unread}
          />
          {/* A Mac mini has none. */}
          {metrics?.battery && (
            <Measure
              title={words.battery}
              share={metrics.battery.level / 100}
              value={percent(metrics.battery.level, language)}
              detail={metrics.battery.charging ? words.charging : words.onBattery}
              ready
              unread={words.unread}
            />
          )}
        </div>
      </div>
      <footer className="dm-foot">
        <Button busy={busy} onClick={sleep}>
          {t.power.sleep}
        </Button>
        <Button onClick={() => setAsking('restart')}>{t.power.restart}</Button>
        <Button onClick={() => setAsking('stop')}>{t.power.stop}</Button>
      </footer>
      <PowerDialog t={t} action={asking} onClose={() => setAsking(null)} onPower={onPower} />
    </>
  );
};

interface MeasureProps {
  title: string;
  /** From 0 to 1. */
  share: number | null;
  value: string | null;
  detail: string;
  ready: boolean;
  unread: string;
}
const Measure = ({ title, share, value, detail, ready, unread }: MeasureProps) => (
  <section className="dr-measure">
    <h2>{title}</h2>
    <p>
      <strong>{value ?? (ready ? unread : '')}</strong> {value && detail}
    </p>
    <span className="dr-bar" aria-hidden="true">
      <span style={{ transform: `scaleX(${Math.min(1, Math.max(0, share ?? 0))})` }} />
    </span>
  </section>
);

/** Always the whole width, however few readings there are yet. */
const Curve = ({ values, label }: { values: number[]; label: string }) => {
  const points = values.map((value, index) => `${(index / (values.length - 1)) * 100},${100 - value}`);
  return (
    <svg className="dr-curve" viewBox="0 0 100 100" preserveAspectRatio="none" role="img" aria-label={label}>
      {values.length > 1 && (
        <>
          <path className="dr-curve__fill" d={`M0,100 L${points.join(' L')} L100,100 Z`} />
          <polyline points={points.join(' ')} />
        </>
      )}
    </svg>
  );
};

interface PowerDialogProps {
  t: Texts;
  action: 'restart' | 'stop' | null;
  onClose: () => void;
  onPower: OverviewProps['onPower'];
}
const PowerDialog = ({ t, action, onClose, onPower }: PowerDialogProps) => {
  const shown = useRetained(action);
  const [password, setPassword] = useState('');
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const close = () => {
    setPassword('');
    setProblem(null);
    onClose();
  };
  const go = async (event: React.FormEvent) => {
    event.preventDefault();
    if (!action || busy || !password) return;
    setBusy(true);
    setProblem(null);
    try {
      await onPower(action, password);
      close();
    } catch (code) {
      setProblem(t.problems[code as Problem] ?? t.problems.power);
    } finally {
      setPassword('');
      setBusy(false);
    }
  };
  return (
    <Dialog open={action !== null} onClose={close} locked={busy} label={t.power.label}>
      <form className="dr-ask" onSubmit={go}>
        <h2>{shown === 'stop' ? t.power.stopTitle : t.power.restartTitle}</h2>
        <p>
          {t.power.warning} {shown === 'stop' ? t.power.stopNote : t.power.vault}
        </p>
        <Field
          label={t.power.password}
          type="password"
          autoComplete="off"
          maxLength={256}
          value={password}
          onChange={(event) => setPassword(event.target.value)}
        />
        {problem && (
          <p className="dr-problem" role="alert">
            {problem}
          </p>
        )}
        <div className="dr-ask__foot">
          <Button disabled={busy} onClick={close}>
            {t.cancel}
          </Button>
          <Button type="submit" variant="primary" busy={busy} disabled={!password}>
            {shown === 'stop' ? t.power.stop : t.power.restart}
          </Button>
        </div>
      </form>
    </Dialog>
  );
};
