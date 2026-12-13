/// <reference types="jest" />
import { date, dateTime, money, moneyShort, qty, qtyShort } from '../format';

describe('money', () => {
  it('groups thousands and drops whole-number decimals', () => {
    expect(money('1234567')).toBe('1,234,567');
    expect(money('1234567.5')).toBe('1,234,567.50');
    expect(money(0)).toBe('0');
    expect(money('-2500.25')).toBe('-2,500.25');
  });

  it('shows a dash for missing values', () => {
    expect(money(null)).toBe('—');
    expect(money('')).toBe('—');
  });
});

describe('qty', () => {
  it('drops trailing zeros from API decimals', () => {
    expect(qty('12.500')).toBe('12.5');
    expect(qty('3.000')).toBe('3');
  });
});

describe('dates in Kigali time', () => {
  it('shifts UTC by two hours across midnight', () => {
    expect(date('2026-12-31T22:30:00Z')).toBe('01/01/2027');
    expect(dateTime('2026-12-12T21:57:00Z')).toBe('12/12/2026 23:57');
  });
});

describe('compact', () => {
  it('keeps exact values below the threshold', () => {
    expect(moneyShort('999999')).toBe('999,999');
    expect(moneyShort('1250.5')).toBe('1,250.50');
    expect(qtyShort(12)).toBe('12');
    expect(moneyShort(null)).toBe('—');
  });

  it('shortens from one million with three significant digits', () => {
    expect(moneyShort('1511000')).toBe('1.51M');
    expect(moneyShort('-391100000')).toBe('-391M');
    expect(moneyShort('15000000')).toBe('15M');
    expect(moneyShort('2500000000')).toBe('2.5B');
    expect(moneyShort('7340000000000')).toBe('7.34T');
    expect(moneyShort('1250000000000000')).toBe('1,250T');
  });

  it('rounds up into the next unit instead of showing 1000K', () => {
    expect(moneyShort('999999', 1e3)).toBe('1M');
    expect(moneyShort('999500000')).toBe('1B');
  });

  it('starts at thousands where space is tight', () => {
    expect(moneyShort('950', 1e3)).toBe('950');
    expect(moneyShort('1234', 1e3)).toBe('1.23K');
    expect(qtyShort('45600', 1e3)).toBe('45.6K');
  });
});
