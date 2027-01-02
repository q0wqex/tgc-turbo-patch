const turboBoostedPids = new Set();
function turboSchedulePriorityBoost() {
    if (process.platform !== 'win32') {
        return;
    }
    if (!TURBO_AUTO_PRIO || !turboOs || !turboOs.setPriority || !turboOs.constants || !turboOs.constants.priority) {
        return;
    }
    const PRIO_HIGH = turboOs.constants.priority.PRIORITY_HIGH;
    const PRIO_ABOVE = turboOs.constants.priority.PRIORITY_ABOVE_NORMAL;

    let boostedPepper = false;
    let boostedGpu = false;
    let pollIv = null;

    function stopPolling() {
        if (pollIv !== null) {
            clearInterval(pollIv);
            pollIv = null;
        }
    }

    function boostNow() {
        try {
            const metrics = app.getAppMetrics();
            for (let i = 0; i < metrics.length; i++) {
                const m = metrics[i];
                if (!m || !m.pid) continue;
                if (turboBoostedPids.has(m.pid)) {
                    if (m.type === 'Pepper Plugin') boostedPepper = true;
                    else if (m.type === 'GPU') boostedGpu = true;
                    continue;
                }
                if (m.type === 'Pepper Plugin') {
                    try {
                        turboOs.setPriority(m.pid, PRIO_HIGH);
                        turboBoostedPids.add(m.pid);
                        boostedPepper = true;
                        log.info('[tgc-patch][prio] Pepper Plugin pid=' + m.pid + ' -> High');
                    } catch (err) {
                        turboBoostedPids.add(m.pid);
                        boostedPepper = true;
                        log.warn('[tgc-patch][prio] Pepper Plugin pid=' + m.pid + ' failed: ' + (err && err.message));
                    }
                } else if (m.type === 'GPU') {
                    try {
                        turboOs.setPriority(m.pid, PRIO_ABOVE);
                        turboBoostedPids.add(m.pid);
                        boostedGpu = true;
                        log.info('[tgc-patch][prio] GPU pid=' + m.pid + ' -> AboveNormal');
                    } catch (err) {
                        turboBoostedPids.add(m.pid);
                        boostedGpu = true;
                        log.warn('[tgc-patch][prio] GPU pid=' + m.pid + ' failed: ' + (err && err.message));
                    }
                }
            }
        } catch (_) {}
        if (boostedPepper && boostedGpu) {
            stopPolling();
        }
    }

    function ensurePolling() {
        if (pollIv === null && (!boostedPepper || !boostedGpu)) {
            pollIv = setInterval(boostNow, 20000);
            if (pollIv.unref) pollIv.unref();
        }
    }

    boostNow();
    [3000, 8000, 15000].forEach((ms) => {
        const t = setTimeout(() => {
            if (!boostedPepper || !boostedGpu) boostNow();
        }, ms);
        if (t.unref) t.unref();
    });
    ensurePolling();

    if (typeof app.on === 'function') {
        app.on('gpu-process-crashed', () => {
            boostedGpu = false;
            boostNow();
            ensurePolling();
        });
        app.on('browser-window-created', () => {
            boostedPepper = false;
            boostNow();
            ensurePolling();
        });
    }
}

