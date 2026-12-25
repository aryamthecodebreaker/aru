/** Do two flat records say the same? A refresh brings new objects for the same
 *  mail and transactions, so asking if they are one object isn't enough. */
export function sameFields<T extends object>(a: T, b: T): boolean {
  if (a === b) return true;
  const keys = Object.keys(a) as (keyof T)[];
  return keys.length === Object.keys(b).length && keys.every((k) => Object.is(a[k], b[k]));
}
