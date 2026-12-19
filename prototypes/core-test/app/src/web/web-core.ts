// The page's side of the Web Worker in ./core-worker.ts: each function sends
// one message and waits for the answer.

const worker = new Worker(new URL("./core-worker.ts", import.meta.url), { type: "module" });

let nextId = 0;
const waiting = new Map<number, { resolve: (v: any) => void; reject: (e: Error) => void }>();

// The worker says "ready" once it can take messages, and calls wait for that.
// In testing, Firefox (Zen) never answered messages sent before the worker had
// finished loading; waiting for "ready" fixed it.
let markReady: () => void;
let markFailed: (e: Error) => void;
const workerReady = new Promise<void>((resolve, reject) => {
  markReady = resolve;
  markFailed = reject;
});

worker.onmessage = (event: MessageEvent) => {
  if (event.data === "ready") {
    markReady();
    return;
  }
  const { id, ok, value, error } = event.data;
  const w = waiting.get(id);
  if (!w) return;
  waiting.delete(id);
  if (ok) w.resolve(value);
  else w.reject(new Error(error));
};

// If the worker itself fails (for example the .wasm file cannot load), fail
// every call that is waiting instead of leaving it hanging.
worker.onerror = (event: ErrorEvent) => {
  const error = new Error(`The core's worker failed: ${event.message || "unknown error"}`);
  markFailed(error);
  for (const w of waiting.values()) w.reject(error);
  waiting.clear();
};

export async function call<T>(type: string, ...args: unknown[]): Promise<T> {
  await workerReady;
  const id = nextId++;
  return new Promise<T>((resolve, reject) => {
    waiting.set(id, { resolve, reject });
    worker.postMessage({ id, type, args });
  });
}
