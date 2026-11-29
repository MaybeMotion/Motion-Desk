// DEV BUILDS ONLY (motiondesk-build --dev / --watch). Never shipped in a
// release build or the store zip. Reloads the unpacked extension when
// motiondesk-build writes a new build-id.txt, then refreshes Zoho Desk tabs.
let current = null;
async function check() {
  try {
    const id = (await (await fetch(chrome.runtime.getURL("build-id.txt"), { cache: "no-store" })).text()).trim();
    if (current === null) current = id;
    else if (id !== current) chrome.runtime.reload();
  } catch (e) {}
}
chrome.runtime.onInstalled.addListener(async () => {
  const tabs = await chrome.tabs.query({ url: chrome.runtime.getManifest().host_permissions });
  for (const t of tabs) chrome.tabs.reload(t.id);
});
check();
// Extension API calls keep the dev service worker awake.
setInterval(() => { chrome.runtime.getPlatformInfo(() => {}); check(); }, 1000);

// DEV ONLY test hook: lets an automated check on the Zoho page write the same
// setting the popup writes, so the popup -> storage -> content-script path can
// be exercised end to end. Absent from release builds (and their manifest).
chrome.runtime.onMessageExternal.addListener((msg, _sender, reply) => {
  if (msg && msg.mdSet !== undefined) {
    chrome.storage.local.set({ motiondesk: msg.mdSet }).then(() => reply("ok"));
    return true;
  }
  if (msg && msg.mdGet) {
    chrome.storage.local.get("motiondesk").then((r) => reply(r.motiondesk || null));
    return true;
  }
});
