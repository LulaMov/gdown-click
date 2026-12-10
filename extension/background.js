// gdown-click — manda o link do Drive (e os cookies da sessão) para o host
// nativo, que entrega tudo ao app local. O app pergunta onde salvar e baixa
// com gdown.
const HOST_NAME = 'com.lulamov.gdownhost';
const COOKIE_DOMAINS = ['google.com', 'drive.google.com', 'docs.google.com',
  'googleusercontent.com', 'accounts.google.com'];

const msg = (key, subs) => {
  try { return chrome.i18n.getMessage(key, subs) || key; }
  catch (e) { return key; }
};

chrome.runtime.onInstalled.addListener(ensureMenu);
chrome.runtime.onStartup.addListener(ensureMenu);

// o menu de contexto não é recriado sozinho quando o service worker acorda
// num novo início do navegador: garante que ele exista depois de cada restart
function ensureMenu() {
  chrome.action.setTitle({ title: msg('actionTitle') });
  chrome.contextMenus.removeAll(() => {
    chrome.contextMenus.create({
      id: 'gdown-click',
      title: msg('contextMenu'),
      contexts: ['link', 'page'],
      documentUrlPatterns: ['*://drive.google.com/*', '*://docs.google.com/*'],
    });
  });
}

chrome.action.onClicked.addListener((tab) => run(tab, null));
chrome.contextMenus.onClicked.addListener((info, tab) => run(tab, info));

function badge(text, color) {
  try {
    chrome.action.setBadgeBackgroundColor({ color: color || '#1a73e8' });
    chrome.action.setBadgeText({ text: text || '' });
    if (text) setTimeout(() => chrome.action.setBadgeText({ text: '' }), 4000);
  } catch (e) { /* sem badge */ }
}

// Sem popup (nem do navegador, nem do macOS): o retorno é o badge no ícone e o
// tooltip. O aviso "de verdade" aparece na janela do gdown-click.
function tip(message, isErr) {
  badge(isErr ? '!' : '…', isErr ? '#ea4335' : '#1a73e8');
  try {
    chrome.action.setTitle({ title: 'gdown-click — ' + message });
    setTimeout(() => chrome.action.setTitle({ title: msg('actionTitle') }), 8000);
  } catch (e) { /* sem tooltip */ }
}

function isDriveUrl(url) {
  return /^https?:\/\/(drive|docs)\.google\.com\//i.test(url || '');
}

function cleanTitle(t) {
  if (!t) return null;
  const out = t
    .replace(/\s*-\s*Google Drive\s*$/i, '')
    .replace(/\s*-\s*Google (Docs|Sheets|Slides)\s*$/i, '')
    .trim();
  return out && out.toLowerCase() !== 'google drive' ? out : null;
}

async function collectCookies() {
  const map = new Map();
  for (const domain of COOKIE_DOMAINS) {
    let list = [];
    try {
      list = await chrome.cookies.getAll({ domain });
    } catch (e) {
      continue; // domínio sem permissão: segue com os outros
    }
    for (const c of list) {
      const key = c.domain + '|' + c.path + '|' + c.name;
      if (map.has(key)) continue;
      map.set(key, {
        name: c.name,
        value: c.value,
        domain: c.domain,
        path: c.path,
        secure: !!c.secure,
        httpOnly: !!c.httpOnly,
        session: !!c.session,
        expirationDate: c.expirationDate || null,
      });
    }
  }
  return Array.from(map.values());
}

async function run(tab, info) {
  const url = (info && (info.linkUrl || info.pageUrl)) || (tab && tab.url) || '';
  if (!isDriveUrl(url)) {
    tip(msg('openDriveLink'), true);
    return;
  }
  badge('…');
  const title = cleanTitle((tab && tab.title) || null);
  const cookies = await collectCookies();
  if (cookies.length === 0) {
    // sem cookies o app criaria um job privado que falha na listagem: avisa antes
    tip(msg('noCookies'), true);
    return;
  }
  const uiLang = (chrome.i18n.getUILanguage() || 'en').toLowerCase();
  const lang = uiLang.startsWith('pt') ? 'pt' : 'en';
  let res;
  try {
    res = await chrome.runtime.sendNativeMessage(HOST_NAME, { url, title, cookies, lang });
  } catch (e) {
    tip(msg('nativeHostError', [e.message]), true);
    return;
  }
  if (res && res.ok) {
    // o aviso aparece na janela do gdown-click (que vem para a frente sozinha)
    badge('✓', '#34a853');
  } else {
    tip(msg('failed', [((res && res.error) || msg('noHostResponse'))]), true);
  }
}
