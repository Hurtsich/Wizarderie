import type { CSSProperties } from 'react';

/** The frame of a block of the home page: one that holds nothing draws none, and leaves the eye to the others. */
export function blockStyle(quiet: boolean): CSSProperties {
  return {
    backgroundColor: quiet ? 'transparent' : 'var(--wz-surface)',
    border: `1px solid ${quiet ? 'transparent' : 'var(--wz-border)'}`,
    borderRadius: 'var(--wz-radius-lg)',
  };
}
