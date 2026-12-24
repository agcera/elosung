/** The bytes of a picked file. On web the picker supplies the File; fetching its blob: URL is refused by the site's CSP. */
export async function readPicked(asset: { uri: string; file?: File }): Promise<Blob> {
  return asset.file ?? (await fetch(asset.uri)).blob();
}
