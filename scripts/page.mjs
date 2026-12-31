// Talks to the page of Dendro as its developer tools would, to press its buttons in a trial.
// WebView2 opens this door when it is started with `--remote-debugging-port`.

/** Connects to the page served from `origin`, or returns null while it is not there yet. */
export const connect = async (port, origin) => {
  const list = await fetch(`http://127.0.0.1:${port}/json`).then((response) => response.json(), () => []);
  const target = list.find(({ type, url }) => type === 'page' && url.startsWith(origin));
  if (!target) return null;
  const socket = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    socket.addEventListener('open', resolve);
    socket.addEventListener('error', () => reject(Error('La page ne répond pas.')));
  });
  const waiting = new Map();
  let last = 0;
  socket.addEventListener('message', ({ data }) => {
    const { id, result, error } = JSON.parse(data);
    waiting.get(id)?.({ result, error });
    waiting.delete(id);
  });
  const evaluate = async (expression) => {
    const id = (last += 1);
    const answer = new Promise((resolve, reject) => {
      waiting.set(id, resolve);
      setTimeout(() => reject(Error(`Sans réponse de la page : ${expression}`)), 15_000).unref();
    });
    const params = { expression, awaitPromise: true, returnByValue: true };
    socket.send(JSON.stringify({ id, method: 'Runtime.evaluate', params }));
    const { result, error } = await answer;
    const problem = error?.message ?? result.exceptionDetails?.exception?.description ?? result.exceptionDetails?.text;
    if (problem) throw Error(`${expression} : ${problem}`);
    return result.result.value;
  };
  return {
    evaluate,
    /** Calls a command of the program, as the page does. */
    invoke: (command, args = {}) =>
      evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)}, ${JSON.stringify(args)})`),
    close: () => socket.close(),
  };
};
