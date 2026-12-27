export function durationStr(diffMs: number) {
  if (!Number.isFinite(diffMs) || diffMs <= 0) return null;
  const hours = Math.floor(diffMs / (1000 * 60 * 60));
  const minutes = Math.floor((diffMs % (1000 * 60 * 60)) / (1000 * 60));
  const pad = (n: number) => String(n).padStart(2, "0");
  if (hours > 24) return `${Math.floor(hours / 24)}d${pad(hours % 24)}h`;
  if (hours > 0) return `${hours}h${pad(minutes)}m`;
  return `${minutes}m`;
}
