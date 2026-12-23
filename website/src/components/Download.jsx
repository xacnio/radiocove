import { FiDownload } from "react-icons/fi";
import {
  formatBytes,
  assetExt,
  sortAssetsByArch,
  MS_STORE_URL,
  msStoreBadgeUrl,
  DESKTOP_REPO_URL,
  ANDROID_REPO_URL,
} from "../lib/platform.js";
import { useLanguage } from "../lib/LanguageContext.jsx";

const PLATFORM_KEYS = ["windows", "macos", "linux", "android"];

function AssetLink({ asset, label, badge }) {
  return (
    <a
      href={asset.url}
      className="flex items-center justify-between gap-3 text-sm rounded-lg border border-stone-700/80 px-3.5 py-2.5 hover:border-accent-500/60 hover:bg-accent-500/5 transition-colors group"
    >
      <span className="flex items-center gap-2.5 min-w-0 text-stone-300 group-hover:text-stone-100">
        <FiDownload size={14} className="shrink-0 text-stone-500 group-hover:text-accent-400" />
        <span className="flex flex-wrap items-center gap-x-2 gap-y-1 min-w-0">
          <span className="leading-snug">{label}</span>
          {badge && (
          <span className="shrink-0 text-[10px] font-semibold uppercase tracking-wide text-accent-400 bg-accent-500/10 border border-accent-500/30 rounded px-1.5 py-0.5">
            {badge}
          </span>
          )}
        </span>
      </span>
      <span className="shrink-0 text-xs text-stone-500">{formatBytes(asset.size)}</span>
    </a>
  );
}

export default function Download({ latestRelease, latestAndroid }) {
  const { t, lang } = useLanguage();
  const platforms = t("download.platforms");
  const assetLabels = t("download.assetLabels");
  const apkLabels = t("download.apkLabels");

  return (
    <section id="download" className="max-w-6xl mx-auto px-6 py-16 sm:py-20 border-t border-stone-800/80">
      <h2 className="text-2xl font-bold tracking-tight">{t("download.title")}</h2>
      <p className="mt-2 text-stone-400">
        {latestRelease ? t("download.latestRelease")(latestRelease.name) : t("download.noRelease")}
      </p>

      <div className="mt-8 grid md:grid-cols-2 gap-5">
        {PLATFORM_KEYS.map((key) => {
          const p = platforms[key];
          const android = key === "android";
          const source = android ? latestAndroid : latestRelease;
          const assets = sortAssetsByArch((source?.downloads ?? []).filter((d) => d.platform === key));
          return (
            <div key={key} className="rounded-xl border border-stone-800 bg-stone-900/60 p-6 flex flex-col">
              <div className="flex items-baseline justify-between gap-2">
                <h3 className="font-semibold text-stone-100">{p.label}</h3>
                {android && source && <span className="text-xs font-mono text-stone-500">{source.tag}</span>}
              </div>
              <p className="text-xs text-stone-500 mt-1 mb-4">{p.note}</p>
              <div className="mt-auto flex flex-col gap-2.5">
                {key === "windows" && (
                  <a href={MS_STORE_URL} target="_blank" rel="noreferrer" className="inline-block mb-1">
                    <img src={msStoreBadgeUrl(lang)} alt={t("download.msStore")} width={180} className="h-auto" />
                  </a>
                )}
                {assets.length === 0 && <span className="text-xs text-stone-500">{t("download.notAvailable")}</span>}
                {assets.map((a, i) =>
                  android ? (
                    <AssetLink
                      key={a.url}
                      asset={a}
                      label={apkLabels[a.arch] ?? a.name}
                      badge={i === 0 ? t("download.recommended") : null}
                    />
                  ) : (
                    <AssetLink
                      key={a.url}
                      asset={a}
                      label={assetLabels[assetExt(a.name)] ?? a.name}
                      badge={a.arch === "arm64" ? "ARM64" : null}
                    />
                  ),
                )}
                {android && (
                  <a
                    href={`${ANDROID_REPO_URL}/releases`}
                    target="_blank"
                    rel="noreferrer"
                    className="mt-1 text-xs text-stone-500 hover:text-stone-300 transition-colors"
                  >
                    {t("download.androidSource")}
                  </a>
                )}
              </div>
            </div>
          );
        })}
      </div>

      <a
        href={`${DESKTOP_REPO_URL}/releases`}
        target="_blank"
        rel="noreferrer"
        className="inline-block mt-6 text-sm text-stone-400 hover:text-stone-100 transition-colors"
      >
        {t("download.viewAll")}
      </a>
    </section>
  );
}
