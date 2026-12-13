import { getRandomValues } from 'expo-crypto';

// 286 short common words (~8.2 bits each). Four words, two digits and their position give
// about 41 bits, on top of server-side rate limiting and Argon2id hashing.
const WORDS = (
  'able acid aged also area army away baby back ball band bank base bath bear beat bell belt best bird ' +
  'blue boat body bone book born both bowl bread brick bridge bright brown build burn bush busy cake calm ' +
  'camp card care cart case cash cast cave chair chalk cheap chest chief child city clay clean clock cloud ' +
  'coal coast coat coin cold cook cool copper corn cost cotton crop cross crowd cup dark dawn deep desk ' +
  'door dove draw dream dress drum dust eagle early earth east easy edge egg engine even farm fast field ' +
  'final fire fish flag flat floor flower fly food forest fork frame fresh frog fruit full game garden ' +
  'gate gift glass goat gold good grain grass green grey ground group hall hand happy harbor hard hat ' +
  'hawk heart heavy hill home honey horse house iron island jacket jungle kettle kind king kite knife ' +
  'lake lamp land large leaf lemon level light lime lion long loud lucky maple market metal milk mint ' +
  'model moon morning motor mount music nail narrow north ocean olive orange paint palm paper park ' +
  'path peach pearl pencil pepper piano pilot pine plain plant plate pond pool proud quick quiet rabbit ' +
  'radio rain range ridge ring river road rock roof rope rose round royal salt sand school seed shade ' +
  'sharp sheep shell shine ship shore silk silver simple sky slow small smart smooth snow soft solid ' +
  'south spark spoon spring square stable stair star steam steel stone storm story stove strong sugar ' +
  'summer sun sweet table tall team tiger timber tool tower town trail train tree true valley velvet ' +
  'warm water wave west wheat wheel white wide wild wind window winter wise wood wool yard yellow young'
).split(' ');

function randomInt(max: number): number {
  // Rejection sampling avoids modulo bias.
  const limit = Math.floor(0x100000000 / max) * max;
  const buf = new Uint32Array(1);
  for (;;) {
    getRandomValues(buf);
    if (buf[0] < limit) return buf[0] % max;
  }
}

/** e.g. `river-stone42-lamp-cloud`: four words, two digits after a random word. */
export function generatePassphrase(): string {
  const words = Array.from({ length: 4 }, () => WORDS[randomInt(WORDS.length)]);
  const digits = String(randomInt(100)).padStart(2, '0');
  const at = randomInt(words.length);
  words[at] = `${words[at]}${digits}`;
  return words.join('-');
}

export type Strength = 'weak' | 'fair' | 'good' | 'strong';

/** Rough estimate from length and character variety; the server only enforces 10+ characters. */
export function strength(password: string): Strength {
  if (password.length < 10) return 'weak';
  let pool = 0;
  if (/[a-z]/.test(password)) pool += 26;
  if (/[A-Z]/.test(password)) pool += 26;
  if (/\d/.test(password)) pool += 10;
  if (/[^a-zA-Z\d]/.test(password)) pool += 33;
  const unique = new Set(password).size;
  const bits = Math.min(password.length, unique * 2) * Math.log2(Math.max(pool, 2));
  if (bits < 50) return 'fair';
  if (bits < 80) return 'good';
  return 'strong';
}

export const WORD_COUNT = WORDS.length;
