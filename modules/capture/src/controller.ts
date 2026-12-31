// Application state and actions in a single hook: settings, the capture library, captures and recordings,
// uploads and the retry queue, text recognition, global shortcuts and the main window. Views read state from
// the returned `Controller` and call its actions.
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { currentMonitor, cursorPosition, getCurrentWindow } from '@tauri-apps/api/window';
import { WebviewWindow } from '@tauri-apps/api/webviewWindow';
import { openUrl } from '@tauri-apps/plugin-opener';
import { register, unregisterAll } from '@tauri-apps/plugin-global-shortcut';
import { hub } from '@dendro/lib/hub';
import type { AnnotationSavePayload } from './views/AnnotationEditor';
import {
  APP_VERSION,
  CHUNK_SIZE,
  DEFAULT_AREA_SHORTCUT,
  DEFAULT_FULLSCREEN_SHORTCUT,
  DEFAULT_VIDEO_AREA_SHORTCUT,
  DEFAULT_VIDEO_FULLSCREEN_SHORTCUT,
  DEFAULT_UNDO_SHORTCUT,
  DEFAULT_REDO_SHORTCUT,
  DEVICE_KEY,
  DISCORD_MAX_UPLOAD_BYTES,
  GIF_EXPORT_MAX_DURATION_MS,
  MAX_VIDEO_DURATION_SECONDS,
  PENDING_KEY,
  SETTINGS_KEY,
  VIDEO_FRAME_RATE,
} from './lib/constants';
import { translate } from './lib/i18n';
import { apiEndpoint, hasPairedDevice, transferOptions, validChunkSize, webAddress } from './lib/endpoint';
import { byNewest, CLEARED_UPLOAD_LINKS, toCaptureMeta, toLibraryItem } from './lib/library';
import type { MessageKey } from './lib/locales/en';
import { invoke, isTauri } from './lib/native';
import { recognizeText } from './lib/ocr';
import { previewSettings } from './lib/preview';
import { problemText } from './lib/problems';
import { loadDeviceState, loadPendingQueue, loadSettings } from './lib/settings';
import type {
  CaptureFileInfo,
  CompressLevel,
  CompressResult,
  VideoEditRequest,
  CaptureMeta,
  CaptureMode,
  CaptureRegionRect,
  Destination,
  DeviceState,
  DiscordPairingUi,
  DiscordSendResult,
  DiscordStatus,
  DisplayPicker,
  GoogleDriveStatus,
  GoogleDriveUploadResult,
  Language,
  LibraryConfig,
  LibraryItem,
  LibraryRecord,
  MediaKind,
  MonitorPreview,
  NativeCapture,
  PendingUpload,
  RecordingState,
  Settings,
  ShortcutField,
  Toast,
  ToastTone,
  UploadDestination,
  VideoRecordingFinished,
  VideoRecordingProblem,
  WindowContext,
} from './lib/types';
import {
  base64ToBytes,
  captureDayFolderName,
  captureFileName,
  captureId,
  captureMonthFolder,
  captureSourceName,
  clamp,
  cleanContext,
  errorMessage,
  fileSizeLabel,
  isOwnWindowContext,
  isVideo,
  normalizedShortcut,
  onlineUrl,
  saveJson,
  sha256Hex,
  shortcutFromKeyboardEvent,
  unixSeconds,
  wait,
  withoutKey,
  withTimeout,
} from './lib/util';

/** Error message the backend returns when the user cancels a selection. It is not reported as a failure. */
const CANCELED = 'Area capture canceled';

/** The most recent capture, shown on the capture view. */
interface Latest {
  item: LibraryItem;
  /** Full PNG of a capture taken in this session, kept in memory to avoid reading it back from disk. */
  pngBase64?: string;
  /** Whether that PNG is in the clipboard. */
  copied?: boolean;
}

/** The image open in the annotation editor, with its full-resolution data. */
interface Editing {
  item: LibraryItem;
  imageBase64: string;
}

const SHORTCUT_FIELDS: ShortcutField[] = [
  'areaShortcut', 'fullscreenShortcut', 'videoAreaShortcut', 'videoFullscreenShortcut', 'undoShortcut', 'redoShortcut',
];
/**
 * Shortcuts matched by the app inside the editors instead of being registered globally. Letters are
 * recorded as printed on the key so they follow the keyboard layout.
 */
const EDITOR_SHORTCUT_FIELDS: ShortcutField[] = ['undoShortcut', 'redoShortcut'];
const SHORTCUT_LABELS: Record<ShortcutField, MessageKey> = {
  areaShortcut: 'capture.area',
  fullscreenShortcut: 'capture.screen',
  videoAreaShortcut: 'capture.recordArea',
  videoFullscreenShortcut: 'capture.recordScreen',
  undoShortcut: 'editor.undo',
  redoShortcut: 'editor.redo',
};
const SHORTCUT_DEFAULTS: Record<ShortcutField, string> = {
  areaShortcut: DEFAULT_AREA_SHORTCUT,
  fullscreenShortcut: DEFAULT_FULLSCREEN_SHORTCUT,
  videoAreaShortcut: DEFAULT_VIDEO_AREA_SHORTCUT,
  videoFullscreenShortcut: DEFAULT_VIDEO_FULLSCREEN_SHORTCUT,
  undoShortcut: DEFAULT_UNDO_SHORTCUT,
  redoShortcut: DEFAULT_REDO_SHORTCUT,
};
const DESTINATION_LABELS: Record<Destination, MessageKey> = {
  local: 'dest.local',
  googleDrive: 'dest.googleDrive',
  discord: 'dest.discord',
  dendroApi: 'dest.dendroApi',
};

/** Settings after disconnecting `service`, falling back to local storage if it was the destination. */
const withoutDestination = (settings: Settings, service: UploadDestination): Settings => ({
  ...settings,
  destination: settings.destination === service ? 'local' : settings.destination,
});

/**
 * Where an upload reads its data from: the recording file for a video, the PNG data for an image. Data
 * that was not passed in is looked up in the backend's pending store.
 */
const readUploadSource = async (
  capture: PendingUpload,
  pngBase64?: string,
): Promise<{ filePath?: string; pngBase64?: string }> => {
  if (isVideo(capture)) {
    if (capture.filePath) return { filePath: capture.filePath };
    const info = await invoke<CaptureFileInfo>('pending_capture_file_info', { id: capture.id, mediaKind: 'video' });
    return { filePath: info.filePath };
  }
  if (pngBase64) return { pngBase64 };
  return { pngBase64: await invoke<string>('read_pending_capture', { id: capture.id }) };
};

