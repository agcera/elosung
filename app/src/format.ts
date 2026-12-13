// Formatting is done by hand rather than with Intl: Intl support for the `rw` locale
// varies by JavaScript engine, and the business uses the same RWF/dd-mm-yyyy style in both languages.

/** API decimals arrive as strings. `1234567.5` → `1,234,567.50`; whole amounts drop decimals. */
export function money(value: string | number | null | undefined): string {
  if (value === null || value === undefined || value === '') return '—';
  const n = typeof value === 'number' ? value : Number(value);
  if (!Number.isFinite(n)) return String(value);
  const neg = n < 0;
  const fixed = Math.abs(n).toFixed(2);
  const [whole, frac] = fixed.split('.');
  const grouped = whole.replace(/\B(?=(\d{3})+(?!\d))/g, ',');
  const out = frac === '00' ? grouped : `${grouped}.${frac}`;
  return neg ? `-${out}` : out;
}

/** Quantities without trailing zeros: `12.500` → `12.5`. */
export function qty(value: string | number | null | undefined): string {
  if (value === null || value === undefined || value === '') return '—';
  const n = Number(value);
  return Number.isFinite(n) ? String(n) : String(value);
}

const KIGALI_OFFSET_MS = 2 * 60 * 60 * 1000;

function kigali(iso: string | Date): Date {
  const d = typeof iso === 'string' ? new Date(iso) : iso;
  return new Date(d.getTime() + KIGALI_OFFSET_MS);
}

const pad = (n: number) => String(n).padStart(2, '0');

/** dd/mm/yyyy in Kigali time (UTC+2 all year). */
export function date(iso: string | Date | null | undefined): string {
  if (!iso) return '—';
  const d = kigali(iso);
  return `${pad(d.getUTCDate())}/${pad(d.getUTCMonth() + 1)}/${d.getUTCFullYear()}`;
}

/** dd/mm/yyyy hh:mm in Kigali time. */
export function dateTime(iso: string | Date | null | undefined): string {
  if (!iso) return '—';
  const d = kigali(iso);
  return `${date(iso)} ${pad(d.getUTCHours())}:${pad(d.getUTCMinutes())}`;
}
