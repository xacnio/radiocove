const LANG_PATH = { en: "", tr: "tr/", de: "de/" };

export function homePath(lang) {
  return `${import.meta.env.BASE_URL}${LANG_PATH[lang] ?? ""}`;
}

export const privacyPath = `${import.meta.env.BASE_URL}privacy/`;
export const licensePath = `${import.meta.env.BASE_URL}license/`;
