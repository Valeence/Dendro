// The native side gives its reasons in English. The ones a user can meet are told in the interface language.
import { translate } from './i18n';
import type { MessageKey } from './locales/en';
import type { Language } from './types';
import { errorMessage } from './util';

/** How each known reason starts. */
const KNOWN: Array<[start: string, text: MessageKey]> = [
  ['Capture file no longer exists', 'err.fileGone'],
  ['The video file is not on this computer', 'msg.noVideoFile'],
  ['Could not encode the edited image', 'editor.err.encode'],
  ['The display sent no picture to record', 'err.noPicture'],
  ['Windows capture error: Frame handler error: Selected video region is outside the captured display', 'err.regionOutside'],
  ['FFmpeg is missing', 'err.ffmpegStart'],
  ['Could not start FFmpeg', 'err.ffmpegStart'],
  ['FFmpeg could not process', 'err.ffmpegFailed'],
  ['Google Drive linking timed out', 'drive.err.timeout'],
  ['Google OAuth failed: access_denied', 'drive.err.denied'],
  ['Google sign-in failed: invalid_client', 'drive.err.credentials'],
  ['Google sign-in failed: unauthorized_client', 'drive.err.credentials'],
  ['Google Drive is not linked', 'drive.err.unlinked'],
  ['Google Drive folder lookup failed: Google Drive API has not been used', 'drive.err.api'],
  ["Google Drive capture upload failed: The user's Drive storage quota", 'drive.err.full'],
  ['Google Drive capture upload failed: The user has exceeded their Drive storage', 'drive.err.full'],
  ['Could not reach Google', 'drive.err.unreachable'],
  ['Could not reach Discord', 'discord.err.timeout'],
  ['The Discord bot token looks invalid', 'discord.err.token'],
  ['Discord rejected the bot token', 'discord.err.token'],
  ['The bot is not in any Discord server', 'discord.err.noServer'],
  ['Could not find a #dendrocapture-pairing', 'discord.err.channel'],
  ['Discord could not find that channel', 'discord.err.channel'],
  ['Discord pairing channel lookup failed: Invalid Form Body', 'discord.err.channel'],
  ['The pairing channel ID must point', 'discord.err.channel'],
  ['Discord denied access', 'discord.err.access'],
  ['Discord refused the DM', 'discord.err.dm'],
  ['Discord rate limited', 'discord.err.rate'],
  ['The file is larger than Discord accepts', 'discord.help.size'],
  ['Discord pairing timed out after 5 minutes. A message was posted', 'discord.help.intent'],
  ['Discord pairing timed out after 5 minutes. No member messages', 'discord.err.noMessage'],
  ['Discord pairing timed out', 'discord.err.pairTimeout'],
];

/** The reason of a failure, translated when it is a known one. */
export const problemText = (error: unknown, language: Language): string => {
  const reason = errorMessage(error);
  const known = KNOWN.find(([start]) => reason.startsWith(start));
  return known ? translate(language, known[1]) : reason;
};
