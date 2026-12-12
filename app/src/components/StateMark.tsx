/**
 * The shape beside a state's word (DESIGN.md): a state is a colour, a word and a shape, so that it is never read by
 * its colour alone. Drawn by clipping a square of `currentColor`: no image, no text in the markup, so a screen
 * reader hears the word only.
 */
export type StateShape = 'circle' | 'bars' | 'diamond' | 'check' | 'cross' | 'square';

const CLIP: Record<StateShape, string> = {
  circle: 'circle(50%)',
  bars: 'polygon(0 0, 36% 0, 36% 100%, 0 100%, 0 0, 64% 0, 100% 0, 100% 100%, 64% 100%, 64% 0)',
  diamond: 'polygon(50% 0, 100% 50%, 50% 100%, 0 50%)',
  check: 'polygon(0 55%, 14% 40%, 38% 62%, 86% 8%, 100% 24%, 38% 92%)',
  cross: 'polygon(14% 0, 50% 36%, 86% 0, 100% 14%, 64% 50%, 100% 86%, 86% 100%, 50% 64%, 14% 100%, 0 86%, 36% 50%, 0 14%)',
  square: 'inset(8%)',
};

export function StateMark({ shape }: { shape: StateShape }) {
  return (
    <span
      aria-hidden="true"
      data-shape={shape}
      className="mr-1 inline-block align-baseline"
      style={{ width: '0.6em', height: '0.6em', backgroundColor: 'currentColor', clipPath: CLIP[shape] }}
    />
  );
}
