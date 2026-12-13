/// <reference types="jest" />
import { changedFields } from '../ui/audit';

describe('changedFields', () => {
  it('lists only the fields an update changed, without updated_at', () => {
    const fields = changedFields({
      old_values: { name: 'Musanze', phone: '0788', updated_at: 'a' },
      new_values: { name: 'Musanze Branch', phone: '0788', updated_at: 'b' },
    });
    expect(fields).toEqual([{ key: 'name', before: 'Musanze', after: 'Musanze Branch' }]);
  });

  it('lists every field of an insert or delete', () => {
    expect(changedFields({ old_values: null, new_values: { b: 2, a: 1 } }).map((f) => f.key)).toEqual(['a', 'b']);
    expect(changedFields({ old_values: { a: 1 }, new_values: null })).toEqual([{ key: 'a', before: 1, after: undefined }]);
  });
});
