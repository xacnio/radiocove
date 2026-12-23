import { createContext, useContext, useEffect, useMemo, useState } from "react";
import { useT } from "./i18n.js";
import { homePath } from "./routes.js";

const STORAGE_KEY = "radiocove-website-lang";
const LanguageContext = createContext(null);

function preferredLanguage() {
  const saved = localStorage.getItem(STORAGE_KEY);
  if (saved) return saved;
  const lang = navigator.language?.toLowerCase() ?? "";
  if (lang.startsWith("tr")) return "tr";
  if (lang.startsWith("de")) return "de";
  return "en";
}

export function LanguageProvider({ children, routeLang }) {
  const [lang, setLangState] = useState(routeLang ?? "en");
  const t = useT(lang);

  useEffect(() => {
    if (!routeLang) setLangState(preferredLanguage());
  }, [routeLang]);

  const setLang = (next) => {
    localStorage.setItem(STORAGE_KEY, next);
    if (routeLang) {
      window.location.href = homePath(next) + window.location.hash;
      return;
    }
    setLangState(next);
  };

  const value = useMemo(() => ({ lang, setLang, t }), [lang]);
  return <LanguageContext.Provider value={value}>{children}</LanguageContext.Provider>;
}

export function useLanguage() {
  const ctx = useContext(LanguageContext);
  if (!ctx) throw new Error("useLanguage must be used within LanguageProvider");
  return ctx;
}
