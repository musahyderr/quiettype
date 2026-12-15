// mello's own words in other languages (block 19). Shared by the window and the pill.
//
// Each language is a dictionary from the English text to its translation (ui/lang/xx.json).
// A key with {0}, {1}... is a pattern: "{0}% of words right in our test" matches
// "97% of words right in our test", and the 97 is put back into the translation.
//
// Nothing in the page has to ask for a translation: every piece of text that appears is
// looked up as it appears (a MutationObserver watches the page). Text inside an element
// marked data-raw (your dictations, your words) is never touched.
const APP_LANGS = [
  ["en", "English"], ["ar", "العربية"], ["ur", "اردو"], ["hi", "हिन्दी"], ["es", "Español"],
  ["fr", "Français"], ["de", "Deutsch"], ["pt", "Português"], ["zh", "中文"], ["ru", "Русский"],
];
const RTL_LANGS = ["ar", "ur"];
const i18n = (() => {
  let lang = "en", dict = {}, patterns = [];
  const done = new WeakMap(); // text node -> { en, out, lang }
  const ATTRS = ["placeholder", "aria-label", "title", "data-hint"];
  const escape = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  function compile(d) {
    return Object.keys(d).filter((k) => /\{\d\}/.test(k)).map((k) => {
      const parts = k.split(/\{(\d)\}/), order = [];
      let re = "^";
      parts.forEach((p, i) => { if (i % 2) { re += "([\\s\\S]+?)"; order.push(p); } else re += escape(p); });
      return [new RegExp(re + "$"), order, d[k]];
    }).sort((a, b) => b[0].source.length - a[0].source.length); // the most specific first
  }
  // The translation of one piece of text, keeping the spaces around it.
  function T(s, quiet) {
    if (lang === "en" || typeof s !== "string") return s;
    const t = s.trim();
    if (!t || !/\p{L}/u.test(t)) return s;
    let out = Object.prototype.hasOwnProperty.call(dict, t) ? dict[t] : null;
    if (out == null) {
      for (const [re, order, tpl] of patterns) {
        const m = t.match(re);
        if (m) {
          const vals = {};
          order.forEach((n, i) => (vals[n] = T(m[i + 1], true)));
          out = tpl.replace(/\{(\d)\}/g, (_, n) => vals[n] ?? "");
          break;
        }
      }
    }
    if (out == null) { if (!quiet) i18n.missing.add(t); return s; }
    return s.slice(0, s.indexOf(t)) + out + s.slice(s.indexOf(t) + t.length);
  }
  const skip = (el) => !el || !!el.closest("[data-raw], script, style, textarea, canvas");
  // A box for your own words keeps your words, but its hint and label are still translated.
  const skipAttr = (el) => !el || !!el.closest("script, style") || (!!el.closest("[data-raw]") && !el.matches("input, textarea, [contenteditable], [data-hint]"));
  function text(n) {
    if (skip(n.parentElement)) return;
    const was = done.get(n);
    if (was && n.data === was.out && was.lang === lang) return;
    const en = was && n.data === was.out ? was.en : n.data;
    const out = T(en);
    done.set(n, { en, out, lang });
    if (out !== n.data) n.data = out;
  }
  function attr(el, name) {
    if (skipAttr(el) || !el.hasAttribute(name)) return;
    const store = (el.__en ||= {});
    const now = el.getAttribute(name), was = store[name];
    const en = was && now === was.out ? was.en : now;
    if (was && now === was.out && was.lang === lang) return;
    const out = T(en);
    store[name] = { en, out, lang };
    if (out !== now) el.setAttribute(name, out);
  }
  function walk(root) {
    if (root.nodeType === 3) return text(root);
    if (root.nodeType !== 1) return;
    const w = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    for (let n = w.nextNode(); n; n = w.nextNode()) text(n);
    for (const a of ATTRS) {
      if (root.hasAttribute(a)) attr(root, a);
      root.querySelectorAll("[" + a + "]").forEach((el) => attr(el, a));
    }
  }
  const watcher = new MutationObserver((list) => {
    for (const m of list) {
      if (m.type === "characterData") text(m.target);
      else if (m.type === "attributes") attr(m.target, m.attributeName);
      else m.addedNodes.forEach(walk);
    }
  });
  return {
    missing: new Set(),
    T,
    get lang() { return lang; },
    // Switches the whole page to a language ("en" puts the English back).
    use(code) {
      lang = APP_LANGS.some(([c]) => c === code) ? code : "en";
      dict = (typeof I18N === "object" && I18N[lang]) || {};
      patterns = compile(dict);
      document.documentElement.lang = lang;
      document.documentElement.dir = RTL_LANGS.includes(lang) ? "rtl" : "ltr";
      if (document.body) {
        walk(document.body);
        watcher.observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ATTRS });
      }
    },
  };
})();
const T = i18n.T;
