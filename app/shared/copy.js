'use strict';
// Copy to the clipboard: the app's own clipboard first (the browser one is refused in the page views), then the browser's, then a hidden textarea.
// Flashes the button's label ("Copied" / "Copy failed") so it is always clear whether it worked. Returns true when copied.
window.copyText = async function copyText(text, btn) {
  text = String(text == null ? '' : text);
  let ok = false;
  try { if (window.api && typeof api.copyText === 'function') ok = (await api.copyText(text)) === true; } catch (e) { ok = false; }
  if (!ok) { try { await navigator.clipboard.writeText(text); ok = true; } catch (e) { ok = false; } }
  if (!ok) {
    try {
      const ta = document.createElement('textarea'); ta.value = text; ta.setAttribute('readonly', '');
      ta.style.cssText = 'position:fixed;left:-9999px;top:0;opacity:0'; document.body.appendChild(ta); ta.select();
      ok = !!document.execCommand('copy'); ta.remove();
    } catch (e) { ok = false; }
  }
  if (btn) {
    if (btn._copyT) clearTimeout(btn._copyT); else btn._copyL = btn.textContent;
    btn.textContent = ok ? 'Copied' : 'Copy failed';
    btn._copyT = setTimeout(() => { btn.textContent = btn._copyL; btn._copyT = 0; }, 1600);
  }
  return ok;
};
