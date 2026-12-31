// How large a picture the WIP image takes. A finished image is at most 1920 pixels across, so a working copy this size is enough.
// Which files are opened at all is in image-limits.js, shared with the display image.

/** The long side of the copy that is worked on. */
export const WIP_WORK_SIDE = 2000;

/** The picture among pasted files, or null: one of a kind that can be opened first. A file of another kind is given too: opening it tells why it is refused. */
export function pastedPicture(files) {
  const all = [...(files ?? [])];
  return all.find(f => f.type === 'image/png' || f.type === 'image/jpeg') ?? all.find(f => f.type.startsWith('image/')) ?? all[0] ?? null;
}

/** The size of the working copy: the picture as it is, or shrunk so the long side is `WIP_WORK_SIDE`. */
export function workSize(width, height, side = WIP_WORK_SIDE) {
  const k = Math.min(1, side / Math.max(width, height));
  return { w: Math.max(1, Math.round(width * k)), h: Math.max(1, Math.round(height * k)) };
}
