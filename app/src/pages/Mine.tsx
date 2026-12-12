import type { Actor } from '../api/types';
import { Board } from './Board';

/** The user's board: the board's page on the cards the user holds, in every project. */
export function Mine({ actor }: { actor: Actor }) {
  return <Board actor={actor} scope="mine" />;
}
