// DEV BUILDS ONLY (motiondesk-build --dev / --watch). Never shipped in a
// release build or the store zip. Reloads the unpacked extension when
// motiondesk-build writes a new build-id.txt, then refreshes Zoho Desk tabs.
//
// The last build id seen is kept in chrome.storage.local, so a worker that
// Chrome restarted (browser restart, idle shutdown) still notices a build
// that landed while it wasn't running.
const KEY = "__motiondesk_dev_build";
async function diskBuild() {
  const r = await fetch(chrome.runtime.getURL("build-id.txt"), { cache: "no-store" });
  return (await r.text()).trim();
}
async function check() {
  try {
    const id = await diskBuild();
    const { [KEY]: seen } = await chrome.storage.local.get(KEY);
    if (seen === undefined) await chrome.storage.local.set({ [KEY]: id });
    else if (seen !== id) {
      await chrome.storage.local.set({ [KEY]: id });
      chrome.runtime.reload();
    }
  } catch (e) {}
}
chrome.runtime.onInstalled.addListener(async () => {
  try { await chrome.storage.local.set({ [KEY]: await diskBuild() }); } catch (e) {}
  const tabs = await chrome.tabs.query({ url: chrome.runtime.getManifest().host_permissions });
  for (const t of tabs) chrome.tabs.reload(t.id);
});
check();
// Extension API calls keep the dev service worker awake.
setInterval(() => { chrome.runtime.getPlatformInfo(() => {}); check(); }, 1000);

// DEV ONLY test hook: lets an automated check on the Zoho page write the same
// setting the popup writes, so the popup -> storage -> content-script path can
// be exercised end to end; and reload the extension. Absent from release builds.
chrome.runtime.onMessageExternal.addListener((msg, _sender, reply) => {
  if (msg && msg.mdSet !== undefined) {
    chrome.storage.local.set({ motiondesk: msg.mdSet }).then(() => reply("ok"));
    return true;
  }
  if (msg && msg.mdGet) {
    chrome.storage.local.get("motiondesk").then((r) => reply(r.motiondesk || null));
    return true;
  }
  if (msg && msg.mdReload) {
    reply("reloading");
    chrome.runtime.reload();
  }
});
