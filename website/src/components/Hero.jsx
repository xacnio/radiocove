import { useEffect, useState } from "react";
import { FiChevronDown } from "react-icons/fi";
import { FaWindows, FaApple, FaLinux, FaAndroid } from "react-icons/fa";
import { detectPlatform, detectArch, sortAssetsByArch, MS_STORE_URL, msStoreBadgeUrl } from "../lib/platform.js";
import { useLanguage } from "../lib/LanguageContext.jsx";
import Screenshot from "./Screenshot.jsx";

const PLATFORMS = [
  { key: "windows", Icon: FaWindows },
  { key: "macos", Icon: FaApple },
  { key: "linux", Icon: FaLinux },
  { key: "android", Icon: FaAndroid },
];

const ARCH_LABELS = { x64: "x64", arm64: "ARM64", universal: "Universal", "arm64-v8a": "ARM64", "armeabi-v7a": "ARMv7", x86_64: "x86-64" };

export default function Hero({ downloads = [] }) {
  const { t, lang } = useLanguage();
  const [platform, setPlatform] = useState("windows");
  const [arch, setArch] = useState(null);

  useEffect(() => {
    setPlatform(detectPlatform());
    // Real arch detection is Chromium-only and unreliable under emulation,
    // so it can only upgrade the default x64 pick — never assumed upfront.
    detectArch().then((a) => a && setArch(a));
  }, []);

  const assets = sortAssetsByArch(downloads.filter((d) => d.platform === platform));
  const android = platform === "android";
  const selected = (!android && arch && assets.find((d) => d.arch === arch)) || assets[0];
  const label = platform === "ios" ? t("header.download") : t("hero.downloadFor")(t(`platform.${platform}`));
  const otherArchs = [...new Set(assets.map((d) => d.arch))].filter((a) => a !== selected?.arch);
  const alternatives = otherArchs.map((a) => assets.find((d) => d.arch === a));

  return (
    <section className="max-w-6xl mx-auto px-6 pt-10 sm:pt-16 pb-16 sm:pb-24 grid lg:grid-cols-[minmax(0,1fr)_minmax(0,1.1fr)] gap-12 items-center">
      <div>
        <div className="flex flex-wrap gap-2 mb-5">
          {PLATFORMS.map(({ key, Icon }) => (
            <span
              key={key}
              className="inline-flex items-center gap-1.5 text-xs font-medium text-stone-300 bg-stone-900/80 border border-stone-800 rounded-full px-2.5 py-1"
            >
              <Icon size={12} className="text-accent-400" />
              {t(`platform.${key}`)}
            </span>
          ))}
        </div>
        <h1 className="text-[2rem] sm:text-5xl font-bold tracking-tight leading-[1.1]">
          {t("hero.titleLine1")}
          <br />
          <span className="text-stone-400">{t("hero.titleLine2")}</span>
        </h1>
        <p className="mt-5 text-stone-400 text-base leading-relaxed max-w-md">{t("hero.desc")}</p>
        <div className="mt-8 flex flex-wrap items-center gap-3">
          <div className="inline-flex items-stretch">
            <a
              href={selected?.url || "#download"}
              className={`inline-flex items-center gap-2 text-sm font-medium px-4 py-2.5 ${alternatives.length > 0 ? "rounded-l-md" : "rounded-md"} bg-accent-500 text-stone-950 hover:bg-accent-400 transition-colors`}
            >
              {label}
              {selected?.arch && selected.arch !== "universal" && (
                <span className="text-[10px] font-semibold uppercase tracking-wide text-stone-950/60">
                  {ARCH_LABELS[selected.arch] ?? selected.arch}
                </span>
              )}
            </a>
            {alternatives.length > 0 && (
              <details className="relative">
                <summary
                  className="list-none flex h-full items-center px-2 rounded-r-md bg-accent-500 text-stone-950 hover:bg-accent-400 transition-colors cursor-pointer border-l border-stone-950/20"
                  aria-label={t("hero.otherArch")}
                >
                  <FiChevronDown size={16} />
                </summary>
                <div className="absolute right-0 mt-2 w-44 rounded-md border border-stone-700 bg-stone-900 shadow-lg overflow-hidden z-10">
                  {alternatives.map((a) => (
                    <a
                      key={a.url}
                      href={a.url}
                      className="block px-3 py-2 text-sm text-stone-300 hover:bg-stone-800 hover:text-stone-100 transition-colors"
                    >
                      {t(`platform.${platform}`)} ({ARCH_LABELS[a.arch] ?? a.arch})
                    </a>
                  ))}
                </div>
              </details>
            )}
          </div>
          <a
            href="#download"
            className="text-sm font-medium px-4 py-2.5 rounded-md border border-stone-700 text-stone-300 hover:border-stone-600 hover:text-stone-100 transition-colors"
          >
            {t("hero.otherPlatforms")}
          </a>
        </div>
        {platform === "windows" && (
          <a href={MS_STORE_URL} target="_blank" rel="noreferrer" className="mt-4 inline-block">
            <img src={msStoreBadgeUrl(lang)} alt={t("download.msStore")} width={200} className="h-auto" />
          </a>
        )}
        <p className="mt-4 text-xs text-stone-500">{t("hero.license")}</p>
      </div>

      <div className="relative">
        <Screenshot
          src="screenshots/list-view.png"
          alt={t("screenshots.listAlt")}
          placeholder={t("screenshots.listPlaceholder")}
          note={t("features.placeholderLabel")}
          className="hidden sm:block absolute -top-4 -right-4 left-10 opacity-60 scale-[0.97]"
        />
        <Screenshot
          src="screenshots/hero.png"
          alt={t("screenshots.heroAlt")}
          placeholder={t("screenshots.heroPlaceholder")}
          note={t("features.placeholderLabel")}
          className="relative"
        />
      </div>
    </section>
  );
}
