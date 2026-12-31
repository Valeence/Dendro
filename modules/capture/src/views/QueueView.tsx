// Uploads that failed and are waiting to be retried.
import React from 'react';
import type { Controller } from '../controller';
import { IconCheck, IconClose, IconImage, IconRetry, IconVideo } from '@dendro/components/icons';
import { BusyCube, Button, IconButton } from '@dendro/components/ui';
import { relativeTime, useI18n } from '../lib/i18n';
import type { MessageKey } from '../lib/locales/en';
import { fileUrl } from '../lib/native';
import { problemText } from '../lib/problems';
import { captureName, isVideo } from '../lib/util';

export const QueueView = ({ ctrl }: { ctrl: Controller }) => {
  const { t, language } = useI18n();
  // Those being sent stay in the list until they are gone.
  const { pending, uploading } = ctrl;
  return (
    <section className="dc-queue">
      <header className="dc-queue__head">
        <div>
          <h1>{t('queue.title')}</h1>
          <p>{t('queue.lead')}</p>
        </div>
        <Button icon={<IconRetry size={14} />} disabled={pending.length === 0 || uploading.length > 0} onClick={() => void ctrl.retryAllPending()}>
          {t('queue.retryAll')}
        </Button>
      </header>
      {pending.length === 0 ? (
        <div className="dc-blank">
          <IconCheck size={26} />
          <h2>{t('queue.empty.title')}</h2>
          <p>{t('queue.empty.lead')}</p>
        </div>
      ) : (
        <ol className="dc-queue__list">
          {pending.map((entry, index) => {
            const thumb = fileUrl(ctrl.library.find((item) => item.id === entry.id)?.thumbPath);
            const video = isVideo(entry);
            const sending = uploading.includes(entry.id);
            return (
              <li key={`${entry.id}-${entry.destination}`} style={{ '--i': index } as React.CSSProperties}>
                <span className="dc-mono">{String(index + 1).padStart(2, '0')}</span>
                <span className="dc-queue__thumb">
                  {thumb ? <img src={thumb} alt="" /> : video ? <IconVideo size={16} /> : <IconImage size={16} />}
                </span>
                <span className="dc-queue__copy">
                  <strong>{captureName(entry, t(video ? 'capture.kind.video' : (`capture.mode.${entry.mode}` as MessageKey)))}</strong>
                  <small>
                    {t(`dest.${entry.destination}` as MessageKey)} · {relativeTime(entry.capturedAt, language)}
                    {entry.error && !sending ? ` · ${problemText(entry.error, language)}` : ''}
                  </small>
                </span>
                <IconButton
                  label={t(sending ? 'queue.sending' : 'common.retry')}
                  disabled={sending || !ctrl.serviceReady(entry.destination)}
                  onClick={() => void ctrl.retryPending(entry)}
                >
                  {sending ? <BusyCube /> : <IconRetry />}
                </IconButton>
                <IconButton label={t('queue.remove')} disabled={sending} onClick={() => ctrl.removePending(entry)}>
                  <IconClose />
                </IconButton>
              </li>
            );
          })}
        </ol>
      )}
    </section>
  );
};
