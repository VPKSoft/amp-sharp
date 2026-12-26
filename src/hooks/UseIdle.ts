import * as React from "react";

/**
 * Tells when the user hasn't used the window for a while.
 * @param seconds The time without any activity.
 */
const useIdle = (seconds: number) => {
    const [idle, setIdle] = React.useState(false);

    React.useEffect(() => {
        let last = Date.now();
        const onActivity = () => {
            last = Date.now();
            setIdle(false);
        };
        // Moving the mouse makes many events, so they don't restart a timer.
        const timer = setInterval(() => setIdle(Date.now() - last > seconds * 1000), 1000);
        const events = ["pointermove", "pointerdown", "wheel", "keydown"];
        for (const event of events) {
            window.addEventListener(event, onActivity, { capture: true, passive: true });
        }
        return () => {
            clearInterval(timer);
            for (const event of events) {
                window.removeEventListener(event, onActivity, { capture: true });
            }
        };
    }, [seconds]);

    return idle;
};

export { useIdle };
