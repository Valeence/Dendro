/** Sends what is typed in order, one message at a time: two at once could arrive the wrong way round. */
export const typed = (send: (text: string) => Promise<void>, fail: (problem: unknown) => void) => {
  let waiting = '';
  let sending = false;
  return async (text: string) => {
    waiting += text;
    if (sending) return;
    sending = true;
    try {
      while (waiting) {
        const next = waiting;
        waiting = '';
        await send(next);
      }
    } catch (problem) {
      waiting = '';
      fail(problem);
    } finally {
      sending = false;
    }
  };
};
