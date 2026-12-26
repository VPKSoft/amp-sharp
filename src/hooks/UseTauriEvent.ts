import { listen } from "@tauri-apps/api/event";
import * as React from "react";

/**
 * Listens to an event of the backend.
 * @param name The name of the event.
 * @param handler Called with the payload. It can change without listening again.
 * @param onListening Called when the events are received, so that nothing is missed between reading a value and listening to its changes.
 */
const useTauriEvent = <T>(name: string, handler: (payload: T) => void, onListening?: () => void) => {
    const onEvent = React.useEffectEvent(handler);
    const onReady = React.useEffectEvent(() => onListening?.());

    React.useEffect(() => {
        let active = true;
        const unlisten = listen<T>(name, event => {
            if (active) {
                onEvent(event.payload);
            }
        });
        void unlisten.then(() => {
            if (active) {
                onReady();
            }
        });
        return () => {
            active = false;
            void unlisten.then(stop => stop());
        };
    }, [name]);
};

export { useTauriEvent };
