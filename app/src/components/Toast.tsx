import { t } from '../i18n';

export interface ToastMessage {
  id: number;
  text: string;
  tone: 'error' | 'info';
}

interface ToastProps {
  messages: ToastMessage[];
  onDismiss: (id: number) => void;
}

export function Toast({ messages, onDismiss }: ToastProps) {
  if (messages.length === 0) return null;

  return (
    <div
      className="fixed right-4 bottom-4 z-50 flex max-w-md flex-col gap-2"
      aria-live="polite"
    >
      {messages.map((msg) => {
        const isError = msg.tone === 'error';
        return (
          <div
            key={msg.id}
            role={isError ? 'alert' : 'status'}
            className="flex items-start justify-between gap-3 px-3 py-2 text-sm"
            style={{
              backgroundColor: isError ? 'var(--wz-danger-soft)' : 'var(--wz-surface)',
              color: isError ? 'var(--wz-danger)' : 'var(--wz-text)',
              border: `1px solid ${isError ? 'var(--wz-danger)' : 'var(--wz-border-strong)'}`,
              borderRadius: 'var(--wz-radius)',
              boxShadow: 'var(--wz-shadow-md)',
            }}
          >
            <span>{msg.text}</span>
            <button
              type="button"
              onClick={() => onDismiss(msg.id)}
              aria-label={t('toast.dismiss')}
              className="shrink-0 cursor-pointer text-xs font-medium underline"
              style={{ color: 'inherit' }}
            >
              {t('toast.dismiss')}
            </button>
          </div>
        );
      })}
    </div>
  );
}
