/** The last answers of recent reads, so a view opened again shows them at once
 *  while it refreshes. In memory only: it goes when the window does. */
export type Cache<T> = { get: (key: string) => T | undefined; set: (key: string, value: T) => void };

/** Keeps the `max` most recently used entries. */
export function createCache<T>(max: number): Cache<T> {
  const items = new Map<string, T>();
  const put = (key: string, value: T) => {
    items.delete(key);
    items.set(key, value);
  };
  return {
    get(key) {
      const value = items.get(key);
      if (value !== undefined) put(key, value);
      return value;
    },
    set(key, value) {
      put(key, value);
      if (items.size > max) items.delete(items.keys().next().value!);
    },
  };
}
