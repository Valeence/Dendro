/** The name browsers give to the video, read in its first bytes. Null when they make no sense. */
export const codecName = (data: Uint8Array): string | null => {
  // A start code, then the description of the sequence, which every key image begins with.
  const start = data.length > 8 && data[0] === 0 && data[1] === 0 && data[2] === 0 && data[3] === 1;
  if (!start || (data[4] & 31) !== 7) return null;
  return `avc1.${[...data.subarray(5, 8)].map((byte) => byte.toString(16).padStart(2, '0')).join('')}`;
};
