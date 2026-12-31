import React, { useCallback, useEffect, useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { listen } from '@tauri-apps/api/event';
import { IconWarning } from '@dendro/components/icons';
import { BusyCube, Dialog, HoverRow, RollingCube, Toasts, cx, useRetained } from '@dendro/components/ui';
import { hub } from '@dendro/lib/hub';
import { useController, type Controller } from './controller';
import { I18nProvider, useI18n } from './lib/i18n';
import type { MessageKey } from './lib/locales/en';
import { isTauri } from './lib/native';
import { previewView } from './lib/preview';
import type { AppView, Language } from './lib/types';
import { captureName, dataUrl } from './lib/util';
import { AnnotationEditor } from './views/AnnotationEditor';
import { CaptureView } from './views/CaptureView';
import { LibraryView, Viewer, type ViewerState } from './views/LibraryView';
import { QueueView } from './views/QueueView';
import { SettingsView, type SectionId } from './views/SettingsView';
import { Setup } from './views/Setup';
import { VideoEditor } from './views/VideoEditor';

/** Tab order. It determines the direction of the view transition. */
const VIEW_ORDER: AppView[] = ['capture', 'library', 'queue', 'settings'];

interface TitleBarProps {
  ctrl: Controller;
  view: AppView;
  onNavigate: (view: AppView) => void;
  onOpenStorage: () => void;
}

/** Capture's own bar, under Dendro's: its pages and where captures go. */
const TitleBar = ({ ctrl, view, onNavigate, onOpenStorage }: TitleBarProps) => {
  const { t } = useI18n();
  const items: Array<{ id: AppView; label: MessageKey; count?: number }> = [
    { id: 'capture', label: 'nav.capture' },
    { id: 'library', label: 'nav.library' },
    ...(ctrl.queue.length > 0 || view === 'queue'
      ? [{ id: 'queue' as const, label: 'nav.queue' as const, count: view === 'queue' ? ctrl.pending.length : ctrl.queue.length }]
      : []),
    { id: 'settings', label: 'nav.settings' },
  ];

  return (
    <header className="dc-bar" data-tauri-drag-region>
      <HoverRow className="dc-nav">
        <RollingCube current='[aria-current="page"]' />
        {items.map((item) => (
          <button key={item.id} type="button" aria-current={view === item.id ? 'page' : undefined} onClick={() => onNavigate(item.id)}>
            {t(item.label)}
            {item.count ? <span className="dc-nav__count">{item.count}</span> : null}
          </button>
        ))}
      </HoverRow>
      <div className="dc-bar__space" data-tauri-drag-region />
      <button type="button" className={cx('dc-status', !ctrl.destinationReady && 'is-warning')} onClick={onOpenStorage}>
        {ctrl.captureBusy ? <BusyCube /> : ctrl.destinationReady ? <span className="dc-status__dot" /> : <IconWarning size={12} />}
        {t(`dest.${ctrl.settings.destination}` as MessageKey)}
      </button>
    </header>
  );
};

/** Display chooser for full-screen captures and recordings started from the window. */
const DisplayPickerDialog = ({ ctrl }: { ctrl: Controller }) => {
  const { t } = useI18n();
  const { picker } = ctrl;
  const shownPicker = useRetained(picker);
  return (
    <Dialog
      open={picker !== null}
      onClose={ctrl.closePicker}
      label={t(shownPicker?.purpose === 'video' ? 'picker.title.video' : 'picker.title.image')}
      className="dc-pickerdialog"
    >
      {shownPicker?.loading ? (
        <p className="dc-picker__wait">
          <BusyCube /> {t('picker.loading')}
        </p>
      ) : shownPicker?.error ? (
        <p className="dc-picker__wait">{shownPicker.error}</p>
      ) : (
        <div className="dc-picker">
          {shownPicker?.previews.map((preview, index) => (
            <button
              key={preview.monitor.id}
              type="button"
              className="dc-picker__display"
              style={{ '--i': index } as React.CSSProperties}
              onClick={() => ctrl.pickDisplay(preview)}
            >
              <img src={dataUrl(preview.pngBase64)} alt="" draggable={false} />
              <span>
                <strong>
                  {t('picker.display', { n: index + 1 })}
                  {preview.monitor.isPrimary ? <em>{t('picker.primary')}</em> : null}
                </strong>
                <small className="dc-mono">
                  {preview.monitor.width} × {preview.monitor.height}
                </small>
              </span>
            </button>
          ))}
        </div>
      )}
    </Dialog>
  );
};

/**
 * Whether the window is on screen. The page is mounted again when it comes back, so its entrance
 * plays, and a video stops when it leaves.
 */
const usePresence = (onLeave: () => void) => {
  const [present, setPresent] = useState(!isTauri);
  const leave = useRef(onLeave);
  leave.current = onLeave;
  useEffect(() => {
    if (!isTauri) return undefined;
    const events = [
      listen('hub-leave', () => {
        leave.current();
        setPresent(false);
      }),
      // At once, so the page is there when the bar lets it in.
      listen('hub-arrive', () => flushSync(() => setPresent(true))),
    ];
    // As in `useArrivals`, never leave a visible window empty.
    const onFocus = () => window.setTimeout(() => setPresent(true), 250);
    window.addEventListener('focus', onFocus);
    return () => {
      window.removeEventListener('focus', onFocus);
      events.forEach((event) => void event.then((stop) => stop()).catch(() => undefined));
    };
  }, []);
  return present;
};

const Shell = ({ ctrl }: { ctrl: Controller }) => {
  const { t } = useI18n();
  const setup = !ctrl.settings.setupDone;
  const [view, setView] = useState<AppView>(() => (isTauri ? null : previewView()) ?? 'capture');
  // The page that opens with the window follows the direction set by Dendro's bar (null).
  const [direction, setDirection] = useState<1 | -1 | null>(null);
  // A new object for each request, so asking twice for the same section works.
  const [settingsFocus, setSettingsFocus] = useState<{ section: SectionId } | null>(null);
  const [viewer, setViewer] = useState<ViewerState | null>(null);
  const { setRecordingShortcut } = ctrl;
  const navigate = useCallback((next: AppView) => {
    setRecordingShortcut(null);
    setView((current) => {
      if (current !== next) setDirection(VIEW_ORDER.indexOf(next) > VIEW_ORDER.indexOf(current) ? 1 : -1);
      return next;
    });
    setSettingsFocus(null);
  }, [setRecordingShortcut]);

  const openStorage = useCallback(() => {
    navigate('settings');
    setSettingsFocus({ section: 'storage' });
  }, [navigate]);

  const present = usePresence(() => {
    // The one in the video editor stays mounted.
    document.querySelectorAll('video').forEach((video) => video.pause());
    setViewer(null);
    setDirection(null);
    ctrl.closePicker();
    setRecordingShortcut(null);
  });

  // Leave the queue view once everything is sent.
  useEffect(() => {
    if (view === 'queue' && ctrl.pending.length === 0) {
      const timer = window.setTimeout(() => navigate('capture'), 1600);
      return () => window.clearTimeout(timer);
    }
    return undefined;
  }, [ctrl.pending.length, navigate, view]);

  // Return to the capture view and close the viewer when a new capture arrives.
  const lastCount = useRef(ctrl.captureCount);
  useEffect(() => {
    if (ctrl.captureCount !== lastCount.current) {
      lastCount.current = ctrl.captureCount;
      if (!setup) navigate('capture');
      setViewer(null);
    }
  }, [ctrl.captureCount, navigate, setup]);

  // Ctrl+1/2/3 switch views, wherever the layout puts the digits. Ignored while a shortcut is being
  // recorded in the settings.
  useEffect(() => {
    if (setup || !present) return undefined;
    const onKey = (event: KeyboardEvent) => {
      if (!(event.ctrlKey || event.metaKey) || event.altKey || ctrl.recordingShortcut) return;
      const digit = event.code.replace(/^(Digit|Numpad)/, '');
      const target = { '1': 'capture', '2': 'library', '3': 'settings' }[digit] as AppView | undefined;
      if (target) {
        event.preventDefault();
        navigate(target);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [ctrl.recordingShortcut, navigate, present, setup]);

  const openViewer = useCallback((id: string, origin: Element | null, ids?: string[]) => {
    setViewer({ id, origin, ids: ids ?? ctrl.library.map((item) => item.id) });
  }, [ctrl.library]);

  // Full screen belongs to the viewer and the editors, and ends with them.
  const { editing, editingVideo, setImmersive } = ctrl;
  useEffect(() => {
    if (!viewer && !editing && !editingVideo) setImmersive(false);
  }, [viewer, editing, editingVideo, setImmersive]);

  return (
    <div className={cx('dc-app', setup && 'is-setup')}>
      {present && setup && <Setup ctrl={ctrl} />}
      {present && !setup && (
        <>
          <TitleBar ctrl={ctrl} view={view} onNavigate={navigate} onOpenStorage={openStorage} />
          {/* The page is out of reach while an editor covers it. React 18 has no typing for `inert`. */}
          <main className="dc-main" {...(editing || editingVideo ? { inert: '' as unknown as undefined } : {})}>
            <div key={view} className="dc-view" style={direction ? ({ '--dir': direction } as React.CSSProperties) : undefined}>
              {view === 'capture' && <CaptureView ctrl={ctrl} onOpenViewer={openViewer} onOpenSettings={openStorage} />}
              {view === 'library' && <LibraryView ctrl={ctrl} onOpenViewer={openViewer} />}
              {view === 'queue' && <QueueView ctrl={ctrl} />}
              {view === 'settings' && <SettingsView ctrl={ctrl} focus={settingsFocus} />}
            </div>
          </main>
        </>
      )}

      <Viewer
        ctrl={ctrl}
        state={viewer}
        onNavigate={(id) => setViewer((current) => (current ? { ...current, id, origin: null } : current))}
        onClose={() => setViewer(null)}
      />

      <DisplayPickerDialog ctrl={ctrl} />

      {/* The editors stay while the window is away: they hold work that is not saved yet. */}
      {ctrl.editingVideo && (
        <VideoEditor key={ctrl.editingVideo.id} ctrl={ctrl} item={ctrl.editingVideo} onClose={ctrl.closeVideoEditor} />
      )}

      {ctrl.editing && (
        <AnnotationEditor
          imageBase64={ctrl.editing.imageBase64}
          title={captureName(ctrl.editing.item, t('action.edit'))}
          replaceDefault
          undoShortcut={ctrl.settings.undoShortcut}
          redoShortcut={ctrl.settings.redoShortcut}
          fullscreen={ctrl.immersive}
          onFullscreen={() => ctrl.setImmersive(!ctrl.immersive)}
          onClose={ctrl.closeEditor}
          onSave={ctrl.saveEdited}
        />
      )}

      {present && <Toasts items={ctrl.toasts} onDismiss={ctrl.dismissToast} />}
    </div>
  );
};

export const CaptureModule = ({ language }: { language: Language }) => {
  const ctrl = useController(language);
  const busy = Boolean(
    ctrl.captureBusy || ctrl.transferring || ctrl.importing || ctrl.busy || ctrl.editing || ctrl.editingVideo || ctrl.picker || ctrl.immersive,
  );
  useEffect(() => hub.busy(busy), [busy]);
  return (
    <I18nProvider language={language}>
      <Shell ctrl={ctrl} />
    </I18nProvider>
  );
};
