export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let val = bytes;
  for (const unit of units) {
    if (val < 1000 || unit === "TB") {
      return unit === "B" ? `${Math.round(val)} B` : `${val.toFixed(1)} ${unit}`;
    }
    val /= 1000;
  }
  return `${val.toFixed(1)} TB`;
}

export function formatTime(epochSecs: number): string {
  if (!epochSecs || !Number.isFinite(epochSecs)) return "--:--:--";
  const d = new Date(epochSecs * 1000);
  return d.toLocaleTimeString([], {
    hour12: false,
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}
