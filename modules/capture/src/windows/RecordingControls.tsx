// Control bar shown in its own always-on-top window while a recording runs. Content protection
// keeps the bar out of the recorded video.
import { useEffect, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { IconClose, IconMute, IconPause, IconPlay, IconStop, IconVolume } from '@dendro/components/icons';
import { cx } from '@dendro/components/ui';
import { translate } from '../lib/i18n';
import type { MessageKey } from '../lib/locales/en';
import { invoke, isTauri } from '../lib/native';
import type { Language, VideoRecordingProblem } from '../lib/types';
import { clamp, durationLabel } from '../lib/util';

export const RecordingControls = () => {
  // This window runs without the controller or the i18n provider, so the recording parameters and
  // the language arrive in the URL query.
  const params = new URLSearchParams(window.location.search);
  const id = params.get('recordingId') || '';
  const mode = params.get('mode') === 'fullscreen' ? 'fullscreen' : 'area';
  const durationMs = clamp(Number(params.get('durationMs')) || 10_000, 1_000, 120_000);
  const hasAudio = params.get('hasAudio') === '1';
  const language: Language = params.get('lang') === 'en' ? 'en' : 'fr';
  const t = (key: MessageKey, vars?: Record<string, string | number>) => translate(language, key, vars);
  const [paused, setPaused] = useState(false);
  const [muted, setMuted] = useState(!hasAudio);
  const mutedRef = useRef(muted);
  const [stopping, setStopping] = useState(false);
  // The recording is already running when this window opens.
  const [elapsedMs, setElapsedMs] = useState(() => clamp(Date.now() - Number(params.get('startedAt')), 0, durationMs));

  useEffect(() => {
    document.documentElement.classList.add('dc-recbar-page');
    document.documentElement.lang = language;
    if (!isTauri) return undefined;
    const win = getCurrentWindow();
    void win.setAlwaysOnTop(true).catch(() => undefined);
    void win.setContentProtected(true).catch(() => undefined);
    const close = (event: { payload: VideoRecordingProblem | { id: string } }) => {
      if (event.payload.id === id) void win.close().catch(() => undefined);
    };
    const subscriptions = [
      listen<{ id: string }>('video-recording-finished', close),
      listen<VideoRecordingProblem>('video-recording-cancelled', close),
      listen<VideoRecordingProblem>('video-recording-error', close),
    ];
    // The recording may have ended before this window could hear of it. Every command then fails; this one
    // repeats the current state, so it changes nothing while the recording runs.
    let live = true;
    void Promise.all(subscriptions)
      .then(() => {
        if (live) return invoke('set_video_recording_audio_muted', { id, muted: mutedRef.current }).catch(() => win.close());
      })
      .catch(() => undefined);
    return () => {
      live = false;
      subscriptions.forEach((subscription) => void subscription.then((unlisten) => unlisten()).catch(() => undefined));
    };
  }, [id, language]);

  // Elapsed time is tracked locally for the label and progress bar; it stops while paused, and once
  // the file is being finished.
  useEffect(() => {
    if (paused || stopping) return undefined;
    const timer = window.setInterval(() => setElapsedMs((current) => Math.min(durationMs, current + 250)), 250);
    return () => window.clearInterval(timer);
  }, [durationMs, paused, stopping]);

  const togglePause = () => {
    const next = !paused;
    setPaused(next);
    void invoke('set_video_recording_paused', { id, paused: next }).catch(() => setPaused(!next));
  };
  const toggleMute = () => {
    if (!hasAudio) return;
    const show = (value: boolean) => {
      mutedRef.current = value;
      setMuted(value);
    };
    show(!muted);
    void invoke('set_video_recording_audio_muted', { id, muted: !muted }).catch(() => show(muted));
  };
  const stop = () => {
    setStopping(true);
    void invoke('stop_video_recording', { id }).catch(() => setStopping(false));
  };
  const cancel = async () => {
    await invoke('cancel_video_recording', { id }).catch(() => undefined);
    await getCurrentWindow().close().catch(() => undefined);
  };

  const progress = Math.min(100, (elapsedMs / durationMs) * 100);
  // Whole seconds, so the time spent and the time left always add up to the maximum.
  const shownMs = Math.floor(elapsedMs / 1000) * 1000;
  return (
    <div className={cx('dc-recbar', (paused || stopping) && 'is-paused')} data-tauri-drag-region>
      <span className="dc-recbar__dot" />
      <span className="dc-recbar__copy" data-tauri-drag-region>
        <strong data-tauri-drag-region>{t(paused ? 'rec.paused' : mode === 'fullscreen' ? 'rec.screen' : 'rec.area')}</strong>
        <small className="dc-mono" data-tauri-drag-region>
          {durationLabel(shownMs)} / {durationLabel(durationMs)} · {t('rec.left', { time: durationLabel(durationMs - shownMs) })}
        </small>
      </span>
      <button type="button" onClick={toggleMute} disabled={!hasAudio || stopping} title={t(!hasAudio ? 'rec.noAudio' : muted ? 'rec.unmute' : 'rec.mute')}>
        {hasAudio && !muted ? <IconVolume size={14} /> : <IconMute size={14} />}
      </button>
      <button type="button" onClick={togglePause} disabled={stopping} title={t(paused ? 'rec.resume' : 'rec.pause')}>
        {paused ? <IconPlay size={14} /> : <IconPause size={14} />}
      </button>
      <button type="button" className="is-stop" onClick={stop} disabled={stopping} title={t('rec.stop')}>
        <IconStop size={14} />
      </button>
      <button type="button" onClick={() => void cancel()} disabled={stopping} title={t('rec.cancel')}>
        <IconClose size={14} />
      </button>
      <span className="dc-recbar__progress" style={{ transform: `scaleX(${progress / 100})` }} />
    </div>
  );
};
