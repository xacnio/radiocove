import { useEffect, useState } from "react";
import { FiGithub, FiMenu, FiX } from "react-icons/fi";
import { useLanguage } from "../lib/LanguageContext.jsx";
import { homePath } from "../lib/routes.js";
import LanguageSwitcher from "./LanguageSwitcher.jsx";

export default function Header() {
  const { t, lang } = useLanguage();
  const [open, setOpen] = useState(false);
  // This page's own homepage — on privacy.html/license.html a same-page "#features" does nothing.
  const home = homePath(lang);
  const links = [
    { href: `${home}#features`, label: t("nav.features") },
    { href: `${home}#android`, label: "Android" },
    { href: `${home}#download`, label: t("nav.download") },
    { href: `${home}#changelog`, label: t("nav.changelog") },
  ];

  useEffect(() => {
    if (!open) return;
    const onKey = (e) => { if (e.key === "Escape") setOpen(false); };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open]);

  return (
    <header className="sticky top-0 z-30 border-b border-stone-800/80 bg-stone-950/85 backdrop-blur-sm">
      <div className="max-w-6xl mx-auto px-4 sm:px-6 h-14 flex items-center justify-between gap-3">
        <a href={home} className="flex items-center gap-2.5 shrink-0">
          <img src={`${import.meta.env.BASE_URL}logo.png`} alt="" className="h-6 w-6 rounded-md" />
          <span className="font-semibold tracking-tight">Radiocove</span>
        </a>
        <nav className="hidden md:flex items-center gap-6 text-sm text-stone-400">
          {links.map((l) => (
            <a key={l.href} href={l.href} className="hover:text-stone-100 transition-colors">
              {l.label}
            </a>
          ))}
        </nav>
        <div className="flex items-center gap-2 sm:gap-3">
          <LanguageSwitcher />
          <a
            href="https://github.com/xacnio/radiocove"
            target="_blank"
            rel="noreferrer"
            className="hidden sm:block text-stone-400 hover:text-stone-100 transition-colors"
            aria-label="GitHub repository"
          >
            <FiGithub size={18} />
          </a>
          <a
            href={`${home}#download`}
            className="hidden sm:inline-block text-sm font-medium px-3.5 py-1.5 rounded-md bg-accent-500 text-stone-950 hover:bg-accent-400 transition-colors"
          >
            {t("header.download")}
          </a>
          <button
            onClick={() => setOpen((v) => !v)}
            aria-expanded={open}
            aria-label={t("nav.menu")}
            className="md:hidden flex h-9 w-9 items-center justify-center rounded-md border border-stone-700 text-stone-300 hover:text-stone-100 transition-colors"
          >
            {open ? <FiX size={18} /> : <FiMenu size={18} />}
          </button>
        </div>
      </div>
      {open && (
        <nav className="md:hidden border-t border-stone-800/80 bg-stone-950 px-4 py-3 flex flex-col">
          {links.map((l) => (
            <a
              key={l.href}
              href={l.href}
              onClick={() => setOpen(false)}
              className="py-2.5 text-[15px] text-stone-300 hover:text-stone-100 transition-colors"
            >
              {l.label}
            </a>
          ))}
          <a
            href="https://github.com/xacnio/radiocove"
            target="_blank"
            rel="noreferrer"
            className="py-2.5 flex items-center gap-2 text-[15px] text-stone-300 hover:text-stone-100 transition-colors"
          >
            <FiGithub size={16} /> GitHub
          </a>
          <a
            href={`${home}#download`}
            onClick={() => setOpen(false)}
            className="mt-2 text-center text-sm font-medium px-3.5 py-2.5 rounded-md bg-accent-500 text-stone-950 hover:bg-accent-400 transition-colors"
          >
            {t("header.download")}
          </a>
        </nav>
      )}
    </header>
  );
}
