// Web keeps the refresh token in an HttpOnly cookie set by the API; nothing is stored here.
export const tokenStore = {
  get: async (): Promise<string | null> => null,
  set: async (_value: string): Promise<void> => {},
  clear: async (): Promise<void> => {},
};
