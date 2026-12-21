// A host override wins over the OS. Only the two known colour schemes cross the bridge.
export function bindTheme(host, apply, system = matchMedia('(prefers-color-scheme: dark)')) {
  let override;
  const refresh = () => apply(override ?? (system.matches ? 'dark' : 'light'));
  const receive = (value) => {
    if (value !== 'dark' && value !== 'light') return;
    override = value;
    refresh();
  };
  system.addEventListener('change', refresh);
  const unsubscribe = host?.(receive);
  refresh();
  return () => {
    system.removeEventListener('change', refresh);
    unsubscribe?.();
  };
}
