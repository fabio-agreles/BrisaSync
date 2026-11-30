/* BrisaSync · comportamento compartilhado do site.
   Cada página define window.PAGE_I18N = { pt: {...}, en: {...} } antes de
   carregar este arquivo, e pode definir window.onLangApplied(lang). */
(function () {
  const COMMON = {
    pt: {
      _htmlLang: 'pt-BR',
      skip: 'Pular para o conteúdo',
      nav_label: 'Navegação principal',
      nav_menu: 'Abrir menu',
      nav_features: 'Recursos',
      nav_download: 'Baixar',
      nav_help: 'Ajuda',
      nav_help_google: 'Sua própria chave do Google',
      nav_help_google_sub: 'Opcional, para quem conecta muitas contas',
      nav_help_dropbox: 'Seu próprio app do Dropbox',
      nav_help_dropbox_sub: 'Opcional, para uma cota só sua',
      nav_privacy: 'Privacidade',
      lang_label: 'Idioma',
      footer_copy: 'BrisaSync é software livre, sob licença MIT.',
      footer_releases: 'Todas as versões',
      footer_google: 'Guia do Google',
      footer_dropbox: 'Guia do Dropbox',
      footer_privacy: 'Privacidade',
      footer_security: 'Segurança',
      copy: 'Copiar',
      copied: 'Copiado',
    },
    en: {
      _htmlLang: 'en',
      skip: 'Skip to content',
      nav_label: 'Main navigation',
      nav_menu: 'Open menu',
      nav_features: 'Features',
      nav_download: 'Download',
      nav_help: 'Help',
      nav_help_google: 'Your own Google key',
      nav_help_google_sub: 'Optional, for people who connect many accounts',
      nav_help_dropbox: 'Your own Dropbox app',
      nav_help_dropbox_sub: 'Optional, for a quota of your own',
      nav_privacy: 'Privacy',
      lang_label: 'Language',
      footer_copy: 'BrisaSync is free software under the MIT license.',
      footer_releases: 'All releases',
      footer_google: 'Google guide',
      footer_dropbox: 'Dropbox guide',
      footer_privacy: 'Privacy',
      footer_security: 'Security',
      copy: 'Copy',
      copied: 'Copied',
    },
  };

  const page = window.PAGE_I18N || { pt: {}, en: {} };
  let current = 'pt';

  function dict(lang) {
    return Object.assign({}, COMMON[lang], page[lang] || {});
  }

  function applyLang(lang) {
    current = lang === 'en' ? 'en' : 'pt';
    const d = dict(current);
    document.documentElement.lang = d._htmlLang;
    if (d._title) document.title = d._title;
    document.querySelectorAll('[data-i18n]').forEach((el) => {
      const v = d[el.dataset.i18n];
      if (v !== undefined) el.innerHTML = v;
    });
    document.querySelectorAll('[data-i18n-attr]').forEach((el) => {
      el.dataset.i18nAttr.split(';').forEach((pair) => {
        const [attr, key] = pair.split(':');
        if (d[key] !== undefined) el.setAttribute(attr, d[key]);
      });
    });
    document.querySelectorAll('[data-set-lang]').forEach((btn) => {
      btn.setAttribute('aria-pressed', String(btn.dataset.setLang === current));
    });
    try { localStorage.setItem('brisasync_site_lang', current); } catch (e) {}
    if (typeof window.onLangApplied === 'function') window.onLangApplied(current, d);
  }

  window.BrisaSite = {
    get lang() { return current; },
    t(key) { return dict(current)[key]; },
    applyLang,
  };

  document.querySelectorAll('[data-set-lang]').forEach((btn) => {
    btn.addEventListener('click', () => applyLang(btn.dataset.setLang));
  });

  // Menu "Ajuda": fecha ao clicar fora ou com Esc.
  document.querySelectorAll('.nav-menu').forEach((menu) => {
    document.addEventListener('click', (e) => {
      if (menu.open && !menu.contains(e.target)) menu.open = false;
    });
    document.addEventListener('keydown', (e) => {
      if (e.key === 'Escape' && menu.open) {
        menu.open = false;
        menu.querySelector('summary').focus();
      }
    });
  });

  // Menu do celular.
  const header = document.querySelector('.site-header');
  const toggle = document.querySelector('.nav-toggle');
  if (header && toggle) {
    toggle.addEventListener('click', () => {
      const open = header.classList.toggle('nav-open');
      toggle.setAttribute('aria-expanded', String(open));
    });
    document.addEventListener('keydown', (e) => {
      if (e.key === 'Escape' && header.classList.contains('nav-open')) {
        header.classList.remove('nav-open');
        toggle.setAttribute('aria-expanded', 'false');
        toggle.focus();
      }
    });
    header.querySelectorAll('.site-nav a').forEach((a) => {
      a.addEventListener('click', () => {
        header.classList.remove('nav-open');
        toggle.setAttribute('aria-expanded', 'false');
      });
    });
  }

  // Botões de copiar: data-copy="texto" ou data-copy-from="#id".
  async function copy(text) {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch (e) {
      const area = document.createElement('textarea');
      area.value = text;
      area.setAttribute('readonly', '');
      area.style.position = 'fixed';
      area.style.top = '-1000px';
      document.body.appendChild(area);
      area.select();
      const ok = document.execCommand('copy');
      document.body.removeChild(area);
      return ok;
    }
  }
  window.BrisaSite.copy = copy;
  document.querySelectorAll('[data-copy], [data-copy-from]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      const src = btn.dataset.copyFrom ? document.querySelector(btn.dataset.copyFrom) : null;
      const text = src ? src.textContent.trim() : btn.dataset.copy;
      const ok = await copy(text);
      const label = btn.querySelector('.copy-label');
      if (ok && label) {
        label.textContent = window.BrisaSite.t('copied');
        setTimeout(() => { label.textContent = window.BrisaSite.t('copy'); }, 1600);
      }
    });
  });

  // Idioma: ?lang= na URL, senão a escolha guardada, senão o do navegador.
  const urlLang = new URLSearchParams(window.location.search).get('lang');
  let saved = null;
  try { saved = localStorage.getItem('brisasync_site_lang'); } catch (e) {}
  const nav = (navigator.language || '').toLowerCase();
  let lang;
  if (urlLang && urlLang.toLowerCase().startsWith('pt')) lang = 'pt';
  else if (urlLang === 'en') lang = 'en';
  else if (saved === 'pt' || saved === 'en') lang = saved;
  else lang = nav.startsWith('pt') ? 'pt' : 'en';
  applyLang(lang);
})();
