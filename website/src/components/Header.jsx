import { useEffect, useState } from "react";
import { FiGithub, FiHeart, FiMenu, FiX } from "react-icons/fi";
import { useLanguage } from "../lib/LanguageContext.jsx";
import { homePath } from "../lib/routes.js";
import { DESKTOP_REPO_URL, SPONSOR_URL } from "../lib/platform.js";
import LanguageSwitcher from "./LanguageSwitcher.jsx";

export default function Header() {
  const { t, lang } = useLanguage();
  const [open, setOpen] = useState(false);
  const [scrolled, setScrolled] = useState(false);
  const home = homePath(lang);
  const links = [
    { href: `${home}#apps`, label: t("nav.apps") },
    { href: `${home}#features`, label: t("nav.features") },
    { href: `${home}#download`, label: t("nav.download") },
    { href: `${home}#changelog`, label: t("nav.changelog") },
  ];

  useEffect(() => {
    const onScroll = () => setScrolled(window.scrollY > 8);
    onScroll();
    window.addEventListener("scroll", onScroll, { passive: true });
    return () => window.removeEventListener("scroll", onScroll);
  }, []);

  useEffect(() => {
    if (!open) return;
    const onKey = (e) => { if (e.key === "Escape") setOpen(false); };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open]);

  return (
    <header
      className={`sticky top-0 z-30 transition-colors ${
        scrolled || open ? "border-b border-white/[0.06] bg-stone-950/80 backdrop-blur-xl" : "border-b border-transparent"
      }`}
    >
      <div className="max-w-6xl mx-auto px-5 sm:px-6 h-16 flex items-center justify-between gap-3">
        <a href={home} className="flex items-center gap-2.5 shrink-0">
          <img src={`${import.meta.env.BASE_URL}logo.png`} alt="" className="h-7 w-7 rounded-lg" />
          <span className="font-bold tracking-tight text-stone-50">Radiocove</span>
        </a>
        <nav className="hidden md:flex items-center gap-1 text-sm text-stone-400">
          {links.map((l) => (
            <a key={l.href} href={l.href} className="px-3 py-2 rounded-lg hover:text-stone-100 hover:bg-white/[0.04] transition-colors">
              {l.label}
            </a>
          ))}
        </nav>
        <div className="flex items-center gap-1">
          <LanguageSwitcher />
          <a
            href={SPONSOR_URL}
            target="_blank"
            rel="noreferrer"
            className="hidden sm:flex h-9 w-9 items-center justify-center rounded-lg text-stone-400 hover:text-pink-400 hover:bg-white/[0.04] transition-colors"
            aria-label={t("sponsor.label")}
            title={t("sponsor.label")}
          >
            <FiHeart size={18} />
          </a>
          <a
            href={DESKTOP_REPO_URL}
            target="_blank"
            rel="noreferrer"
            className="hidden sm:flex h-9 w-9 items-center justify-center rounded-lg text-stone-400 hover:text-stone-100 hover:bg-white/[0.04] transition-colors"
            aria-label="GitHub"
          >
            <FiGithub size={18} />
          </a>
          <a href={`${home}#download`} className="hidden sm:inline-flex btn-primary ml-2 !px-4 !py-2 !rounded-lg">
            {t("header.download")}
          </a>
          <button
            onClick={() => setOpen((v) => !v)}
            aria-expanded={open}
            aria-label={t("nav.menu")}
            className="md:hidden flex h-9 w-9 items-center justify-center rounded-lg border border-white/10 text-stone-300 hover:text-stone-100 transition-colors"
          >
            {open ? <FiX size={18} /> : <FiMenu size={18} />}
          </button>
        </div>
      </div>
      {open && (
        <nav className="md:hidden border-t border-white/[0.06] px-5 py-3 flex flex-col">
          {links.map((l) => (
            <a
              key={l.href}
              href={l.href}
              onClick={() => setOpen(false)}
              className="py-3 text-[15px] text-stone-300 hover:text-stone-100 transition-colors"
            >
              {l.label}
            </a>
          ))}
          <a
            href={DESKTOP_REPO_URL}
            target="_blank"
            rel="noreferrer"
            className="py-3 flex items-center gap-2 text-[15px] text-stone-300 hover:text-stone-100 transition-colors"
          >
            <FiGithub size={16} /> GitHub
          </a>
          <a
            href={SPONSOR_URL}
            target="_blank"
            rel="noreferrer"
            className="py-3 flex items-center gap-2 text-[15px] text-stone-300 hover:text-stone-100 transition-colors"
          >
            <FiHeart size={16} className="text-pink-400" /> {t("sponsor.label")}
          </a>
          <a href={`${home}#download`} onClick={() => setOpen(false)} className="btn-primary mt-2">
            {t("header.download")}
          </a>
        </nav>
      )}
    </header>
  );
}
