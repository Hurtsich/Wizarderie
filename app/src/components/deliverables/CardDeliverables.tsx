import { useDeliverables } from '../../api/hooks';
import { t } from '../../i18n';
import { DeliveredFile } from './DeliveredFile';

/** What this card delivered, on its sheet; nothing is drawn for a card that delivered nothing. */
export function CardDeliverables({ project, card }: { project: string; card: number }) {
  const { data: items = [] } = useDeliverables(project, true);
  const files = items.filter((item) => item.card_id === card);
  if (files.length === 0) return null;
  return (
    <section data-card-deliverables className="flex flex-col gap-2">
      <h3 className="text-xs font-semibold uppercase" style={{ color: 'var(--wz-text-muted)' }}>
        {t('nav.deliverables')}
      </h3>
      <ul className="flex flex-col gap-2 text-xs">
        {files.map((file) => (
          <li key={file.id} data-deliverable={file.id} className="flex min-w-0 flex-col gap-0.5">
            <DeliveredFile file={file} />
            <span style={{ color: 'var(--wz-text-muted)', overflowWrap: 'anywhere' }}>
              {[
                `${file.domain}/${file.element}`,
                file.replaced_at != null ? t('deliverables.old') : null,
                file.what,
              ]
                .filter(Boolean)
                .join(' · ')}
            </span>
          </li>
        ))}
      </ul>
    </section>
  );
}
