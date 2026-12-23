import { useEffect, useState } from "react";
import { FiChevronDown, FiArrowRight } from "react-icons/fi";
import { FaWindows, FaApple, FaLinux, FaAndroid } from "react-icons/fa";
import { detectPlatform, detectArch, sortAssetsByArch, MS_STORE_URL, msStoreBadgeUrl } from "../lib/platform.js";
import { useLanguage } from "../lib/LanguageContext.jsx";
import Screenshot from "./Screenshot.jsx";

const PLATFORMS = [
  { key: "windows", Icon: FaWindows },
  { key: "macos", Icon: FaApple },
  { key: "linux", Icon: FaLinux },
  { key: "android", Icon: FaAndroid },
  { key: "ios", Icon: FaApple, soon: true },
];

const ARCH_LABELS = { x64: "x64", arm64: "ARM64", universal: "Universal", "arm64-v8a": "ARM64", "armeabi-v7a": "ARMv7", x86_64: "x86-64" };

export default function Hero({ downloads = [], version }) {
  const { t, lang } = useLanguage();
  const [platform, setPlatform] = useState("windows");
  const [arch, setArch] = useState(null);

  useEffect(() => {
    setPlatform(detectPlatform());
    detectArch().then((a) => a && setArch(a));
  }, []);

  const ios = platform === "ios";
  const android = platform === "android";
  const assets = sortAssetsByArch(downloads.filter((d) => d.platform === platform));
  const selected = (!android && arch && assets.find((d) => d.arch === arch)) || assets[0];
  const alternatives = [...new Set(assets.map((d) => d.arch))]
    .filter((a) => a !== selected?.arch)
    .map((a) => assets.find((d) => d.arch === a));

  return (
    <section className="relative overflow-hidden">
      <div className="glow absolute inset-0 -z-10" />
      <div className="grid-bg absolute inset-0 -z-10" />
      <div className="max-w-6xl mx-auto px-5 sm:px-6 pt-12 sm:pt-20 pb-20 sm:pb-28 text-center">
        {version && (
          <a
            href="#changelog"
            className="inline-flex items-center gap-2 rounded-full border border-white/10 bg-white/[0.03] pl-1.5 pr-3 py-1 text-xs text-stone-300 hover:border-white/20 transition-colors"
          >
            <span className="rounded-full bg-accent-500/15 px-2 py-0.5 font-semibold text-accent-300">{version}</span>
            {t("hero.badge")}
            <FiArrowRight size={12} className="text-stone-500" />
          </a>
        )}
        <h1 className="mt-6 text-[2.5rem] leading-[1.05] sm:text-6xl lg:text-7xl font-extrabold tracking-tight text-stone-50">
          {t("hero.title1")}
          <br />
          <span className="text-gradient">{t("hero.title2")}</span>
        </h1>
        <p className="mt-6 mx-auto max-w-2xl text-base sm:text-lg leading-relaxed text-stone-400">{t("hero.desc")}</p>

        <div className="mt-9 flex flex-wrap items-center justify-center gap-3">
          {ios ? (
            <span className="btn-secondary cursor-default opacity-80">{t("hero.iosSoon")}</span>
          ) : (
            <div className="inline-flex items-stretch">
              <a
                href={selected?.url || "#download"}
                className={`btn-primary ${alternatives.length > 0 ? "!rounded-r-none" : ""}`}
              >
                {t("hero.downloadFor")(t(`platform.${platform}`))}
                {selected?.arch && selected.arch !== "universal" && (
                  <span className="text-[10px] font-bold uppercase tracking-wide text-stone-950/55">
                    {ARCH_LABELS[selected.arch] ?? selected.arch}
                  </span>
                )}
              </a>
              {alternatives.length > 0 && (
                <details className="relative">
                  <summary
                    className="list-none flex h-full items-center px-3 rounded-r-xl bg-accent-500 text-stone-950 hover:bg-accent-400 transition-colors cursor-pointer border-l border-stone-950/20"
                    aria-label={t("hero.otherArch")}
                  >
                    <FiChevronDown size={16} />
                  </summary>
                  <div className="absolute right-0 mt-2 w-48 rounded-xl border border-white/10 bg-stone-900 shadow-2xl shadow-black/60 overflow-hidden z-10 text-left">
                    {alternatives.map((a) => (
                      <a
                        key={a.url}
                        href={a.url}
                        className="block px-4 py-2.5 text-sm text-stone-300 hover:bg-white/[0.05] hover:text-stone-100 transition-colors"
                      >
                        {t(`platform.${platform}`)} · {ARCH_LABELS[a.arch] ?? a.arch}
                      </a>
                    ))}
                  </div>
                </details>
              )}
            </div>
          )}
          <a href="#download" className="btn-secondary">
            {t("hero.allDownloads")}
          </a>
        </div>
        {platform === "windows" && (
          <a href={MS_STORE_URL} target="_blank" rel="noreferrer" className="mt-5 inline-block">
            <img src={msStoreBadgeUrl(lang)} alt={t("download.msStore")} width={170} className="h-auto" />
          </a>
        )}

        <ul className="mt-8 flex flex-wrap items-center justify-center gap-x-5 gap-y-2 text-sm text-stone-500">
          {PLATFORMS.map(({ key, Icon, soon }) => (
            <li key={key} className="inline-flex items-center gap-1.5">
              <Icon size={14} className={soon ? "text-stone-600" : "text-stone-400"} />
              {t(`platform.${key}`)}
              {soon && <span className="text-[10px] font-semibold uppercase tracking-wide text-stone-600">{t("common.soon")}</span>}
            </li>
          ))}
        </ul>

        <div className="relative mt-16 sm:mt-20 mx-auto max-w-5xl">
          <div className="absolute -inset-x-10 -top-10 bottom-10 -z-10 rounded-[3rem] bg-accent-500/10 blur-3xl" />
          <div className="rounded-2xl border border-white/10 bg-stone-900/80 p-1.5 sm:p-2 shadow-2xl shadow-black/60">
            <Screenshot eager src="screenshots/hero.png" alt={t("hero.desktopAlt")} className="!rounded-xl !border-0 !shadow-none" />
          </div>
          <img
            src={`${import.meta.env.BASE_URL}screenshots/android-player.webp`}
            alt={t("hero.phoneAlt")}
            className="absolute -bottom-10 -right-2 sm:-right-8 w-[26%] sm:w-[20%] max-w-[210px] rounded-[1.4rem] sm:rounded-[2rem] border-4 border-stone-900 ring-1 ring-white/10 shadow-2xl shadow-black/70"
          />
        </div>
      </div>
    </section>
  );
}
