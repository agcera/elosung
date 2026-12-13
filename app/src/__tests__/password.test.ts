/// <reference types="jest" />
import { generatePassphrase, strength, WORD_COUNT } from '../auth/password';

jest.mock('expo-crypto', () => ({
  getRandomValues: (buf: Uint32Array<ArrayBuffer>) => globalThis.crypto.getRandomValues(buf),
}));

describe('generatePassphrase', () => {
  it('makes four hyphenated words with two digits on one word', () => {
    for (let i = 0; i < 50; i++) {
      const p = generatePassphrase();
      const words = p.split('-');
      expect(words).toHaveLength(4);
      expect(words.filter((w) => /\d{2}$/.test(w))).toHaveLength(1);
      expect(p.length).toBeGreaterThanOrEqual(10);
    }
  });

  it('varies between calls', () => {
    const seen = new Set(Array.from({ length: 20 }, generatePassphrase));
    expect(seen.size).toBeGreaterThan(15);
  });

  it('draws from the full word list', () => {
    expect(WORD_COUNT).toBe(286);
  });
});

describe('strength', () => {
  it('treats anything under 10 characters as weak', () => {
    expect(strength('short1!')).toBe('weak');
  });

  it('rates generated passphrases above weak', () => {
    expect(strength('corn-dust98-field-sun')).not.toBe('weak');
  });

  it('rates repetitive input low', () => {
    expect(strength('aaaaaaaaaaaa')).toBe('fair');
  });
});
