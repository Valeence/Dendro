import manifest from '../../module.json';

export const APP_VERSION = manifest.version;

export const SETTINGS_KEY = 'dendro-capture:settings';
export const DEVICE_KEY = 'dendro-capture:device';
export const PENDING_KEY = 'dendro-capture:pending';

/** Upload chunk size for the Dendro Studios API when the server does not specify one. */
export const CHUNK_SIZE = 8 * 1024 * 1024;
export const VIDEO_FRAME_RATE = 30;
export const MAX_VIDEO_DURATION_SECONDS = 120;
export const GIF_EXPORT_MAX_DURATION_MS = 15_000;
/** Discord limits bot attachments to 10 MiB. The lower value leaves room for the request envelope. */
export const DISCORD_MAX_UPLOAD_BYTES = 10_000_000;

export const DEFAULT_AREA_SHORTCUT = 'Ctrl+Alt+C';
export const DEFAULT_FULLSCREEN_SHORTCUT = 'Alt+Shift+5';
export const DEFAULT_VIDEO_AREA_SHORTCUT = 'Ctrl+Alt+V';
export const DEFAULT_VIDEO_FULLSCREEN_SHORTCUT = 'Alt+Shift+6';
/** Undo and redo apply inside the image and video editors only and are not registered globally. */
export const DEFAULT_UNDO_SHORTCUT = 'Ctrl+Z';
export const DEFAULT_REDO_SHORTCUT = 'Ctrl+Y';

export const DEFAULT_API_BASE_URL = 'https://api.dendrostudios.com/api';
export const DENDRO_WEBSITE_URL = 'https://dendrostudios.com';
export const DENDRO_CAPTURES_URL = 'https://dendrostudios.com/admin/?tab=toolkit&tool=captures';
export const GOOGLE_DRIVE_API_CONSOLE_URL = 'https://console.cloud.google.com/apis/library/drive.googleapis.com';
/** Google's Personal mode needs no review, and its links do not end after 7 days as in test mode. */
export const GOOGLE_PERSONAL_MODE_URL = 'https://console.cloud.google.com/auth/overview/personal?clientType=desktop';
export const GOOGLE_PERSONAL_MODE_DOCS_URL = 'https://support.google.com/cloud/answer/15544987#personal-mode-onboarding';
export const DISCORD_DEVELOPER_PORTAL_URL = 'https://discord.com/developers/applications';
export const DISCORD_PAIRING_CHANNEL = 'dendrocapture-pairing';
