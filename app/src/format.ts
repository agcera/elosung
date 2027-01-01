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

const UNITS = [
  { size: 1e12, suffix: 'T' },
  { size: 1e9, suffix: 'B' },
  { size: 1e6, suffix: 'M' },
  { size: 1e3, suffix: 'K' },
];

/** Three significant digits: 1.51, 15.1, 151. */
function sig3(x: number): number {
  const dp = x < 10 ? 2 : x < 100 ? 1 : 0;
  return Number(x.toFixed(dp));
}

/**
 * Short form for tight spaces: below `from` the exact value (`exact`), from there on K, M, B, T with
 * three significant digits, e.g. `1,511,000` → `1.51M`. Past 999T the T count is grouped (`1,250T`).
 */
export function compact(
  value: string | number | null | undefined,
  from = 1e6,
  exact: (v: string | number | null | undefined) => string = money,
): string {
  if (value === null || value === undefined || value === '') return '—';
  const n = typeof value === 'number' ? value : Number(value);
  if (!Number.isFinite(n) || Math.abs(n) < Math.max(from, 1e3)) return exact(value);
  const abs = Math.abs(n);
  let i = UNITS.findIndex((u) => abs >= u.size);
  let r = sig3(abs / UNITS[i].size);
  if (r >= 1000 && i > 0) {
    i -= 1;
    r = sig3(abs / UNITS[i].size);
  }
  const text = r >= 1000 ? String(Math.round(r)).replace(/\B(?=(\d{3})+(?!\d))/g, ',') : String(r);
  return `${n < 0 ? '-' : ''}${text}${UNITS[i].suffix}`;
}

/** Money for lists, tiles and summaries: exact below `from` (default one million). */
export const moneyShort = (value: string | number | null | undefined, from = 1e6) => compact(value, from, money);

/** Quantities and counts for lists and tiles: exact below `from` (default one million). */
export const qtyShort = (value: string | number | null | undefined, from = 1e6) => compact(value, from, qty);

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

/** hh:mm:ss in Kigali time. */
export function clock(iso: string | Date): string {
  const d = kigali(iso);
  return `${pad(d.getUTCHours())}:${pad(d.getUTCMinutes())}:${pad(d.getUTCSeconds())}`;
}

/** dd/mm/yyyy hh:mm in Kigali time. */
export function dateTime(iso: string | Date | null | undefined): string {
  if (!iso) return '—';
  const d = kigali(iso);
  return `${date(iso)} ${pad(d.getUTCHours())}:${pad(d.getUTCMinutes())}`;
}
