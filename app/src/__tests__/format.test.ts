/// <reference types="jest" />
import { date, dateTime, money, qty } from '../format';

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
