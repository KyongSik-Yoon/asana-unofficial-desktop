const BYPASS_MARKER = "asana_web=1";

chrome.webNavigation.onBeforeNavigate.addListener(
  (details) => {
    if (details.frameId !== 0) return;
    const url = details.url;
    if (!url || url.includes(BYPASS_MARKER)) return;

    const target = `asana://open?url=${encodeURIComponent(url)}`;
    chrome.tabs.update(details.tabId, { url: target }).catch(() => {});
  },
  { url: [{ hostEquals: "app.asana.com" }] }
);
