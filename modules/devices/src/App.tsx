import { useCallback, useEffect, useRef, useState } from 'react';
import { useToasts, type PageProps } from '@dendro/components/ModulePage';
import { BusyCube, Button, Toasts } from '@dendro/components/ui';
import { hub } from '@dendro/lib/hub';
import { HeadsetPage, type HeadsetValues } from './components/HeadsetPage';
import { MousePage } from './components/MousePage';
import { Nothing } from './components/Nothing';
import type { Tools, Work } from './components/Page';
import { ProfilePage } from './components/ProfilePage';
import { Side, type Choice } from './components/Side';
import {
  desk,
  type Devices,
  type Memory,
  type MouseReading,
  type MouseTune,
  type Problem,
  type Profile,
  type Setup,
} from './lib/devices';
import { texts } from './lib/texts';
import { freeName, same, wantedHeadset, wantedMouse } from './lib/tune';

/** How often the devices are read again: sooner while waiting for one to be plugged in. */
const WAITING = 4000;
const FOUND = 12000;

/** The settings from before the last change, for each device. */
interface Before {
  mouse?: MouseTune;
  headset?: HeadsetValues;
}

export const App = ({ language, present }: PageProps) => {
  const t = texts[language];
  const [setup, setSetup] = useState<Setup | null>(null);
  const [devices, setDevices] = useState<Devices | null>(null);
  /** Why the devices could not be listed at all. */
  const [failure, setFailure] = useState<Problem | null>(null);
  const [memory, setMemory] = useState<Memory | Problem | null>(null);
  const [choice, setChoice] = useState<Choice>({ device: 'mouse' });
  const [before, setBefore] = useState<Before>({});
  const [working, setWorking] = useState<Work | null>(null);
  const { toasts, notify, dismiss } = useToasts();

  const say = (problem: unknown) => notify('warn', t.problems[problem as Problem] ?? t.problems.unexpected);

  // --- Readings ---

  /** Settings being changed or written: a reading must not replace what the page shows. */
  const held = useRef(false);
  const writing = useRef(false);
  const hold = useCallback((on: boolean) => {
    held.current = on;
  }, []);
  /** The mouse was there earlier: when it sleeps, it keeps its place. */
  const known = useRef(false);

  const show = useCallback((found: Devices) => {
    if (found.mouse.reading) known.current = true;
    else setMemory(null);
    setDevices(found);
    setFailure(null);
  }, []);
  const refresh = useCallback(async () => {
    try {
      show(await desk.read());
    } catch (problem) {
      setFailure(problem as Problem);
    }
  }, [show]);

  useEffect(() => {
    if (!present) return undefined;
    let live = true;
    let timer = 0;
    void desk.setup().then((found) => live && setSetup(found));
    const turn = async () => {
      let next = WAITING;
      if (!held.current && !writing.current) {
        const found = await desk.read().catch((problem: Problem) => problem);
        // What was read before a change says nothing of the device any more.
        if (live && !held.current && !writing.current) {
          if (typeof found === 'string') setFailure(found);
          else show(found);
        }
        if (typeof found !== 'string' && (found.mouse.reading || found.headset.reading)) next = FOUND;
      }
      if (live) timer = window.setTimeout(turn, next);
    };
    void turn();
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
  }, [present, show]);

  const readMemory = useCallback(() => {
    setMemory(null);
    void desk.memory().then(setMemory, (problem: Problem) => setMemory(problem));
  }, []);

  // --- Writes ---

  /** Runs a change of the devices. After a failure they are read again, to show what they hold. */
  const run = async (kind: Work, action: () => Promise<void>, done: string) => {
    if (writing.current) return false;
    writing.current = true;
    setWorking(kind);
    hub.busy(true);
    try {
      await action();
      notify('ok', done);
      return true;
    } catch (problem) {
      say(problem);
      if (problem === 'changed') setMemory(null);
      await refresh();
      return false;
    } finally {
      writing.current = false;
      setWorking(null);
      hub.busy(false);
    }
  };
  const showMouse = (reading: MouseReading) =>
    setDevices((now) => now && { ...now, mouse: { reading, problem: null } });

  const setMouse = async (reading: MouseReading, tune: MouseTune) => {
    const wanted = wantedMouse(reading, tune);
    showMouse(await desk.mouse(reading, wanted));
    setBefore((all) => ({ ...all, mouse: reading.tune }));
  };
  const setHeadset = async ({ headset, levels }: Devices, wanted: HeadsetValues) => {
    if (!headset.reading) return;
    const old = { tune: headset.reading.tune, levels };
    if (!same(old.tune, wanted.tune)) {
      const reading = await desk.headset(old.tune, wanted.tune);
      setDevices((now) => now && { ...now, headset: { reading, problem: null } });
      setBefore((all) => ({ ...all, headset: old }));
    }
    if (!same(old.levels, wanted.levels)) {
      const next = await desk.levels(old.levels, wanted.levels);
      setDevices((now) => now && { ...now, levels: next });
      setBefore((all) => ({ ...all, headset: old }));
    }
  };

  // --- Profiles ---

  const keep = async (action: () => Promise<Profile[] | null>, done?: string) => {
    try {
      const profiles = await action();
      if (!profiles) return null;
      setSetup((now) => now && { ...now, profiles });
      if (done) notify('ok', done);
      return profiles;
    } catch (problem) {
      say(problem);
      return null;
    }
  };
  /** The settings in use, under a name. */
  const current = (name: string): Profile => ({
    name,
    mouse: devices?.mouse.reading?.tune ?? null,
    headset: devices?.headset.reading?.tune ?? null,
  });

  const openKeyboard = () => void desk.keyboard().catch(say);

  // What was said meanwhile waits for the page to come back.
  if (!present) return null;

  if (failure || !devices || !setup) {
    return (
      <div className="dc-view dm-page">
        <div className="dc-blank" role="status">
          {failure ? (
            <>
              <p>{t.problems[failure] ?? t.problems.inventory}</p>
              <Button size="sm" onClick={() => void refresh()}>
                {t.retry}
              </Button>
            </>
          ) : (
            <>
              <BusyCube />
              <p>{t.searching}</p>
            </>
          )}
        </div>
      </div>
    );
  }

  const { mouse, headset } = devices;
  const quiet = mouse.problem === 'otherModel' || (mouse.problem === 'asleep' && !known.current);
  const here = [
    ...(mouse.reading || (mouse.problem && !quiet) ? (['mouse'] as const) : []),
    ...(headset.reading || headset.problem ? (['headset'] as const) : []),
  ];
  const profile = 'profile' in choice ? setup.profiles.find(({ name }) => name === choice.profile) : undefined;
  if (here.length === 0 && !profile) {
    return (
      <>
        <Nothing t={t} problem={mouse.problem} ioCenter={setup.ioCenter} onKeyboard={openKeyboard} />
        <Toasts items={toasts} onDismiss={dismiss} />
      </>
    );
  }
  // The first device when the one that was chosen is gone.
  const device = 'device' in choice && here.includes(choice.device) ? choice.device : here[0];
  const tools: Tools = { t, working, blocked: devices.blocked, hold };
  const headsetNow = headset.reading && { tune: headset.reading.tune, levels: devices.levels };
  const headsetBefore = headset.reading &&
    before.headset && {
      tune: wantedHeadset(headset.reading, before.headset.tune),
      levels: before.headset.levels,
    };

  return (
    <div className="dc-view dm-page dm-split">
      <Side
        t={t}
        devices={devices}
        here={here}
        profiles={setup.profiles}
        ioCenter={setup.ioCenter}
        choice={profile ? choice : { device }}
        canSave={mouse.reading !== null || headset.reading !== null}
        onSelect={setChoice}
        onKeyboard={openKeyboard}
        onSave={async () => {
          const name = freeName(t.newProfile, setup.profiles);
          if (await keep(() => desk.save(current(name), null), t.profileSaved(name))) setChoice({ profile: name });
        }}
        onImport={async () => {
          const profiles = await keep(desk.import, undefined);
          if (!profiles) return;
          notify('ok', t.imported);
          setChoice({ profile: profiles[profiles.length - 1].name });
        }}
      />
      {profile ? (
        <ProfilePage
          key={profile.name}
          {...tools}
          profile={profile}
          here={{ mouse: mouse.reading !== null, headset: headset.reading !== null }}
          onRename={async (name) => {
            const wanted = name.trim();
            if (!(await keep(() => desk.save({ ...profile, name: wanted }, profile.name)))) return false;
            setChoice({ profile: wanted });
            return true;
          }}
          onApply={() =>
            void run(
              'profile',
              async () => {
                if (profile.mouse && mouse.reading) await setMouse(mouse.reading, profile.mouse);
                if (profile.headset && headset.reading) {
                  const tune = wantedHeadset(headset.reading, profile.headset);
                  await setHeadset(devices, { tune, levels: devices.levels });
                }
              },
              t.profileApplied(profile.name),
            )
          }
          onUpdate={() => {
            // A device that is away keeps what the profile had for it.
            const now = current(profile.name);
            const next = { ...now, mouse: now.mouse ?? profile.mouse, headset: now.headset ?? profile.headset };
            void keep(() => desk.save(next, profile.name), t.profileSaved(profile.name));
          }}
          onExport={() => void desk.export(profile.name).then((written) => written && notify('ok', t.exported), say)}
          onRemove={() => void keep(() => desk.remove(profile.name))}
        />
      ) : device === 'mouse' && mouse.reading ? (
        <MousePage
          {...tools}
          reading={mouse.reading}
          memory={memory}
          letters={setup.letters}
          undo={before.mouse !== undefined && !same(wantedMouse(mouse.reading, before.mouse), mouse.reading.tune)}
          onApply={(wanted) => void run('apply', () => setMouse(mouse.reading!, wanted), t.applied)}
          onUndo={() => void run('back', () => setMouse(mouse.reading!, before.mouse!), t.restoredNow)}
          onMemory={readMemory}
          onActivate={(place) =>
            void run(
              'use',
              async () => {
                if (memory && typeof memory !== 'string') {
                  showMouse(await desk.activate(mouse.reading!, memory.image, place));
                }
              },
              t.used(place + 1),
            )
          }
          onProgram={(bank) =>
            run(
              'write',
              async () => {
                if (!memory || typeof memory === 'string') return;
                try {
                  await desk.program(mouse.reading!, memory.image, bank);
                } finally {
                  // Whatever was said, the page shows what the mouse holds now.
                  setMemory(await desk.memory().catch((problem: Problem) => problem));
                }
                await refresh();
              },
              t.written(bank.number),
            )
          }
        />
      ) : device === 'headset' && headset.reading ? (
        <HeadsetPage
          {...tools}
          reading={headset.reading}
          levels={devices.levels}
          undo={Boolean(headsetBefore) && !same(headsetBefore, headsetNow)}
          onApply={(wanted) => void run('apply', () => setHeadset(devices, wanted), t.applied)}
          onUndo={() => void run('back', () => setHeadset(devices, headsetBefore!), t.restoredNow)}
        />
      ) : (
        <section className="dm-main">
          <div className="dc-blank">
            <h2>{t.names[device]}</h2>
            <p>{t.problems[devices[device].problem ?? 'gone']}</p>
            <Button size="sm" onClick={() => void refresh()}>
              {t.retry}
            </Button>
          </div>
        </section>
      )}
      <Toasts items={toasts} onDismiss={dismiss} />
    </div>
  );
};
