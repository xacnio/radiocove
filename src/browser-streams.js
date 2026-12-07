(() => {
    if (window.__rcScanner) return;
    window.__rcScanner = true;
    const seen = new Set();
    const media = /\.(m3u8|m3u|mp3|aac|aacp|accp|pls|flac|ogg|oga|opus|m4a)(\?|#|$)/i;
    // Words in the path only, so base64 noise in long URLs never matches.
    const hint = /(^|[\/_.-])(playlist|stream|live|radio|m3u8?|mp3|aacp?|icecast|shoutcast)([\/_.-]|$)/i;
    const asset = /\.(js|mjs|css|map|png|jpe?g|gif|webp|avif|svg|ico|woff2?|ttf|otf|json|xml|html?|php|wasm|mp4|webm)(\?|#|$)/i;
    const favicon = () => {
        const link = document.querySelector('link[rel*="icon"]');
        try {
            return link && link.href ? link.href : location.origin + "/favicon.ico";
        } catch {
            return "";
        }
    };
    // Inside an iframe the player page's own title is rarely the station's.
    const pageTitle = () => {
        try {
            return window.top.document.title || document.title || "Detected Stream";
        } catch {
            return document.title || "Detected Stream";
        }
    };
    const report = value => {
        if (!value || typeof value !== "string" || value.length > 600 || seen.size >= 150) return;
        try {
            const url = new URL(value, document.baseURI);
            if (!/^https?:$/.test(url.protocol) || seen.has(url.href) || asset.test(url.pathname)) return;
            seen.add(url.href);
            window.ipc.postMessage(JSON.stringify({
                url: url.href,
                title: pageTitle(),
                favicon: favicon(),
            }));
        } catch {}
    };
    const reportMedia = element => {
        if (!element) return;
        report(element.currentSrc || element.src);
        element.querySelectorAll && element.querySelectorAll("source").forEach(source => report(source.src));
    };
    try {
        const play = HTMLMediaElement.prototype.play;
        HTMLMediaElement.prototype.play = function () {
            reportMedia(this);
            return play.apply(this, arguments);
        };
        const nativeFetch = window.fetch;
        window.fetch = function (input) {
            report(typeof input === "string" ? input : input && input.url);
            return nativeFetch.apply(this, arguments);
        };
        const open = XMLHttpRequest.prototype.open;
        XMLHttpRequest.prototype.open = function (method, url) {
            report(String(url));
            return open.apply(this, arguments);
        };
    } catch {}
    try {
        new PerformanceObserver(list => {
            for (const entry of list.getEntries()) {
                if (entry.name && entry.name.startsWith("http") && (media.test(entry.name) || hint.test(new URL(entry.name).pathname))) {
                    report(entry.name);
                }
            }
        }).observe({ type: "resource", buffered: true });
    } catch {}
    const scan = () => {
        document.querySelectorAll("audio, video").forEach(reportMedia);
        document.querySelectorAll("source").forEach(source => report(source.src));
        document.querySelectorAll("iframe, frame, embed").forEach(frame => {
            if (frame.src && frame.src.startsWith("http")) report(frame.src);
        });
    };
    document.addEventListener("DOMContentLoaded", scan);
    document.addEventListener("play", () => scan(), true);
    setInterval(scan, 5000);
    // Sites should not start playing on their own inside the panel.
    const quiet = element => {
        if (!element) return;
        element.autoplay = false;
        element.removeAttribute("autoplay");
        element.setAttribute("preload", "none");
    };
    try {
        document.querySelectorAll("audio, video").forEach(quiet);
        new MutationObserver(changes => {
            for (const change of changes) {
                for (const node of change.addedNodes) {
                    if (node.nodeName === "AUDIO" || node.nodeName === "VIDEO") quiet(node);
                    else if (node.querySelectorAll) node.querySelectorAll("audio, video").forEach(quiet);
                }
            }
        }).observe(document.documentElement, { childList: true, subtree: true });
    } catch {}
})();
