/** Logs how long a step took, in development only. */
export function timed<T>(label: string, work: () => T): T {
  if (!import.meta.env.DEV) return work();
  const start = performance.now();
  const result = work();
  console.debug(`[perf] ${label} ${(performance.now() - start).toFixed(1)} ms`);
  return result;
}
