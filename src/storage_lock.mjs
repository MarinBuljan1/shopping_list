// Web Locks serializes editing sessions across tabs on the same origin.
// Keep the callback pending until cleanup; closing a tab also releases its lock.
export function requestEditAccess(lockName, onStatus) {
    if (!globalThis.navigator?.locks) {
        onStatus("unavailable");
        return () => {};
    }

    const controller = new AbortController();
    let disposed = false;
    let release = null;

    try {
        navigator.locks.request(lockName, { signal: controller.signal }, async () => {
            if (disposed) return;
            await new Promise(resolve => {
                release = resolve;
                onStatus("granted");
            });
        }).catch(() => {
            if (!disposed) onStatus("failed");
        });
    } catch {
        onStatus("failed");
    }

    return () => {
        disposed = true;
        controller.abort();
        release?.();
    };
}
