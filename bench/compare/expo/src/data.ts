// The same data as in ../../uxide/src/lib.rs.
import { pictures } from './pictures';

export const STRIP = '#0F766E';
export const SECONDARY = '#6B7280';

const FIRST = [
  'Ada', 'Alan', 'Barbara', 'Carl', 'Donald', 'Edsger', 'Frances', 'Grace', 'Hedy', 'Ivan', 'Joan', 'Katherine',
  'Linus', 'Margaret', 'Niklaus', 'Olga', 'Peter', 'Radia', 'Shafi', 'Tim',
];
const LAST = [
  'Allen', 'Baker', 'Clark', 'Dijkstra', 'Evans', 'Fisher', 'Garcia', 'Hopper', 'Ito', 'Johnson', 'Kowalska',
  'Lopez', 'Meyer', 'Novak', 'Olsen', 'Perlman', 'Quinn', 'Rossi', 'Santos', 'Turing', 'Ueda', 'Vogel', 'Wirth',
  'Young', 'Zhang',
];

export type Person = { id: number; name: string; order: string; amount: string; picture: number };

export const people: Person[] = Array.from({ length: 1000 }, (_, index) => ({
  id: index,
  name: `${FIRST[index % FIRST.length]} ${LAST[(index * 7) % LAST.length]}`,
  order: `Order ${index + 1}`,
  amount: `$${5 + ((index * 37) % 495)}.${String((index * 13) % 100).padStart(2, '0')}`,
  picture: pictures[index % pictures.length],
}));

/** What was sold on each of 60 days. */
export const sales = Array.from({ length: 60 }, (_, day) => 40 + ((day * 17) % 23) + day * 0.8);

export const months = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'].map(
  (name, index) => ({ name, share: (30 + ((index * 29) % 70)) / 100 }),
);
