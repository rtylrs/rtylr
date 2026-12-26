export function elapsed(start: number, end: number, language: string): string {
  const seconds = Math.floor((end - start) / 1000);
  if (!Number.isFinite(seconds) || seconds < 0) return '—';
  const unit = (value: number, name: string) =>
    new Intl.NumberFormat(language, { style: 'unit', unit: name, unitDisplay: 'short' }).format(
      value
    );
  if (seconds < 60) return unit(seconds, 'second');
  const minutes = Math.floor(seconds / 60);
  if (minutes >= 60 && /^en(?:-|$)/i.test(language)) {
    const hours = `${Math.floor(minutes / 60)}h`;
    return minutes % 60 ? `${hours} ${minutes % 60}m` : hours;
  }
  return [
    minutes >= 60 && unit(Math.floor(minutes / 60), 'hour'),
    minutes % 60 && unit(minutes % 60, 'minute'),
  ]
    .filter(Boolean)
    .join(' ');
}
