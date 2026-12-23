import { FiGithub, FiHeart } from "react-icons/fi";
import { useLanguage } from "../lib/LanguageContext.jsx";
import { homePath, privacyPath, licensePath } from "../lib/routes.js";
import { DESKTOP_REPO_URL, ANDROID_REPO_URL, SPONSOR_URL } from "../lib/platform.js";
import ScrollToTop from "./ScrollToTop.jsx";

function Column({ title, links }) {
  return (
    <div>
      <h4 className="text-xs font-semibold uppercase tracking-wider text-stone-500">{title}</h4>
      <ul className="mt-4 space-y-2.5">
        {links.map(({ href, label, external }) => (
          <li key={href}>
            <a
              href={href}
              {...(external ? { target: "_blank", rel: "noreferrer" } : {})}
              className="text-sm text-stone-400 hover:text-stone-100 transition-colors"
            >
              {label}
            </a>
          </li>
        ))}
      </ul>
    </div>
  );
}

export default function Footer() {
  const { t, lang } = useLanguage();
  const home = homePath(lang);
  return (
    <footer className="border-t border-white/[0.06]">
      <ScrollToTop />
      <div className="max-w-6xl mx-auto px-5 sm:px-6 py-14 grid gap-10 sm:grid-cols-2 lg:grid-cols-[1.4fr_1fr_1fr_1fr]">
        <div>
          <a href={home} className="flex items-center gap-2.5">
            <img src={`${import.meta.env.BASE_URL}logo.png`} alt="" className="h-7 w-7 rounded-lg" />
            <span className="font-bold tracking-tight text-stone-50">Radiocove</span>
          </a>
          <p className="mt-4 max-w-xs text-sm leading-relaxed text-stone-500">{t("footer.tagline")}</p>
          <a
            href="https://github.com/xacnio"
            target="_blank"
            rel="noreferrer"
            className="mt-5 inline-flex items-center gap-2 text-sm text-stone-400 hover:text-stone-100 transition-colors"
          >
            <FiGithub size={15} />
            {t("footer.madeBy")} Alperen Çetin
          </a>
          <a
            href={SPONSOR_URL}
            target="_blank"
            rel="noreferrer"
            className="mt-3 flex w-fit items-center gap-2 text-sm text-stone-400 hover:text-stone-100 transition-colors"
          >
            <FiHeart size={15} className="text-pink-400" />
            {t("sponsor.label")}
          </a>
        </div>
        <Column
          title={t("footer.product")}
          links={[
            { href: `${home}#apps`, label: t("nav.apps") },
            { href: `${home}#features`, label: t("nav.features") },
            { href: `${home}#download`, label: t("nav.download") },
            { href: `${home}#changelog`, label: t("nav.changelog") },
          ]}
        />
        <Column
          title={t("footer.source")}
          links={[
            { href: DESKTOP_REPO_URL, label: t("footer.desktopRepo"), external: true },
            { href: ANDROID_REPO_URL, label: t("footer.mobileRepo"), external: true },
            { href: `${DESKTOP_REPO_URL}/issues`, label: t("footer.issues"), external: true },
          ]}
        />
        <Column
          title={t("footer.legal")}
          links={[
            { href: privacyPath, label: t("footer.privacy") },
            { href: licensePath, label: t("footer.license") },
          ]}
        />
      </div>
      <div className="border-t border-white/[0.06]">
        <p className="max-w-6xl mx-auto px-5 sm:px-6 py-6 text-xs text-stone-600">{t("footer.rights")(new Date().getFullYear())}</p>
      </div>
    </footer>
  );
}
