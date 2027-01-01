// A button on every video that is large enough to be worth it.
(() => {
  const api = globalThis.browser ?? chrome;
  let on = null, host = null, gone = 0;
  const mark = (e) => { if (e.shiftKey) api.runtime.sendMessage({ shift: true }).catch(() => {}); };
  addEventListener('pointerdown', mark, true);
  function button() {
    host = document.createElement('div');
    host.style.cssText = 'all:initial;position:fixed;z-index:2147483647;display:none';
    const root = host.attachShadow({ mode: 'closed' });
    root.innerHTML = `<style>button{all:unset;cursor:pointer;display:flex;align-items:center;gap:7px;padding:7px 13px;border-radius:11px;font:600 13px "IBM Plex Sans",system-ui,sans-serif;color:#f4c877;background:rgba(11,10,9,.9);border:1px solid rgba(233,162,61,.5);box-shadow:0 2px 16px #0008}button:hover{background:#1b1916}svg{width:15px;height:15px;fill:none;stroke:currentColor;stroke-width:2;stroke-linecap:round;stroke-linejoin:round}</style><button><svg viewBox="0 0 24 24"><path d="M12 4v11M7.5 11l4.5 4.5 4.5-4.5M5 20h14"/></svg><span>Get video</span></button>`;
    const b = root.querySelector('button'), word = root.querySelector('span');
    b.onclick = async (e) => {
      if (!e.isTrusted) return;
      e.preventDefault(); e.stopPropagation();
      // The address of the page knows more than the one of the player.
      const post = on?.closest('article')?.querySelector('a[href*="/p/"], a[href*="/reel/"], a[href*="/status/"]');
      const back = await api.runtime.sendMessage({ ask: 'look', url: post?.href ?? location.href }).catch((x) => ({ bad: String(x) }));
      word.textContent = back?.bad ? 'LwkGet is not there' : 'LwkGet has it';
      setTimeout(() => { word.textContent = 'Get video'; }, 2500);
    };
    host.onpointerenter = () => clearTimeout(gone);
    document.documentElement.append(host);
  }
  addEventListener('pointermove', (e) => {
    const v = document.elementsFromPoint(e.clientX, e.clientY).find((x) => x.tagName === 'VIDEO');
    const r = v?.getBoundingClientRect();
    if (!v || r.width < 220 || r.height < 140) return;
    if (!host) button();
    on = v;
    host.style.display = 'block';
    host.style.left = `${Math.max(8, r.left + 12)}px`;
    host.style.top = `${Math.max(8, r.top + 12)}px`;
    clearTimeout(gone);
    gone = setTimeout(() => { host.style.display = 'none'; }, 1800);
  }, { passive: true });
})();