export const useController = (language: Language) => {
  const [settings, setSettings] = useState<Settings>(() => (isTauri ? loadSettings() : previewSettings(loadSettings())));
  const [device, setDevice] = useState<DeviceState | null>(() => loadDeviceState(settings.apiBaseUrl));
  const [googleDrive, setGoogleDrive] = useState<GoogleDriveStatus>({ configured: false, linked: false });
  const [discord, setDiscord] = useState<DiscordStatus>({ configured: false, paired: false });
  const [discordPairing, setDiscordPairing] = useState<DiscordPairingUi | null>(null);
  const [libraryConfig, setLibraryConfig] = useState<LibraryConfig | null>(null);
  const [library, setLibrary] = useState<LibraryItem[]>([]);
  const [libraryLoaded, setLibraryLoaded] = useState(false);
  const [pending, setPending] = useState<PendingUpload[]>(loadPendingQueue);
  const [uploading, setUploading] = useState<string[]>([]);
  const [latest, setLatest] = useState<Latest | null>(null);
  /** The capture or recording in progress ('area', 'screen-<id>', 'record-<id>', ...), or null. */
  const [busy, setBusy] = useState<string | null>(null);
  /** The service being connected. Captures go on meanwhile: the person may never answer the browser. */
  const [linking, setLinking] = useState<UploadDestination | null>(null);
  const [importing, setImporting] = useState(false);
  /** Captures being saved and exports being written, which quitting would lose. */
  const [jobs, setJobs] = useState(0);
  const [recording, setRecording] = useState<RecordingState | null>(null);
  const [picker, setPicker] = useState<DisplayPicker | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [editing, setEditing] = useState<Editing | null>(null);
  /** The recording open in the video editor. */
  const [editingVideo, setEditingVideo] = useState<LibraryItem | null>(null);
  const [immersive, setImmersive] = useState(false);
  const [recordingShortcut, setRecordingShortcut] = useState<ShortcutField | null>(null);
  /** Global shortcuts Windows refused, because another app already has them. */
  const [refusedShortcuts, setRefusedShortcuts] = useState<ShortcutField[]>([]);
  const [indexing, setIndexing] = useState<{ done: number; total: number } | null>(null);
  const [reading, setReading] = useState<string[]>([]);
  /** Progress (0 to 1) of running video compressions and video edit renders, by capture id. */
  const [compressing, setCompressing] = useState<Record<string, number>>({});
  /** Incremented on each new capture; triggers the capture flash and preview animations. */
  const [captureCount, setCaptureCount] = useState(0);

  // Refs mirror state for async callbacks that need the latest value without being recreated.
  const languageRef = useRef(language);
  const settingsRef = useRef(settings);
  const deviceRef = useRef(device);
  const googleDriveRef = useRef(googleDrive);
  const discordRef = useRef(discord);
  const libraryRef = useRef(library);
  const latestRef = useRef(latest);
  const pendingRef = useRef(pending);
  const uploadingRef = useRef<string[]>([]);
  const busyRef = useRef<string | null>(null);
  const linkingRef = useRef<UploadDestination | null>(null);
  const importingRef = useRef(false);
  const toastId = useRef(0);
  languageRef.current = language;
  settingsRef.current = settings;
  deviceRef.current = device;
  googleDriveRef.current = googleDrive;
  discordRef.current = discord;
  libraryRef.current = library;
  latestRef.current = latest;
  pendingRef.current = pending;

  const setBusyState = useCallback((value: string | null) => {
    busyRef.current = value;
    setBusy(value);
  }, []);
  const setLinkingState = useCallback((value: UploadDestination | null) => {
    linkingRef.current = value;
    setLinking(value);
  }, []);
  const setImportingState = useCallback((value: boolean) => {
    importingRef.current = value;
    setImporting(value);
  }, []);
  const setUploadingState = useCallback((change: (current: string[]) => string[]) => {
    uploadingRef.current = change(uploadingRef.current);
    setUploading(uploadingRef.current);
  }, []);
  const track = useCallback(async <T,>(job: () => Promise<T>): Promise<T> => {
    setJobs((count) => count + 1);
    try {
      return await job();
    } finally {
      setJobs((count) => count - 1);
    }
  }, []);

  // --- Messages ---
  const say = useCallback((key: MessageKey, vars?: Record<string, string | number>) =>
    translate(languageRef.current, key, vars), []);
  const problem = useCallback((error: unknown, fallback = '?') => problemText(error, languageRef.current) || fallback, []);

  /**
   * Shows a toast and returns its id. Passing a previous id as `slot` replaces that toast in place. Only the
   * four most recent toasts are kept.
   */
  const notify = useCallback((tone: ToastTone, text: string, slot?: number): number => {
    const id = slot ?? (toastId.current += 1);
    const added: Toast = { id, tone, text };
    setToasts((current) => [...current.filter((toast) => toast.id !== id), added].slice(-4));
    // Toasts only leave by themselves on screen. While the window is away, only warnings wait for it.
    if (tone === 'ok' || tone === 'info') {
      window.setTimeout(() => setToasts((current) => current.filter((toast) => toast !== added)), 10_000);
    }
    return id;
  }, []);
  const dismissToast = useCallback((id: number) => {
    setToasts((current) => current.filter((toast) => toast.id !== id));
  }, []);
  const serviceName = useCallback((destination: Destination) => say(DESTINATION_LABELS[destination]), [say]);

  // --- Persistence ---
  useEffect(() => {
    saveJson(SETTINGS_KEY, settings);
  }, [settings]);
  useEffect(() => {
    if (hasPairedDevice(device)) saveJson(DEVICE_KEY, device);
    else localStorage.removeItem(DEVICE_KEY);
  }, [device]);
  useEffect(() => {
    saveJson(PENDING_KEY, pending);
  }, [pending]);
  const updateSettings = useCallback((patch: Partial<Settings>) => {
    setSettings((current) => ({ ...current, ...patch }));
  }, []);

  useEffect(() => {
    // Surface unhandled rejections as a toast instead of failing silently. User cancellations are ignored.
    const onRejection = (event: PromiseRejectionEvent) => {
      console.warn('Unhandled rejection', event.reason);
      const reason = problem(event.reason, '');
      if (reason && reason !== CANCELED) notify('warn', say('msg.error', { reason }));
    };
    window.addEventListener('unhandledrejection', onRejection);
    return () => window.removeEventListener('unhandledrejection', onRejection);
  }, [notify, problem, say]);

  // --- Window ---
  /**
   * What became of the main window for the current capture: `hidden` by it, left on screen, or `away` before it.
   * Behind a fullscreen app, nothing moved.
   */
  const mainWindow = useRef<'away' | 'behind' | 'hidden' | 'onScreen'>('away');
  /** Whether that capture was started from this window, which then comes back in front of everything. */
  const mainWasInFront = useRef(false);
  const windowOps = useRef<Promise<void>>(Promise.resolve());

  // The window has a single size, kept by the backend. The viewer and the editors can take the whole
  // screen, then return to it.
  useEffect(() => {
    if (!isTauri || !immersive) return undefined;
    let live = true;
    let stop: (() => void) | undefined;
    const win = getCurrentWindow();
    const enter = async () => {
      await win.setFullscreen(true);
      // The video player, the tray or a new capture can also end full screen.
      const unbind = await win.onResized(() => void win.isFullscreen()
        .then((full) => {
          if (live && !full) setImmersive(false);
        })
        .catch(() => undefined));
      if (live) stop = unbind;
      else unbind();
    };
    void enter().catch(() => undefined);
    return () => {
      live = false;
      stop?.();
      void win.setFullscreen(false).catch(() => undefined);
    };
  }, [immersive]);

  // Show and hide requests are serialized, so that the last one asked is the one that stays.
  const queueWindowOp = useCallback(<T,>(op: () => Promise<T>): Promise<T> => {
    const result = windowOps.current.then(op, op);
    windowOps.current = result.then(() => undefined, () => undefined);
    return result;
  }, []);

  /** Shows the window again after a capture, or brings it `forward` because the person asked for it. */
  const showMainWindow = useCallback(async (forward = false) => {
    if (!isTauri) return;
    await queueWindowOp(async () => {
      try {
        // Same sequence as the tray menu (show, unminimize, focus), except behind a fullscreen app. The
        // fallback below repeats it from the frontend.
        await invoke('present_main_window', { forward });
      } catch {
        const win = getCurrentWindow();
        await win.show().catch(() => undefined);
        await win.unminimize().catch(() => undefined);
        await win.setFocus().catch(() => undefined);
      }
      const win = getCurrentWindow();
      await win.setDecorations(false).catch(() => undefined);
    });
  }, [queueWindowOp]);

  const hideMainWindowForCapture = useCallback(async (force = false) => {
    if (!isTauri) return;
    mainWasInFront.current = await invoke<boolean>('main_window_in_front').catch(() => false);
    mainWindow.current = 'away';
    // Dendro's window is never in a capture, whatever the setting says about this one.
    const aside = await hub.stepAside();
    await queueWindowOp(async () => {
      const win = getCurrentWindow();
      // Windows reports a minimized window as visible, but it is not in the way and must stay minimized.
      const visible = (await win.isVisible().catch(() => false)) && !(await win.isMinimized().catch(() => false));
      // Behind a game or a fullscreen video it is not in the way either, and stays there: bringing it
      // back afterwards would take the person out of it.
      const behind = visible && !mainWasInFront.current && (await invoke<boolean>('behind_fullscreen_app').catch(() => false));
      const hide = visible && !behind && (force || settingsRef.current.hideDuringCapture);
      if (visible) mainWindow.current = behind ? 'behind' : hide ? 'hidden' : 'onScreen';
      if (hide) {
        // Nobody would see the rest, and its sound would end up in a recording.
        document.querySelectorAll('video').forEach((video) => video.pause());
        // Hiding or showing a window in full screen gives it the focus, which would take the person out
        // of a game. The video player has a full screen of its own, which does not end with the window's.
        if (document.fullscreenElement) void document.exitFullscreen().catch(() => undefined);
        await win.setFullscreen(false).catch(() => undefined);
        await win.hide().catch(() => undefined);
        // Retry while the window still reports itself as visible.
        for (let attempt = 0; attempt < 4; attempt += 1) {
          if (!(await win.isVisible().catch(() => false))) break;
          await wait(60);
          await win.hide().catch(() => undefined);
        }
      }
      // Give the compositor time to remove the windows before the screen is captured.
      if (aside || hide) await wait(180);
    });
  }, [queueWindowOp]);

  /** Puts back the window hidden for the capture: this one, or the one Dendro hid. */
  const restoreAfterCancel = useCallback(async () => {
    const before = mainWindow.current;
    mainWindow.current = 'away';
    if (before === 'hidden') await showMainWindow(mainWasInFront.current);
    else if (before === 'away') hub.stepBack();
  }, [showMainWindow]);

  /** Shows this window when it was hidden for the capture, or when `showAfterCapture` is on. */
  const presentAfterCapture = useCallback(async () => {
    const before = mainWindow.current;
    if (before !== 'hidden' && before !== 'behind' && settingsRef.current.showAfterCapture) {
      // Do not take focus from a fullscreen game or video. The capture is still copied and saved.
      const fullscreen = await invoke<boolean>('fullscreen_app_active').catch(() => false);
      if (!fullscreen) {
        await showMainWindow();
        return;
      }
    }
    await restoreAfterCancel();
  }, [restoreAfterCancel, showMainWindow]);

  // --- Library ---
  const refreshLibraryConfig = useCallback(async () => {
    try {
      const config = await invoke<LibraryConfig>('library_config');
      setLibraryConfig(config);
      return config;
    } catch {
      return null;
    }
  }, []);

  const loadLibrary = useCallback(async () => {
    try {
      const records = await invoke<LibraryRecord[]>('library_list');
      const items = records.map(toLibraryItem).filter((item): item is LibraryItem => item !== null).sort(byNewest);
      setLibrary(items);
    } catch (error) {
      console.warn('Could not read the library', error);
    } finally {
      setLibraryLoaded(true);
    }
  }, []);

  useEffect(() => {
    void refreshLibraryConfig().then(loadLibrary);
  }, [loadLibrary, refreshLibraryConfig]);

  const upsertItem = useCallback((item: LibraryItem) => {
    // Update the refs synchronously so two updates in the same tick (for example OCR finishing while an
    // upload completes) build on each other instead of one overwriting the other.
    libraryRef.current = [item, ...libraryRef.current.filter((other) => other.id !== item.id)].sort(byNewest);
    if (latestRef.current?.item.id === item.id) latestRef.current = { ...latestRef.current, item };
    setLibrary(libraryRef.current);
    setLatest((current) => (current?.item.id === item.id ? { ...current, item } : current));
  }, []);

  /** Merges `patch` into a capture's metadata, in memory and in the library index. */
  const patchItem = useCallback(async (id: string, patch: Partial<CaptureMeta>) => {
    const known = libraryRef.current.find((item) => item.id === id) ?? (latestRef.current?.item.id === id ? latestRef.current.item : null);
    if (!known) return;
    const next = { ...known, ...patch };
    upsertItem(next);
    await invoke('library_update_entry', { id, metadataJson: JSON.stringify(toCaptureMeta(next)) }).catch((error) => {
      console.warn('Could not update the library entry', error);
    });
  }, [upsertItem]);

  /** Full PNG of a capture, from memory for the latest capture, otherwise read from the library. */
  const pngFor = useCallback(async (item: LibraryItem): Promise<string> => {
    const current = latestRef.current;
    if (current?.item.id === item.id && current.pngBase64) return current.pngBase64;
    return invoke<string>('library_read_image', { id: item.id });
  }, []);

  const pickLibraryFolder = useCallback(async (): Promise<string | null> => {
    try {
      return (await invoke<string | null>('library_pick_folder', { title: say('setup.folder.label') })) || null;
    } catch (error) {
      notify('warn', say('msg.error', { reason: problem(error) }));
      return null;
    }
  }, [notify, problem, say]);

  const setLibraryFolder = useCallback(async (path: string | null, quiet = false): Promise<boolean> => {
    try {
      const config = await invoke<LibraryConfig>('library_set_folder', { path });
      setLibraryConfig(config);
      if (!quiet) notify('ok', say('msg.folderChanged'));
      return true;
    } catch (error) {
      notify('warn', say('msg.folderFailed', { reason: problem(error) }));
      return false;
    }
  }, [notify, problem, say]);

  const importDendro = useCallback(async () => {
    if (importingRef.current || !isTauri) return;
    setImportingState(true);
    const slot = notify('busy', say('msg.importing'));
    try {
      const report = await invoke<{ copied: number; existing: number; skipped: number }>('import_dendro_library');
      notify(report.skipped ? 'info' : 'ok', say('settings.storage.imported', report), slot);
    } catch (error) {
      notify('warn', say('msg.error', { reason: problem(error) }), slot);
    } finally {
      await loadLibrary();
      setImportingState(false);
    }
  }, [loadLibrary, notify, problem, say, setImportingState]);

  const openLibraryFolder = useCallback(() => {
    invoke('open_library_folder').catch((error) => notify('warn', say('msg.openFailed', { reason: problem(error) })));
  }, [notify, problem, say]);

  // --- Services ---
  const refreshGoogleDrive = useCallback(async () => {
    try {
      const status = await invoke<GoogleDriveStatus>('google_drive_status');
      setGoogleDrive(status);
      // Fill in the client ID stored by the backend when the settings field is empty.
      if (status.clientId && !settingsRef.current.googleDriveClientId.trim()) {
        setSettings((current) => (current.googleDriveClientId.trim() ? current : { ...current, googleDriveClientId: status.clientId || '' }));
      }
      return status;
    } catch {
      const fallback: GoogleDriveStatus = { configured: false, linked: false };
      setGoogleDrive(fallback);
      return fallback;
    }
  }, []);
  useEffect(() => {
    void refreshGoogleDrive();
  }, [refreshGoogleDrive]);

  const refreshDiscord = useCallback(async () => {
    try {
      const status = await invoke<DiscordStatus>('discord_status');
      setDiscord(status);
      return status;
    } catch {
      const fallback: DiscordStatus = { configured: false, paired: false };
      setDiscord(fallback);
      return fallback;
    }
  }, []);
  useEffect(() => {
    void refreshDiscord();
  }, [refreshDiscord]);

  const serviceReady = useCallback((destination: Destination): boolean => {
    if (destination === 'local') return true;
    if (destination === 'dendroApi') return hasPairedDevice(deviceRef.current);
    if (destination === 'googleDrive') return googleDriveRef.current.configured && googleDriveRef.current.linked;
    return discordRef.current.paired;
  }, []);

  // Incremented by every link or pairing attempt and by its cancellation. What an earlier attempt still
  // answers is ignored.
  const linkAttempt = useRef(0);
  const cancelLinking = useCallback(() => {
    const service = linkingRef.current;
    if (!service) return;
    linkAttempt.current += 1;
    setLinkingState(null);
    setDiscordPairing(null);
    if (service === 'googleDrive') void invoke('google_drive_cancel_link').catch(() => undefined);
    if (service === 'discord') void invoke('discord_cancel_pairing', { attempt: null }).catch(() => undefined);
  }, [setLinkingState]);
  const beginLinking = useCallback((service: UploadDestination): number => {
    // The backend drops an earlier attempt for the same service by itself.
    if (linkingRef.current !== service) cancelLinking();
    setDiscordPairing(null);
    setLinkingState(service);
    return (linkAttempt.current += 1);
  }, [cancelLinking, setLinkingState]);

  const linkGoogleDrive = useCallback(async (secret: string): Promise<boolean> => {
    const clientId = settingsRef.current.googleDriveClientId.trim();
    const clientSecret = secret.trim();
    const refuse = (key: MessageKey) => {
      notify('warn', say(key));
      return false;
    };
    if (!clientId) return refuse('drive.err.noId');
    if (!clientSecret) return refuse('drive.err.noSecret');
    if (!clientId.endsWith('.apps.googleusercontent.com')) return refuse('drive.err.idFormat');
    if (clientSecret.endsWith('.apps.googleusercontent.com')) return refuse('drive.err.secretFormat');
    const attempt = beginLinking('googleDrive');
    try {
      const linked = await withTimeout(
        invoke<{ email?: string | null; folderId: string; folderName: string }>('google_drive_link', { clientId, clientSecret }),
        // The backend waits three minutes for the browser: giving up sooner here would report a failure
        // while the account can still be linked.
        200_000,
        say('drive.err.timeout'),
      );
      if (linkAttempt.current !== attempt) {
        // The account was accepted just before the cancellation reached the backend.
        await refreshGoogleDrive();
        return false;
      }
      setGoogleDrive({ configured: true, linked: true, clientId, email: linked.email, folderId: linked.folderId, folderName: linked.folderName });
      updateSettings({ destination: 'googleDrive' });
      notify('ok', say('msg.linked', { service: serviceName('googleDrive') }));
      return true;
    } catch (error) {
      if (linkAttempt.current !== attempt) return false;
      notify('warn', problem(error, say('drive.err.timeout')));
      await refreshGoogleDrive();
      return false;
    } finally {
      if (linkAttempt.current === attempt) setLinkingState(null);
    }
  }, [beginLinking, notify, problem, refreshGoogleDrive, say, serviceName, setLinkingState, updateSettings]);

  const unlinkGoogleDrive = useCallback(async () => {
    try {
      await invoke('google_drive_unlink');
      setSettings((current) => withoutDestination(current, 'googleDrive'));
      await refreshGoogleDrive();
      notify('info', say('msg.unlinked', { service: serviceName('googleDrive') }));
    } catch (error) {
      notify('warn', say('msg.error', { reason: problem(error) }));
    }
  }, [notify, problem, refreshGoogleDrive, say, serviceName]);

  const pairDiscord = useCallback(async (secret: string): Promise<boolean> => {
    const botToken = secret.trim();
    if (!botToken) {
      notify('warn', say('discord.err.noToken'));
      return false;
    }
    const attempt = beginLinking('discord');
    try {
      const begun = await withTimeout(
        invoke<{ attempt: number; code: string; channelName: string; guildName?: string | null }>('discord_begin_pairing', {
          botToken,
          pairingChannelId: settingsRef.current.discordPairingChannelId.trim() || null,
        }),
        30_000,
        say('discord.err.timeout'),
      );
      if (linkAttempt.current !== attempt) return false;
      setDiscordPairing({ code: begun.code, channelName: begun.channelName, guildName: begun.guildName });
      await withTimeout(
        invoke('discord_wait_pairing', { attempt: begun.attempt, language: languageRef.current }),
        330_000,
        say('discord.err.pairTimeout'),
      );
      if (linkAttempt.current !== attempt) {
        // The code was accepted just before the cancellation reached the backend.
        await refreshDiscord();
        return false;
      }
      setDiscordPairing(null);
      updateSettings({ destination: 'discord' });
      await refreshDiscord();
      notify('ok', say('msg.linked', { service: serviceName('discord') }));
      return true;
    } catch (error) {
      if (linkAttempt.current !== attempt) return false;
      setDiscordPairing(null);
      void invoke('discord_cancel_pairing', { attempt: null }).catch(() => undefined);
      notify('warn', problem(error, say('discord.err.timeout')));
      await refreshDiscord();
      return false;
    } finally {
      if (linkAttempt.current === attempt) setLinkingState(null);
    }
  }, [beginLinking, notify, problem, refreshDiscord, say, serviceName, setLinkingState, updateSettings]);

  const unpairDiscord = useCallback(async () => {
    try {
      await invoke('discord_unlink');
      setSettings((current) => withoutDestination(current, 'discord'));
      await refreshDiscord();
      notify('info', say('msg.unlinked', { service: serviceName('discord') }));
    } catch (error) {
      notify('warn', say('msg.error', { reason: problem(error) }));
    }
  }, [notify, problem, refreshDiscord, say, serviceName]);

  const apiPost = useCallback(async <T,>(base: string, path: string, body: unknown, token?: string): Promise<T> => {
    let response: Response;
    try {
      response = await fetch(`${base}${path.startsWith('/') ? path : `/${path}`}`, {
        ...transferOptions,
        method: 'POST',
        headers: { 'Content-Type': 'application/json', ...(token ? { Authorization: `Bearer ${token}` } : {}) },
        body: JSON.stringify(body),
        signal: AbortSignal.timeout(60_000),
      });
    } catch {
      throw new Error(say('dendro.err.unreachable'));
    }
    const data = await response.json().catch(() => ({}));
    if (!response.ok) throw new Error(data.error || `Request failed with ${response.status}`);
    return data as T;
  }, [say]);

  const pairDendro = useCallback(async (code: string, address: string): Promise<boolean> => {
    if (!code.trim()) return false;
    const base = apiEndpoint(address);
    if (!base) {
      notify('warn', say('dendro.err.address'));
      return false;
    }
    const attempt = beginLinking('dendroApi');
    try {
      const key = await invoke<{ publicKey: string }>('ensure_device_keypair');
      const platform = await invoke<string>('platform_label').catch(() => 'unknown');
      const result = await apiPost<{ deviceId: string }>(base, '/capture/devices/claim', {
        code: code.trim(),
        publicKey: key.publicKey,
        name: settingsRef.current.deviceName,
        platform,
        appVersion: APP_VERSION,
      });
      const paired = { deviceId: result.deviceId, publicKey: key.publicKey, apiBaseUrl: base };
      if (!hasPairedDevice(paired)) throw new Error(say('dendro.err.repair'));
      if (linkAttempt.current !== attempt) return false;
      setDevice(paired);
      deviceRef.current = paired;
      updateSettings({ destination: 'dendroApi', apiBaseUrl: base });
      notify('ok', say('msg.linked', { service: serviceName('dendroApi') }));
      return true;
    } catch (error) {
      if (linkAttempt.current === attempt) notify('warn', problem(error, say('dendro.err.unreachable')));
      return false;
    } finally {
      if (linkAttempt.current === attempt) setLinkingState(null);
    }
  }, [apiPost, beginLinking, notify, problem, say, serviceName, setLinkingState, updateSettings]);

  const unpairDendro = useCallback(() => {
    setDevice(null);
    setSettings((current) => withoutDestination(current, 'dendroApi'));
    notify('info', say('msg.unlinked', { service: serviceName('dendroApi') }));
  }, [notify, say, serviceName]);

  // --- Uploads ---
  /**
   * Uploads to the Dendro Studios API: challenge-response authentication with the device key, a chunked
   * upload, then a finalize call carrying the file's SHA-256.
   */
  const uploadToDendro = useCallback(async (capture: PendingUpload, pngBase64?: string): Promise<Partial<CaptureMeta>> => {
    const currentDevice = deviceRef.current;
    if (!hasPairedDevice(currentDevice)) {
      setDevice(null);
      throw new Error(say('dendro.err.repair'));
    }
    const base = currentDevice.apiBaseUrl;
    const challenge = await apiPost<{ challengeId: string; challenge: string }>(base, '/capture/auth/challenge', { deviceId: currentDevice.deviceId });
    if (typeof challenge.challengeId !== 'string' || !challenge.challengeId ||
        typeof challenge.challenge !== 'string' || !challenge.challenge) {
      throw new Error(say('dendro.err.invalidUpload'));
    }
    const signature = await invoke<string>('sign_challenge', { challengeId: challenge.challengeId, challenge: challenge.challenge });
    const { accessToken: token } = await apiPost<{ accessToken: string }>(base, '/capture/auth/token', {
      deviceId: currentDevice.deviceId,
      challengeId: challenge.challengeId,
      signature,
    });
    if (typeof token !== 'string' || !token.trim()) throw new Error(say('dendro.err.invalidUpload'));

    const video = isVideo(capture);
    const source = await readUploadSource(capture, pngBase64);
    let bytes: Uint8Array | null = null;
    let filePath = source.filePath;
    let expectedSize = 0;
    if (video) {
      const info = await invoke<CaptureFileInfo>('capture_file_info', { path: filePath });
      filePath = info.filePath;
      expectedSize = info.size;
    } else {
      bytes = base64ToBytes(source.pngBase64!);
      expectedSize = bytes.byteLength;
    }
    const platform = await invoke<string>('platform_label').catch(() => 'unknown');
    const appName = capture.appName?.trim();
    const windowTitle = capture.windowTitle?.trim();
    const displayName = appName || windowTitle || 'Desktop';
    const upload = await apiPost<{ uploadId: string; chunkSize?: number }>(base, '/capture/assets/uploads', {
      sourceName: captureSourceName(capture),
      expectedSize,
      mediaKind: capture.mediaKind,
      mimeType: capture.mimeType,
      durationMs: capture.durationMs,
      frameRate: capture.frameRate,
      hasAudio: capture.hasAudio,
      capturedAt: capture.capturedAt,
      captureMode: capture.mode,
      width: capture.width,
      height: capture.height,
      displayWidth: capture.displayWidth,
      displayHeight: capture.displayHeight,
      scaleFactor: capture.scaleFactor,
      qualityScale: settingsRef.current.qualityScale,
      platform,
      appVersion: APP_VERSION,
      appName,
      windowTitle,
      displayName,
      tags: ['desktop', platform, ...[displayName, appName, windowTitle].filter((tag): tag is string => Boolean(tag))],
    }, token);

    const chunkSize = upload.chunkSize ?? CHUNK_SIZE;
    if (!validChunkSize(chunkSize) || typeof upload.uploadId !== 'string' ||
        !upload.uploadId || upload.uploadId === '.' || upload.uploadId === '..') {
      throw new Error(say('dendro.err.invalidUpload'));
    }
    for (let offset = 0, index = 0; offset < expectedSize; index += 1) {
      let chunk: Uint8Array;
      if (video) {
        const part = await invoke<{ bytesBase64: string; bytesRead: number }>('read_capture_file_chunk', {
          path: filePath,
          offset,
          length: Math.min(chunkSize, expectedSize - offset),
        });
        if (part.bytesRead <= 0) throw new Error('The recording could not be read');
        chunk = base64ToBytes(part.bytesBase64);
        offset += part.bytesRead;
      } else {
        chunk = bytes!.slice(offset, Math.min(offset + chunkSize, bytes!.byteLength));
        offset += chunk.byteLength;
      }
      let response: Response;
      try {
        response = await fetch(`${base}/capture/assets/uploads/${encodeURIComponent(upload.uploadId)}/chunks/${index}`, {
          ...transferOptions,
          method: 'PUT',
          headers: { 'Content-Type': 'application/octet-stream', Authorization: `Bearer ${token}` },
          body: chunk.buffer.slice(chunk.byteOffset, chunk.byteOffset + chunk.byteLength) as ArrayBuffer,
          signal: AbortSignal.timeout(300_000),
        });
      } catch {
        throw new Error(say('dendro.err.unreachable'));
      }
      if (!response.ok) {
        const data = await response.json().catch(() => ({}));
        throw new Error(data.error || `Chunk upload failed with ${response.status}`);
      }
    }
    const sha256 = video ? await invoke<string>('sha256_capture_file', { path: filePath }) : await sha256Hex(bytes!);
    const finalized = await apiPost<{ openUrl?: string }>(base, `/capture/assets/uploads/${encodeURIComponent(upload.uploadId)}/finalize`, { sha256 }, token);
    return { assetUrl: webAddress(finalized.openUrl)?.href };
  }, [apiPost, say]);

  const uploadToDrive = useCallback(async (capture: PendingUpload, pngBase64?: string): Promise<Partial<CaptureMeta>> => {
    const source = await readUploadSource(capture, pngBase64);
    const result = await invoke<GoogleDriveUploadResult>('google_drive_upload_capture', {
      payload: {
        filename: captureSourceName(capture),
        dayFolderName: captureDayFolderName(new Date(capture.capturedAt)),
        mediaKind: capture.mediaKind,
        mimeType: capture.mimeType,
        durationMs: capture.durationMs,
        frameRate: capture.frameRate,
        hasAudio: capture.hasAudio,
        filePath: source.filePath,
        pngBase64: source.pngBase64,
        captureId: capture.id,
        capturedAt: capture.capturedAt,
        mode: capture.mode,
        width: capture.width,
        height: capture.height,
        displayWidth: capture.displayWidth,
        displayHeight: capture.displayHeight,
        scaleFactor: capture.scaleFactor,
        appName: capture.appName,
        windowTitle: capture.windowTitle,
      },
    });
    return {
      googleDriveFileId: result.fileId,
      googleDriveUrl: result.webViewLink || undefined,
      googleDriveFolderUrl: result.folderViewLink || undefined,
    };
  }, []);

  /** `ocrPending` makes the message show a placeholder until `pushTextToService` adds the text. */
  const uploadToDiscord = useCallback(async (capture: PendingUpload, pngBase64: string | undefined, ocrPending: boolean): Promise<Partial<CaptureMeta>> => {
    const source = await readUploadSource(capture, pngBase64);
    const result = await invoke<DiscordSendResult>('discord_send_capture', {
      payload: {
        filename: captureSourceName(capture),
        mediaKind: capture.mediaKind,
        mimeType: capture.mimeType,
        filePath: source.filePath,
        pngBase64: source.pngBase64,
        capturedAtUnix: unixSeconds(capture.capturedAt),
        durationMs: capture.durationMs,
        appName: capture.appName,
        windowTitle: capture.windowTitle,
        ocrPending,
      },
      language: languageRef.current,
    });
    return { discordMessageId: result.messageId, discordChannelId: result.channelId, discordMessageUrl: result.messageUrl };
  }, []);

  /** Sends recognized text to the services the capture was uploaded to (Drive file, Discord message). */
  const pushTextToService = useCallback(async (capture: CaptureMeta, text: string | null) => {
    try {
      if (capture.googleDriveFileId && text) {
        await invoke('google_drive_update_capture_ocr', {
          payload: {
            fileId: capture.googleDriveFileId,
            captureId: capture.id,
            capturedAt: capture.capturedAt,
            mode: capture.mode,
            width: capture.width,
            height: capture.height,
            displayWidth: capture.displayWidth,
            displayHeight: capture.displayHeight,
            scaleFactor: capture.scaleFactor,
            appName: capture.appName,
            windowTitle: capture.windowTitle,
            ocrText: text,
          },
        });
      }
      if (capture.discordMessageId && capture.discordChannelId) {
        // Edit the message even when there is no text, to replace its "reading text" placeholder.
        await invoke('discord_update_capture_ocr', {
          payload: {
            messageId: capture.discordMessageId,
            channelId: capture.discordChannelId,
            capturedAtUnix: unixSeconds(capture.capturedAt),
            durationMs: capture.durationMs,
            mediaKind: capture.mediaKind,
            appName: capture.appName,
            windowTitle: capture.windowTitle,
            ocrText: text || '',
            ocrFailed: text === null,
          },
          language: languageRef.current,
        });
      }
    } catch (error) {
      console.warn('Could not send the recognised text to the service', error);
      // The account may have been unlinked from Google's side.
      if (capture.googleDriveFileId) void refreshGoogleDrive();
    }
  }, [refreshGoogleDrive]);

  const removePendingEntry = useCallback((id: string, destination: UploadDestination) => {
    setPending((current) => {
      const next = current.filter((item) => !(item.id === id && item.destination === destination));
      // Delete the stored copy once no queued upload needs it.
      if (!next.some((item) => item.id === id)) void invoke('delete_pending_capture', { id }).catch(() => undefined);
      return next;
    });
  }, []);

  /**
   * Uploads a capture to an online service. The entry stays in the persisted retry queue until the upload
   * succeeds, so it survives a crash or a lost connection. `text` resolves to the OCR result, which is
   * forwarded to the service once the upload is done.
   */
  const sendCapture = useCallback(async (
    entry: PendingUpload,
    options: { pngBase64?: string; text?: Promise<string | null>; quiet?: boolean } = {},
  ): Promise<boolean> => {
    const { destination } = entry;
    const service = serviceName(destination);
    const slot = options.quiet ? undefined : notify('busy', say('msg.sending', { service }));
    setUploadingState((current) => [...current, entry.id]);
    setPending((current) => {
      const sending = { ...entry, error: undefined };
      const waiting = current.some((item) => item.id === entry.id && item.destination === destination);
      // One that is sent again keeps its place in the list.
      if (!waiting) return [sending, ...current];
      return current.map((item) => (item.id === entry.id && item.destination === destination ? sending : item));
    });
    try {
      const wantsText = !isVideo(entry) && Boolean(options.text);
      const patch = destination === 'dendroApi'
        ? await uploadToDendro(entry, options.pngBase64)
        : destination === 'googleDrive'
          ? await uploadToDrive(entry, options.pngBase64)
          : await uploadToDiscord(entry, options.pngBase64, wantsText);
      removePendingEntry(entry.id, destination);
      await patchItem(entry.id, patch);
      notify('ok', say('msg.sent', { service }), slot);
      const url = onlineUrl(patch as CaptureMeta);
      if (url && settingsRef.current.openAfterUpload) void openUrl(url).catch(() => undefined);
      if (options.text) void options.text.then((text) => pushTextToService({ ...entry, ...patch }, text));
      return true;
    } catch (error) {
      const reason = errorMessage(error, '?');
      setPending((current) => current.map((item) => (item.id === entry.id && item.destination === destination ? { ...item, error: reason } : item)));
      notify('warn', say('msg.uploadFailed', { service, reason: problem(error) }), slot);
      // The account may have been unlinked from Google's side.
      if (destination === 'googleDrive') void refreshGoogleDrive();
      return false;
    } finally {
      setUploadingState((current) => current.filter((id) => id !== entry.id));
    }
  }, [
    notify, patchItem, problem, pushTextToService, refreshGoogleDrive, removePendingEntry, say, serviceName, setUploadingState,
    uploadToDendro, uploadToDiscord, uploadToDrive,
  ]);

  /** Deletes a recording that was kept only for its upload, unless the library still uses that file. */
  const dropTransientFile = useCallback((entry: PendingUpload) => {
    if (!isVideo(entry) || !entry.filePath) return;
    const kept = libraryRef.current.find((item) => item.id === entry.id)?.filePath;
    if (kept !== entry.filePath) void invoke('delete_capture_file', { path: entry.filePath }).catch(() => undefined);
  }, []);

  const retryPending = useCallback(async (entry: PendingUpload) => {
    if (!serviceReady(entry.destination)) {
      notify('warn', say('capture.notReady', { service: serviceName(entry.destination) }));
      return;
    }
    const known = libraryRef.current.find((item) => item.id === entry.id);
    const sent = await sendCapture(entry, { text: known?.ocrText ? Promise.resolve(known.ocrText) : undefined });
    if (sent) dropTransientFile(entry);
  }, [dropTransientFile, notify, say, sendCapture, serviceName, serviceReady]);

  const retryingAll = useRef(false);
  const retryAllPending = useCallback(async () => {
    if (retryingAll.current) return;
    retryingAll.current = true;
    const waiting = pendingRef.current;
    try {
      for (const destination of new Set(waiting.map((entry) => entry.destination))) {
        if (!serviceReady(destination)) notify('warn', say('capture.notReady', { service: serviceName(destination) }));
      }
      // Upload sequentially to stay under the services' rate limits.
      for (const entry of waiting) {
        // Meanwhile, an entry can have been removed or retried by itself.
        const still = pendingRef.current.some((item) => item.id === entry.id && item.destination === entry.destination);
        if (still && !uploadingRef.current.includes(entry.id) && serviceReady(entry.destination)) await retryPending(entry);
      }
    } finally {
      retryingAll.current = false;
    }
  }, [notify, retryPending, say, serviceName, serviceReady]);

  const removePending = useCallback((entry: PendingUpload) => {
    removePendingEntry(entry.id, entry.destination);
    dropTransientFile(entry);
    notify('info', say('msg.queueRemoved'));
  }, [dropTransientFile, notify, removePendingEntry, say]);

  // --- Text recognition ---
  const readingRef = useRef(new Set<string>());
  /** Runs OCR on an image and stores the result. Resolves to null when recognition fails. */
  const readText = useCallback(async (item: CaptureMeta, pngBase64: string): Promise<string | null> => {
    readingRef.current.add(item.id);
    setReading((current) => [...current, item.id]);
    try {
      const text = await recognizeText(pngBase64);
      await patchItem(item.id, { ocrText: text || undefined, ocrState: text ? 'done' : 'none' });
      return text;
    } catch (error) {
      console.warn('Text recognition failed', error);
      await patchItem(item.id, { ocrState: 'failed' });
      return null;
    } finally {
      readingRef.current.delete(item.id);
      setReading((current) => current.filter((id) => id !== item.id));
    }
  }, [patchItem]);

  /** Runs OCR on a capture on demand, from the viewer. */
  const readItemText = useCallback(async (item: LibraryItem) => {
    try {
      await readText(item, await pngFor(item));
    } catch (error) {
      notify('warn', say('msg.error', { reason: problem(error) }));
    }
  }, [notify, pngFor, problem, readText, say]);

  // Background OCR for image captures without an OCR state (taken with recognition off, or copied from
  // an earlier version). Processes one capture at a time.
  const indexerRunning = useRef(false);
  useEffect(() => {
    if (!settings.ocrEnabled || !libraryLoaded || indexerRunning.current) return;
    const needsReading = (item: LibraryItem) =>
      !isVideo(item) && item.fileExists && !item.ocrState && !readingRef.current.has(item.id);
    const total = library.filter(needsReading).length;
    if (total === 0) return;
    indexerRunning.current = true;
    let done = 0;
    const run = async () => {
      setIndexing({ done: 0, total });
      const skipped = new Set<string>();
      for (;;) {
        if (!settingsRef.current.ocrEnabled) break;
        // Pause while a capture or an import is in progress.
        if (busyRef.current || importingRef.current) {
          await wait(800);
          continue;
        }
        const next = libraryRef.current.find((item) => needsReading(item) && !skipped.has(item.id));
        if (!next) break;
        try {
          const png = await invoke<string>('library_read_image', { id: next.id });
          await readText(next, png);
        } catch {
          skipped.add(next.id);
          await patchItem(next.id, { ocrState: 'failed' });
        }
        done += 1;
        setIndexing({ done, total: Math.max(total, done) });
        await wait(120);
      }
      setIndexing(null);
      indexerRunning.current = false;
    };
    void run();
  }, [library, libraryLoaded, patchItem, readText, settings.ocrEnabled]);

  // --- Captures ---
  const lastExternalContext = useRef<WindowContext | null>(null);
  /**
   * Foreground window info for the capture metadata. When Dendro is in front, or the lookup
   * fails, the last other window seen is returned.
   */
  const readWindowContext = useCallback(async (): Promise<WindowContext | null> => {
    try {
      const context = cleanContext(await invoke<WindowContext>('active_window_context'));
      if (context && !isOwnWindowContext(context)) lastExternalContext.current = context;
    } catch {
      // Fall back to the last window seen.
    }
    return lastExternalContext.current;
  }, []);

  /**
   * Decides whether a capture is kept in the library folder and which service it is sent to, if any. Falls
   * back to keeping it locally when the service is not connected or the file is too large for Discord.
   */
  const routeFor = useCallback((sizeBytes: number): { keepFile: boolean; send: UploadDestination | null } => {
    const { destination, keepLocalCopy } = settingsRef.current;
    if (destination === 'local') return { keepFile: true, send: null };
    if (!serviceReady(destination)) {
      notify('warn', say('msg.notConnected', { service: serviceName(destination) }));
      return { keepFile: true, send: null };
    }
    if (destination === 'discord' && sizeBytes > DISCORD_MAX_UPLOAD_BYTES) {
      const size = new Intl.NumberFormat(languageRef.current, { maximumFractionDigits: 1 }).format(sizeBytes / 1_000_000);
      notify('warn', say('msg.discordTooBig', { size }));
      return { keepFile: true, send: null };
    }
    return { keepFile: keepLocalCopy, send: destination };
  }, [notify, say, serviceName, serviceReady]);

  /**
   * Handles a new or edited still image: copies it to the clipboard, saves it to the library (replacing
   * the existing file with `replace`), starts OCR and uploads it when an online destination is set.
   *
   * `onSaved` is for an edited image, which stays in its editor until it is saved: nothing is shown before,
   * and a failure to save is thrown instead of reported.
   */
  const ingestImage = useCallback(async (
    pngBase64: string,
    meta: CaptureMeta,
    options: { replace?: boolean; onSaved?: () => void } = {},
  ) => {
    const { onSaved } = options;
    // Base64 encodes 3 bytes in 4 characters.
    const route = routeFor(Math.round(pngBase64.length * 0.75));
    const provisional: LibraryItem = { ...meta, fileExists: false, fileSize: 0 };
    if (!onSaved) {
      setLatest({ item: provisional, pngBase64 });
      setCaptureCount((count) => count + 1);
    }
    let copied = true;
    try {
      await invoke('copy_png_to_clipboard', { pngBase64 });
    } catch (error) {
      // A clipboard failure must not prevent the capture from being saved.
      console.warn('Could not copy the capture', error);
      copied = false;
    }
    setLatest((current) => (current?.item.id === meta.id ? { ...current, copied } : current));

    let item = provisional;
    try {
      const record = options.replace
        ? await invoke<LibraryRecord>('library_replace_image', { id: meta.id, pngBase64, metadataJson: JSON.stringify(meta) })
        : await invoke<LibraryRecord>('library_save_image', {
            payload: {
              id: meta.id,
              filename: captureSourceName(meta),
              subfolder: captureMonthFolder(new Date(meta.capturedAt)),
              pngBase64,
              metadataJson: JSON.stringify(meta),
              keepFile: route.keepFile,
            },
          });
      item = { ...(toLibraryItem(record) ?? provisional), rev: Date.now() };
      upsertItem(item);
      setLatest({ item, pngBase64, copied });
      if (onSaved) {
        setCaptureCount((count) => count + 1);
        onSaved();
      }
      if (!copied) notify('warn', say('msg.clipboardFailed'));
      else if (!route.send) notify('ok', say('msg.saved'));
    } catch (error) {
      if (onSaved) throw error;
      notify('warn', say('msg.saveFailed', { reason: problem(error) }));
    }

    const text = settingsRef.current.ocrEnabled ? readText(item, pngBase64) : undefined;
    if (route.send) {
      await invoke('save_pending_capture', { id: meta.id, pngBase64 }).catch((error) => {
        console.warn('Could not keep the capture for retry', error);
      });
      await sendCapture({ ...meta, destination: route.send }, { pngBase64, text });
    }
  }, [notify, problem, readText, routeFor, say, sendCapture, upsertItem]);

  const processCapture = useCallback(async (mode: CaptureMode, capture: NativeCapture, context: WindowContext | null) => {
    const now = new Date();
    const clean = cleanContext(context);
    const meta: CaptureMeta = {
      id: captureId(now),
      mode,
      mediaKind: 'image',
      mimeType: 'image/png',
      capturedAt: now.toISOString(),
      width: capture.width,
      height: capture.height,
      displayWidth: capture.displayWidth,
      displayHeight: capture.displayHeight,
      scaleFactor: capture.scaleFactor,
      appName: clean?.appName || undefined,
      windowTitle: clean?.windowTitle || undefined,
      appVersion: APP_VERSION,
    };
    meta.sourceName = captureFileName(now, meta);
    await track(() => ingestImage(capture.pngBase64, meta));
  }, [ingestImage, track]);

  const processRecording = useCallback(async (
    mode: CaptureMode,
    result: VideoRecordingFinished,
    context: WindowContext | null,
    startedAt?: string,
  ) => {
    const capturedAt = startedAt || new Date().toISOString();
    const clean = cleanContext(context);
    const meta: CaptureMeta = {
      id: result.id,
      mode,
      mediaKind: 'video',
      mimeType: 'video/mp4',
      capturedAt,
      width: result.width,
      height: result.height,
      displayWidth: result.displayWidth,
      displayHeight: result.displayHeight,
      scaleFactor: result.scaleFactor,
      durationMs: result.durationMs,
      frameRate: result.frameRate || VIDEO_FRAME_RATE,
      hasAudio: result.hasAudio,
      appName: clean?.appName || undefined,
      windowTitle: clean?.windowTitle || undefined,
      appVersion: APP_VERSION,
    };
    meta.sourceName = captureFileName(new Date(capturedAt), meta);
    const size = await invoke<CaptureFileInfo>('capture_file_info', { path: result.filePath }).then((info) => info.size).catch(() => 0);
    const route = routeFor(size);
    let item: LibraryItem = { ...meta, fileExists: false, fileSize: 0 };
    try {
      const record = await invoke<LibraryRecord>('library_save_video', {
        payload: {
          id: meta.id,
          filename: meta.sourceName,
          subfolder: captureMonthFolder(new Date(capturedAt)),
          sourcePath: result.filePath,
          thumbnailBase64: result.thumbnailBase64 || null,
          metadataJson: JSON.stringify(meta),
          keepFile: route.keepFile,
          // The recording is moved into the library folder, or into the offline cache when it is only sent
          // online, so it stays playable in both cases.
          removeSource: true,
        },
      });
      item = { ...(toLibraryItem(record) ?? item), rev: Date.now() };
      upsertItem(item);
      if (!route.send) notify('ok', say('msg.recordingSaved'));
    } catch (error) {
      // The recording is still in the app's own folder, from where it can be saved elsewhere.
      item = { ...item, filePath: result.filePath, fileExists: true, fileSize: size };
      notify('warn', say('msg.saveFailed', { reason: problem(error) }));
    }
    setLatest({ item });
    setCaptureCount((count) => count + 1);
    if (route.send) {
      // Upload from the library copy when there is one, else from the original recording path.
      const source = item.filePath || result.filePath;
      await sendCapture({ ...meta, destination: route.send, filePath: source });
    }
  }, [notify, problem, routeFor, say, sendCapture, upsertItem]);

  const failCapture = useCallback(async (error: unknown) => {
    await restoreAfterCancel();
    setBusyState(null);
    if (errorMessage(error) !== CANCELED) notify('warn', say('msg.captureFailed', { reason: problem(error) }));
  }, [notify, problem, restoreAfterCancel, say, setBusyState]);

  const startAreaCapture = useCallback(async () => {
    if (busyRef.current) return;
    setBusyState('area');
    setPicker(null);
    try {
      const cursor = await cursorPosition().catch(() => null);
      // Always hide for an area capture, otherwise the window could end up inside the selection.
      await hideMainWindowForCapture(true);
      const context = await readWindowContext();
      const capture = await invoke<NativeCapture>('native_area_capture', {
        cursorX: cursor ? Math.round(cursor.x) : null,
        cursorY: cursor ? Math.round(cursor.y) : null,
        qualityScale: settingsRef.current.qualityScale,
        delayedCaptureSeconds: clamp(settingsRef.current.delaySeconds, 0, 10),
        freeze: settingsRef.current.freezeSelection,
      });
      // Started before the window is shown, so it opens on the new image.
      const done = processCapture('area', capture, context);
      await presentAfterCapture();
      setBusyState(null);
      await done;
    } catch (error) {
      await failCapture(error);
    }
  }, [failCapture, hideMainWindowForCapture, presentAfterCapture, processCapture, readWindowContext, setBusyState]);

  const captureDisplay = useCallback(async (monitorId: number) => {
    if (busyRef.current) return;
    setPicker(null);
    setBusyState(`screen-${monitorId}`);
    try {
      await hideMainWindowForCapture();
      const context = await readWindowContext();
      const capture = await invoke<NativeCapture>('capture_display', {
        monitorId,
        qualityScale: settingsRef.current.qualityScale,
      });
      const done = processCapture('fullscreen', capture, context);
      await presentAfterCapture();
      setBusyState(null);
      await done;
    } catch (error) {
      await failCapture(error);
    }
  }, [failCapture, hideMainWindowForCapture, presentAfterCapture, processCapture, readWindowContext, setBusyState]);

  // --- Recording ---
  /** Mode, start time and window info of active recordings by id, read when the finished event arrives. */
  const recordingContext = useRef<Record<string, { mode: CaptureMode; startedAt: string; context: WindowContext | null }>>({});

  const openRecordingControls = useCallback(async (session: RecordingState) => {
    const existing = await WebviewWindow.getByLabel('recording-controls').catch(() => null);
    await existing?.close().catch(() => undefined);
    const monitor = await currentMonitor().catch(() => null);
    const scale = monitor?.scaleFactor || 1;
    const width = 440;
    const height = 60;
    // Centered at the top of the work area, in logical pixels.
    const x = monitor ? Math.round((monitor.workArea.position.x + (monitor.workArea.size.width - width * scale) / 2) / scale) : undefined;
    const y = monitor ? Math.round((monitor.workArea.position.y + 20 * scale) / scale) : undefined;
    const controls = new WebviewWindow('recording-controls', {
      url: `/?recordingControls=1&recordingId=${encodeURIComponent(session.id)}&mode=${session.mode}&durationMs=${session.durationMs}&hasAudio=${session.hasAudio ? '1' : '0'}&lang=${languageRef.current}&startedAt=${Date.now()}`,
      x,
      y,
      width,
      height,
      decorations: false,
      transparent: false,
      alwaysOnTop: true,
      resizable: false,
      skipTaskbar: true,
      visible: true,
      // Leave the focus on the app being recorded, often a game, even when a button is clicked.
      focus: false,
      focusable: false,
      shadow: true,
      // Excluded from screen capture so the controls do not appear in the recording.
      contentProtected: true,
      backgroundColor: '#0b0b0a',
      title: 'Dendro · Capture',
    });
    await new Promise<void>((resolve, reject) => {
      void controls.once('tauri://created', () => resolve());
      void controls.once('tauri://error', (event) => reject(new Error(String(event.payload || 'controls'))));
    });
  }, []);

  const beginRecording = useCallback(async (
    mode: CaptureMode,
    options: { rect?: CaptureRegionRect; monitorId?: number; context: WindowContext | null },
  ) => {
    const id = captureId();
    const durationMs = Math.round(clamp(settingsRef.current.videoDurationSeconds, 1, MAX_VIDEO_DURATION_SECONDS) * 1000);
    const hasAudio = settingsRef.current.videoSystemAudio;
    const startedAt = new Date().toISOString();
    recordingContext.current[id] = { mode, startedAt, context: cleanContext(options.context) };
    const state: RecordingState = { id, mode, startedAt, durationMs, hasAudio };
    setRecording(state);
    setBusyState(`record-${id}`);
    await invoke('start_video_recording', {
      request: { id, mode, monitorId: options.monitorId, rect: options.rect, durationMs, frameRate: VIDEO_FRAME_RATE, includeAudio: hasAudio },
    });
    // The person may have started a game by the time it ends, or left the one they were in.
    mainWasInFront.current = false;
    if (mainWindow.current === 'behind') mainWindow.current = 'away';
    // Already over, for example when the screen could not be recorded.
    if (!recordingContext.current[id]) return;
    await openRecordingControls(state).catch((error) => {
      console.warn('Could not open the recording controls', error);
      notify('warn', say('msg.recordingFailed', { reason: problem(error) }));
      // Nothing else on screen could end it.
      return invoke('cancel_video_recording', { id });
    });
  }, [notify, openRecordingControls, problem, say, setBusyState]);

  const failRecording = useCallback(async (error: unknown) => {
    if (errorMessage(error) !== CANCELED) console.warn('Recording failed', error);
    await restoreAfterCancel();
    setBusyState(null);
    setRecording(null);
    if (errorMessage(error) !== CANCELED) notify('warn', say('msg.recordingFailed', { reason: problem(error) }));
  }, [notify, problem, restoreAfterCancel, say, setBusyState]);

  const startAreaRecording = useCallback(async () => {
    if (busyRef.current) return;
    setBusyState('record-area');
    setPicker(null);
    try {
      await hideMainWindowForCapture(true);
      const context = await readWindowContext();
      const cursor = await cursorPosition().catch(() => null);
      const rect = await invoke<CaptureRegionRect>('select_area_region', {
        cursorX: cursor ? Math.round(cursor.x) : null,
        cursorY: cursor ? Math.round(cursor.y) : null,
      });
      await beginRecording('area', { rect, context });
    } catch (error) {
      await failRecording(error);
    }
  }, [beginRecording, failRecording, hideMainWindowForCapture, readWindowContext, setBusyState]);

  const recordDisplay = useCallback(async (monitorId: number) => {
    if (busyRef.current) return;
    setPicker(null);
    setBusyState(`record-screen-${monitorId}`);
    try {
      await hideMainWindowForCapture(true);
      const context = await readWindowContext();
      await beginRecording('fullscreen', { monitorId, context });
    } catch (error) {
      await failRecording(error);
    }
  }, [beginRecording, failRecording, hideMainWindowForCapture, readWindowContext, setBusyState]);

  useEffect(() => {
    if (!isTauri) return undefined;
    const finish = async (id: string, after: () => Promise<void> | void) => {
      delete recordingContext.current[id];
      setRecording(null);
      await presentAfterCapture();
      setBusyState(null);
      await after();
    };
    const subscriptions = [
      listen<VideoRecordingFinished>('video-recording-finished', async (event) => {
        const context = recordingContext.current[event.payload.id];
        await finish(event.payload.id, () =>
          track(() => processRecording(context?.mode || 'area', event.payload, context?.context || null, context?.startedAt)));
      }),
      listen<VideoRecordingProblem>('video-recording-cancelled', async (event) => {
        await finish(event.payload.id, () => void notify('info', say('msg.recordingCanceled')));
      }),
      listen<VideoRecordingProblem>('video-recording-error', async (event) => {
        console.warn('Recording failed', event.payload.message);
        await finish(event.payload.id, () => void notify('warn', say('msg.recordingFailed', { reason: problem(event.payload.message) })));
      }),
      // The person may start a game during the delay.
      listen('capture-delayed', () => {
        mainWasInFront.current = false;
      }),
    ];
    return () => {
      subscriptions.forEach((subscription) => void subscription.then((unlisten) => unlisten()).catch(() => undefined));
    };
  }, [notify, presentAfterCapture, problem, processRecording, say, setBusyState, track]);

  /** Incremented when the display picker opens or closes, to ignore previews that come too late. */
  const pickerAttempt = useRef(0);
  const closePicker = useCallback(() => {
    pickerAttempt.current += 1;
    setPicker(null);
    if (busyRef.current === 'displays') setBusyState(null);
  }, [setBusyState]);

  /**
   * Captures or records a whole display. From a shortcut, the display under the pointer is used directly.
   * Otherwise a display picker is shown when there is more than one display. From the tray, the window
   * then has to come forward.
   */
  const startScreen = useCallback(async (kind: MediaKind, source: 'window' | 'tray' | 'shortcut') => {
    if (busyRef.current) return;
    const go = (monitorId: number) => (kind === 'video' ? recordDisplay(monitorId) : captureDisplay(monitorId));
    if (source === 'shortcut') {
      try {
        const cursor = await cursorPosition().catch(() => null);
        const monitor = await invoke<{ id: number }>('monitor_at_point', {
          x: cursor ? Math.round(cursor.x) : null,
          y: cursor ? Math.round(cursor.y) : null,
        });
        await go(monitor.id);
      } catch (error) {
        await failCapture(error);
      }
      return;
    }
    const attempt = (pickerAttempt.current += 1);
    setBusyState('displays');
    setPicker({ loading: true, purpose: kind, previews: [] });
    try {
      const previews = await withTimeout(invoke<MonitorPreview[]>('capture_monitor_previews', { maxWidth: 320 }), 10_000, say('msg.displaysFailed'));
      if (pickerAttempt.current !== attempt) return;
      setBusyState(null);
      if (previews.length === 1) {
        setPicker(null);
        await go(previews[0].monitor.id);
        return;
      }
      setPicker({ loading: false, purpose: kind, previews });
    } catch (error) {
      if (pickerAttempt.current !== attempt) return;
      setBusyState(null);
      setPicker({ loading: false, purpose: kind, previews: [], error: problem(error, say('msg.displaysFailed')) });
    }
    if (source === 'tray') await showMainWindow(true);
  }, [captureDisplay, failCapture, problem, recordDisplay, say, setBusyState, showMainWindow]);

  const pickDisplay = useCallback((preview: MonitorPreview) => {
    // The dialog can still be clicked while it closes.
    if (!picker) return;
    if (picker.purpose === 'video') void recordDisplay(preview.monitor.id);
    else void captureDisplay(preview.monitor.id);
  }, [captureDisplay, picker, recordDisplay]);

  // --- Shortcuts ---
  const shortcutOps = useRef<Promise<void>>(Promise.resolve());
  // Global shortcuts are suspended until the setup is done and while a new shortcut is being recorded.
  useEffect(() => {
    if (!isTauri) return undefined;
    let alive = true;
    // Register and unregister calls are chained so a cleanup cannot run after, and wipe out, the next
    // effect's registrations.
    shortcutOps.current = shortcutOps.current.then(async () => {
      await unregisterAll().catch(() => undefined);
      if (!alive || recordingShortcut || !settings.setupDone) return;
      const bindings: Array<[ShortcutField, string, () => void]> = [
        ['areaShortcut', settings.areaShortcut, () => void startAreaCapture()],
        ['fullscreenShortcut', settings.fullscreenShortcut, () => void startScreen('image', 'shortcut')],
        ['videoAreaShortcut', settings.videoAreaShortcut, () => void startAreaRecording()],
        ['videoFullscreenShortcut', settings.videoFullscreenShortcut, () => void startScreen('video', 'shortcut')],
      ];
      const refused: ShortcutField[] = [];
      for (const [field, shortcut, action] of bindings) {
        await register(normalizedShortcut(shortcut), (event) => {
          if (event.state === 'Pressed') action();
        }).catch(() => {
          refused.push(field);
          notify('warn', say('msg.shortcutFailed', { shortcut }));
        });
      }
      if (alive) setRefusedShortcuts(refused);
    });
    return () => {
      alive = false;
      shortcutOps.current = shortcutOps.current.then(() => unregisterAll().catch(() => undefined));
    };
  }, [
    notify, recordingShortcut, say, settings.areaShortcut, settings.fullscreenShortcut, settings.setupDone,
    settings.videoAreaShortcut, settings.videoFullscreenShortcut, startAreaCapture, startAreaRecording, startScreen,
  ]);

  useEffect(() => {
    if (!isTauri) return undefined;
    const subscription = listen<string>('tray-capture', (event) => {
      if (event.payload === 'capture-area') void startAreaCapture();
      else if (event.payload === 'capture-fullscreen') void startScreen('image', 'tray');
      else if (event.payload === 'record-area') void startAreaRecording();
      else if (event.payload === 'record-fullscreen') void startScreen('video', 'tray');
    });
    return () => void subscription.then((unlisten) => unlisten()).catch(() => undefined);
  }, [startAreaCapture, startAreaRecording, startScreen]);

  /** Whether another action already has `shortcut`. A message then says which one. */
  const shortcutTaken = useCallback((field: ShortcutField, shortcut: string): boolean => {
    const taken = SHORTCUT_FIELDS.find((other) =>
      other !== field && normalizedShortcut(settingsRef.current[other]).toLowerCase() === shortcut.toLowerCase());
    if (taken) notify('warn', say('msg.shortcutTaken', { shortcut, action: say(SHORTCUT_LABELS[taken]) }));
    return taken !== undefined;
  }, [notify, say]);

  // Shortcut recording. Key presses are intercepted in the capture phase so nothing else handles them.
  useEffect(() => {
    if (!recordingShortcut) return undefined;
    const onKeyDown = (event: KeyboardEvent) => {
      event.preventDefault();
      event.stopPropagation();
      if (event.key === 'Escape') {
        setRecordingShortcut(null);
        return;
      }
      const next = shortcutFromKeyboardEvent(event, EDITOR_SHORTCUT_FIELDS.includes(recordingShortcut));
      if (!next) {
        if (!['Alt', 'Control', 'Shift', 'Meta'].includes(event.key)) notify('info', say('msg.shortcutModifier'));
        return;
      }
      if (shortcutTaken(recordingShortcut, next)) return;
      updateSettings({ [recordingShortcut]: next });
      notify('ok', say('msg.shortcutSet', { action: say(SHORTCUT_LABELS[recordingShortcut]), shortcut: next }));
      setRecordingShortcut(null);
    };
    // The global shortcuts are suspended meanwhile, so never leave the window in this state.
    const onBlur = () => setRecordingShortcut(null);
    window.addEventListener('keydown', onKeyDown, true);
    window.addEventListener('blur', onBlur);
    return () => {
      window.removeEventListener('keydown', onKeyDown, true);
      window.removeEventListener('blur', onBlur);
    };
  }, [notify, recordingShortcut, say, shortcutTaken, updateSettings]);

  const resetShortcut = useCallback((field: ShortcutField) => {
    const shortcut = SHORTCUT_DEFAULTS[field];
    if (!shortcutTaken(field, normalizedShortcut(shortcut))) updateSettings({ [field]: shortcut });
  }, [shortcutTaken, updateSettings]);

  // --- Actions on a capture ---
  const copyItem = useCallback(async (item: LibraryItem) => {
    if (isVideo(item)) {
      // Recordings are copied as a file, so they paste into chat apps, mail or a folder like a file
      // copied in Explorer.
      if (!item.fileExists || !item.filePath) {
        notify('warn', say('msg.noVideoFile'));
        return;
      }
      try {
        await invoke('copy_file_to_clipboard', { path: item.filePath });
        notify('ok', say('msg.videoCopied'));
      } catch (error) {
        notify('warn', say('msg.error', { reason: problem(error) }));
      }
      return;
    }
    try {
      const current = latestRef.current;
      if (current?.item.id === item.id && current.pngBase64) await invoke('copy_png_to_clipboard', { pngBase64: current.pngBase64 });
      else await invoke('library_copy_image', { id: item.id });
      notify('ok', say('msg.copied'));
    } catch (error) {
      notify('warn', say('msg.error', { reason: problem(error) }));
    }
  }, [notify, problem, say]);

  const openEditor = useCallback(async (item: LibraryItem) => {
    if (isVideo(item)) {
      if (!item.fileExists || !item.filePath) {
        notify('warn', say('msg.noVideoFile'));
        return;
      }
      setEditingVideo(item);
      return;
    }
    try {
      // Load the full image rather than the thumbnail, since saving can overwrite the capture file.
      setEditing({ item, imageBase64: await pngFor(item) });
    } catch (error) {
      notify('warn', say('msg.error', { reason: problem(error) }));
    }
  }, [notify, pngFor, problem, say]);

  const saveEdited = useCallback(async ({ pngBase64, replace }: AnnotationSavePayload) => {
    if (!editing) return;
    const base = toCaptureMeta(editing.item);
    const now = new Date();
    // The image changed, so its recognized text and the links to uploaded copies are cleared.
    const fresh: CaptureMeta = {
      ...base,
      edited: true,
      // It is saved as a PNG, even when the original had been compressed into a JPEG.
      mimeType: 'image/png',
      sourceName: base.sourceName?.replace(/\.[a-z0-9]+$/i, '.png'),
      compressed: undefined,
      ocrText: undefined,
      ocrState: undefined,
      ...CLEARED_UPLOAD_LINKS,
    };
    const meta: CaptureMeta = replace
      ? fresh
      : { ...fresh, id: captureId(now), capturedAt: now.toISOString(), sourceName: captureFileName(now, fresh) };
    await track(() => ingestImage(pngBase64, meta, { replace, onSaved: () => setEditing(null) }));
  }, [editing, ingestImage, track]);

  const saveItemAs = useCallback(async (item: LibraryItem) => {
    const suggestedFilename = captureSourceName(item);
    try {
      const fromFile = item.fileExists && item.filePath;
      const saved = await invoke<{ filePath: string } | null>('save_capture_as', {
        suggestedFilename,
        pngBase64: fromFile || isVideo(item) ? null : await pngFor(item),
        sourcePath: fromFile ? item.filePath : null,
      });
      if (saved) notify('ok', say('msg.savedTo', { path: saved.filePath }));
    } catch (error) {
      notify('warn', say('msg.error', { reason: problem(error) }));
    }
  }, [notify, pngFor, problem, say]);

  const revealItem = useCallback((item: LibraryItem) => {
    if (!item.filePath) return;
    invoke('reveal_in_folder', { path: item.filePath }).catch((error) =>
      notify('warn', say('msg.openFailed', { reason: problem(error) })));
  }, [notify, problem, say]);

  const openOnline = useCallback((item: CaptureMeta) => {
    const url = onlineUrl(item);
    if (url) void openUrl(url).catch((error) => notify('warn', say('msg.openFailed', { reason: problem(error) })));
  }, [notify, problem, say]);

  const openLink = useCallback((url: string) => {
    void openUrl(url).catch((error) => notify('warn', say('msg.openFailed', { reason: problem(error) })));
  }, [notify, problem, say]);

  const exportGif = useCallback(async (item: LibraryItem) => {
    if (!isVideo(item) || !item.filePath) return;
    if ((item.durationMs || 0) > GIF_EXPORT_MAX_DURATION_MS) {
      notify('info', say('msg.gifTooLong'));
      return;
    }
    const slot = notify('busy', say('msg.gifExporting'));
    try {
      const result = await track(() =>
        invoke<{ filePath: string }>('export_video_gif', { sourcePath: item.filePath, durationMs: item.durationMs || 0 }));
      notify('ok', say('msg.gifExported'), slot);
      void invoke('reveal_in_folder', { path: result.filePath }).catch(() => undefined);
    } catch (error) {
      notify('warn', say('msg.gifFailed', { reason: problem(error) }), slot);
    }
  }, [notify, problem, say, track]);

  const deleteItem = useCallback(async (item: LibraryItem) => {
    try {
      const known = libraryRef.current.some((other) => other.id === item.id);
      if (known) await invoke('library_delete_entry', { id: item.id, deleteFile: true });
      // A recording that could not be saved to the library has no entry there, even once it was sent.
      if (item.filePath) {
        await invoke('delete_capture_file', { path: item.filePath }).catch((error) => {
          if (!known) throw error;
        });
      }
      setLibrary((current) => current.filter((other) => other.id !== item.id));
      setLatest((current) => (current?.item.id === item.id ? null : current));
      // It must not be sent any more either.
      setPending((current) => current.filter((entry) => entry.id !== item.id));
      void invoke('delete_pending_capture', { id: item.id }).catch(() => undefined);
      notify('info', say('msg.deleted'));
    } catch (error) {
      notify('warn', say('msg.error', { reason: problem(error) }));
    }
  }, [notify, problem, say]);

  const copyText = useCallback((text: string) => {
    void navigator.clipboard.writeText(text)
      .then(() => notify('ok', say('msg.textCopied')))
      .catch((error) => notify('warn', say('msg.error', { reason: problem(error) })));
  }, [notify, problem, say]);

  // --- Compression ---
  useEffect(() => {
    if (!isTauri) return undefined;
    const subscription = listen<{ id: string; progress: number }>('compress-progress', (event) => {
      setCompressing((current) =>
        event.payload.id in current ? { ...current, [event.payload.id]: event.payload.progress } : current);
    });
    return () => void subscription.then((unlisten) => unlisten()).catch(() => undefined);
  }, []);

  /**
   * Compresses a capture into a temporary file. The original is only replaced or kept once the result is
   * committed with `keepCompression`, or the file is dropped with `discardCompression`.
   */
  const compressItem = useCallback(async (
    item: LibraryItem,
    level: CompressLevel,
    maxDimension: number | null,
  ): Promise<CompressResult> => {
    const video = isVideo(item);
    if (video) setCompressing((current) => ({ ...current, [item.id]: 0 }));
    try {
      return await invoke<CompressResult>('library_compress', {
        request: { id: item.id, level, maxDimension, durationMs: item.durationMs ?? null, silent: item.hasAudio === false },
      });
    } finally {
      if (video) setCompressing((current) => withoutKey(current, item.id));
    }
  }, []);

  /** Renders the video editor's changes into a temporary file, committed or discarded like a compression. */
  const renderVideoEdit = useCallback(async (item: LibraryItem, request: VideoEditRequest): Promise<CompressResult> => {
    setCompressing((current) => ({ ...current, [item.id]: 0 }));
    try {
      return await invoke<CompressResult>('video_edit_render', { request: { ...request, id: item.id } });
    } finally {
      setCompressing((current) => withoutKey(current, item.id));
    }
  }, []);

  const cancelCompression = useCallback((item: LibraryItem) => {
    void invoke('library_compress_cancel', { id: item.id }).catch(() => undefined);
  }, []);

  const discardCompression = useCallback((result: CompressResult) => {
    void invoke('library_compress_discard', { tempPath: result.tempPath, thumbPath: result.thumbPath ?? null }).catch(() => undefined);
  }, []);

  /**
   * Commits a compression or video edit result, replacing the original or adding a copy next to it.
   * Returns the resulting library item, or null when the commit fails.
   */
  const keepCompression = useCallback(async (
    item: LibraryItem,
    result: CompressResult,
    asCopy: boolean,
    options: { suffix?: string; patch?: Partial<CaptureMeta>; message?: MessageKey } = {},
  ): Promise<LibraryItem | null> => {
    const suffix = options.suffix ?? '-compressed';
    const extension = result.extension.toLowerCase();
    const mimeType = extension === 'mp4' ? 'video/mp4' : extension === 'jpg' ? 'image/jpeg' : 'image/png';
    const base = toCaptureMeta(item);
    const baseName = captureSourceName(base).replace(/\.[a-z0-9]+$/i, '');
    const id = asCopy ? captureId() : item.id;
    const meta: CaptureMeta = {
      ...base,
      id,
      mimeType,
      width: result.width,
      height: result.height,
      sourceName: `${baseName}${asCopy ? suffix : ''}.${extension}`,
      // The video editor passes its own patch and keeps the existing `compressed` flag.
      compressed: options.patch ? base.compressed : true,
      compressedFrom: asCopy ? item.id : base.compressedFrom,
      ...options.patch,
      // A copy or an edited video is not what was uploaded.
      ...(asCopy || options.patch?.edited ? CLEARED_UPLOAD_LINKS : {}),
    };
    try {
      const record = await invoke<LibraryRecord>('library_compress_commit', {
        request: {
          id: item.id,
          tempPath: result.tempPath,
          newId: asCopy ? id : null,
          metadataJson: JSON.stringify(meta),
          suffix,
          thumbPath: result.thumbPath ?? null,
        },
      });
      const next = { ...(toLibraryItem(record) ?? { ...meta, fileExists: true, fileSize: result.size }), rev: Date.now() };
      // The in-memory PNG is the old image. Drop it so the new file is read from disk.
      if (!asCopy && latestRef.current?.item.id === item.id) {
        latestRef.current = { item: next };
        setLatest({ item: next });
      }
      upsertItem(next);
      notify('ok', say(options.message ?? 'msg.compressed', {
        from: fileSizeLabel(result.originalSize, languageRef.current),
        to: fileSizeLabel(result.size, languageRef.current),
      }));
      return next;
    } catch (error) {
      notify('warn', say('msg.error', { reason: problem(error) }));
      return null;
    }
  }, [notify, problem, say, upsertItem]);

  // --- Derived state ---
  const captureBusy = busy === 'area' || busy === 'displays' || !!busy?.startsWith('screen-') || !!busy?.startsWith('record-') || !!recording;
  const queue = useMemo(() => pending.filter((entry) => !uploading.includes(entry.id)), [pending, uploading]);
  // Before the first capture of the session, the capture view shows the newest library item.
  const shown: Latest | null = latest ?? (library[0] ? { item: library[0] } : null);
  const ready = serviceReady(settings.destination);

  return {
    settings,
    updateSettings,
    libraryConfig,
    library,
    libraryLoaded,
    latest: shown,
    captureCount,
    pending,
    uploading,
    /** Uploads that wait for the person, without those being sent. */
    queue,
    transferring: jobs > 0 || uploading.length > 0 || Object.keys(compressing).length > 0,
    busy,
    linking,
    importing,
    captureBusy,
    picker,
    closePicker,
    pickDisplay,
    toasts,
    dismissToast,
    editing,
    editingVideo,
    closeVideoEditor: () => setEditingVideo(null),
    renderVideoEdit,
    closeEditor: () => setEditing(null),
    immersive,
    setImmersive,
    recordingShortcut,
    setRecordingShortcut,
    resetShortcut,
    refusedShortcuts,
    indexing,
    reading,
    device,
    googleDrive,
    discord,
    discordPairing,
    destinationReady: ready,
    serviceReady,
    // Captures
    startAreaCapture,
    startAreaRecording,
    startScreen,
    // Capture actions
    copyItem,
    compressItem,
    cancelCompression,
    discardCompression,
    keepCompression,
    compressing,
    openEditor,
    saveEdited,
    saveItemAs,
    revealItem,
    openOnline,
    openLink,
    exportGif,
    deleteItem,
    readItemText,
    copyText,
    // Upload queue
    retryPending,
    retryAllPending,
    removePending,
    // Storage
    pickLibraryFolder,
    setLibraryFolder,
    openLibraryFolder,
    importDendro,
    // Services
    cancelLinking,
    linkGoogleDrive,
    unlinkGoogleDrive,
    pairDiscord,
    unpairDiscord,
    pairDendro,
    unpairDendro,
  };
};

export type Controller = ReturnType<typeof useController>;
