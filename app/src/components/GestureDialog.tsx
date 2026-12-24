import { useState, type FormEvent } from 'react';
import { useMutation, useQueryClient } from '@tanstack/react-query';
import { api } from '../api/client';
import type { Card, NewGesture } from '../api/types';
import { t } from '../i18n';
import { useModalDialog } from './dialog';

interface GestureDialogProps {
  /** The asking card: the gesture is asked from it, in its project. */
  card: number;
  onClose: () => void;
}

const FIELD_STYLE = {
  backgroundColor: 'var(--wz-bg)',
  color: 'var(--wz-text)',
  border: '1px solid var(--wz-border)',
  borderRadius: 'var(--wz-radius)',
} as const;

/** Asks the user for something only a human can do: a card assigned to them, which the asking card may wait for. */
export function GestureDialog({ card, onClose }: GestureDialogProps) {
  const qc = useQueryClient();
  const { dialogRef, onKeyDown } = useModalDialog(true, onClose);
  const [title, setTitle] = useState('');
  const [description, setDescription] = useState('');
  const [freeze, setFreeze] = useState(true);
  const [failure, setFailure] = useState<string | null>(null);

  const ask = useMutation({
    mutationFn: (body: NewGesture) => api<Card>('POST', `/api/cards/${card}/gestures`, body),
    onSuccess: () => {
      // The gesture is a new card, and the asking card may now be frozen.
      void qc.invalidateQueries({ queryKey: ['cards'] });
      void qc.invalidateQueries({ queryKey: ['card', card] });
      void qc.invalidateQueries({ queryKey: ['home'] });
    },
  });

  const ready = title.trim() !== '' && description.trim() !== '';

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if (!ready || ask.isPending) return;
    setFailure(null);
    try {
      await ask.mutateAsync({ title: title.trim(), description, freeze });
      onClose();
    } catch (err) {
      setFailure(err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <div
      className="fixed inset-0 z-40 flex items-center justify-center p-4"
      style={{ backgroundColor: 'var(--wz-overlay)' }}
    >
      <div
        ref={dialogRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby="gesture-dialog-title"
        onKeyDown={onKeyDown}
        className="max-h-full w-full max-w-lg overflow-y-auto p-5"
        style={{
          backgroundColor: 'var(--wz-surface)',
          color: 'var(--wz-text)',
          border: '1px solid var(--wz-border)',
          borderRadius: 'var(--wz-radius-lg)',
          boxShadow: 'var(--wz-shadow-md)',
        }}
      >
        <div className="mb-4 flex items-center justify-between gap-3">
          <h2 id="gesture-dialog-title" className="text-base font-semibold">
            {t('gesture.title')}
          </h2>
          <button
            type="button"
            onClick={onClose}
            className="cursor-pointer text-xs underline"
            style={{ color: 'var(--wz-text-muted)' }}
          >
            {t('panel.close')}
          </button>
        </div>

        <form onSubmit={(e) => void submit(e)} className="flex flex-col gap-3">
          <label className="flex flex-col gap-1 text-xs font-medium">
            <span>{t('gesture.titleLabel')}</span>
            <input
              type="text"
              data-autofocus
              value={title}
              maxLength={300}
              onChange={(e) => setTitle(e.target.value)}
              placeholder={t('gesture.titlePlaceholder')}
              className="px-2.5 py-1.5 text-sm font-normal"
              style={FIELD_STYLE}
            />
          </label>

          <label className="flex flex-col gap-1 text-xs font-medium">
            <span>{t('gesture.descriptionLabel')}</span>
            <textarea
              rows={6}
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              placeholder={t('gesture.descriptionPlaceholder')}
              className="px-2.5 py-1.5 text-sm font-normal"
              style={FIELD_STYLE}
            />
          </label>

          <label className="flex items-center gap-2 text-xs">
            <input type="checkbox" checked={freeze} onChange={(e) => setFreeze(e.target.checked)} />
            <span>{t('gesture.freeze')}</span>
          </label>

          {failure ? (
            <p
              role="alert"
              className="text-xs"
              style={{ color: 'var(--wz-danger)', overflowWrap: 'anywhere' }}
            >
              {failure}
            </p>
          ) : null}

          <div className="flex justify-end">
            <button
              type="submit"
              disabled={!ready || ask.isPending}
              className="cursor-pointer px-3 py-1.5 text-xs font-semibold disabled:cursor-not-allowed disabled:opacity-50"
              style={{
                backgroundColor: 'var(--wz-accent)',
                color: 'var(--wz-text-inverse)',
                borderRadius: 'var(--wz-radius)',
              }}
            >
              {t('gesture.submit')}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
