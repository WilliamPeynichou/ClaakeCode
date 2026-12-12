import { language } from "./i18n";

export const locale = () => (language() === "fr" ? "fr-FR" : "en-US");
export const compact = (n: number) => new Intl.NumberFormat(locale(), { notation: "compact", maximumFractionDigits: 1 }).format(n);
export const usd = (n: number) => new Intl.NumberFormat(locale(), { style: "currency", currency: "USD", maximumFractionDigits: n < 10 ? 2 : 0 }).format(n);
export const clock = (ms: number) => new Date(ms).toLocaleString(locale(), { weekday: "short", hour: "2-digit", minute: "2-digit" });
export const percent = (n: number) => `${Math.round(n)} %`;
export function duration(ms: number) {
  const minutes = Math.max(0, Math.round(ms / 60_000));
  const days = Math.floor(minutes / 1440), hours = Math.floor((minutes % 1440) / 60), rest = minutes % 60;
  if (days) return `${days} ${language() === "fr" ? "j" : "d"} ${hours} h`;
  return hours ? `${hours} h ${String(rest).padStart(2, "0")}` : `${rest} min`;
}
