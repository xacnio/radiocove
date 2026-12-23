import { useEffect, useRef, useState } from "react";
import { FiDownload, FiExternalLink, FiHeart } from "react-icons/fi";
import { FaWindows, FaApple, FaLinux, FaAndroid, FaGooglePlay } from "react-icons/fa";
import {
  formatBytes,
  assetExt,
  ASSET_EXTS,
  sortAssetsByArch,
  detectPlatform,
  detectArch,
  MS_STORE_URL,
  msStoreBadgeUrl,
  PLAY_URL,
  APP_STORE_URL,
  DESKTOP_REPO_URL,
  ANDROID_REPO_URL,
  SPONSOR_URL,
} from "../lib/platform.js";
import { useLanguage } from "../lib/LanguageContext.jsx";
import SectionHeading from "./SectionHeading.jsx";

const TABS = [
  { key: "windows", Icon: FaWindows },
  { key: "macos", Icon: FaApple },
  { key: "linux", Icon: FaLinux },
  { key: "android", Icon: FaAndroid },
  { key: "ios", Icon: FaApple },
];
const DESKTOP = ["windows", "macos", "linux"];
const PRIMARY_EXT = { windows: "exe", macos: "dmg", linux: "appimage" };
const ARCH_BADGE = { arm64: "ARM64" };

function desktopAssets(release, key, arch) {
  const order = (a) => ASSET_EXTS.indexOf(assetExt(a.name)) + (a.arch === (arch ?? "x64") ? 0 : 100);
  const assets = (release?.downloads ?? []).filter((d) => d.platform === key).sort((a, b) => order(a) - order(b));
  const primary =
    assets.find((a) => assetExt(a.name) === PRIMARY_EXT[key] && a.arch === (arch ?? "x64")) ??
    assets.find((a) => assetExt(a.name) === PRIMARY_EXT[key]) ??
    assets[0];
  return { primary, rest: assets.filter((a) => a !== primary) };
}

function hashTarget(hash) {
  const m = /^#download-(\w+)$/.exec(hash);
  if (!m) return null;
  if (m[1] === "mobile") return detectPlatform() === "ios" ? "ios" : "android";
  if (m[1] === "desktop") return DESKTOP.includes(detectPlatform()) ? detectPlatform() : "windows";
  return TABS.some((tab) => tab.key === m[1]) ? m[1] : null;
}

function OtherLink({ asset, label }) {
  return (
    <a
      href={asset.url}
      className="group flex items-center justify-between gap-3 rounded-xl border border-white/[0.07] px-4 py-2.5 text-sm text-stone-300 transition-colors hover:border-accent-500/40 hover:bg-accent-500/[0.05] hover:text-stone-50"
    >
      <span className="flex min-w-0 items-center gap-2.5">
        <FiDownload size={14} className="shrink-0 text-stone-500 group-hover:text-accent-400" />
        <span className="truncate">{label}</span>
        {ARCH_BADGE[asset.arch] && (
          <span className="shrink-0 rounded bg-white/[0.06] px-1.5 py-0.5 text-[10px] font-bold text-stone-400">
            {ARCH_BADGE[asset.arch]}
          </span>
        )}
      </span>
      <span className="shrink-0 text-xs text-stone-500">{formatBytes(asset.size)}</span>
    </a>
  );
}

function PrimaryButton({ href, icon: Icon = FiDownload, label, caption, external }) {
  return (
    <div className="flex flex-col items-center gap-2">
      <a
        href={href}
        {...(external ? { target: "_blank", rel: "noreferrer" } : {})}
        className="btn-primary !px-7 !py-3.5 text-base"
      >
        <Icon size={17} />
        {label}
      </a>
      {caption && <span className="text-xs text-stone-500">{caption}</span>}
    </div>
  );
}

export default function Download({ latestRelease, latestAndroid }) {
  const { t, lang } = useLanguage();
  const [platform, setPlatform] = useState("windows");
  const [arch, setArch] = useState(null);
  const sectionRef = useRef(null);

  useEffect(() => {
    setPlatform(hashTarget(location.hash) ?? detectPlatform());
    detectArch().then((a) => a && setArch(a));
    const onHash = () => {
      const target = hashTarget(location.hash);
      if (!target) return;
      setPlatform(target);
      sectionRef.current?.scrollIntoView();
    };
    window.addEventListener("hashchange", onHash);
    return () => window.removeEventListener("hashchange", onHash);
  }, []);

  const meta = t("download.platforms")[platform];
  const assetLabels = t("download.assetLabels");
  const apkLabels = t("download.apkLabels");
  const isDesktop = DESKTOP.includes(platform);
  const release = isDesktop ? latestRelease : platform === "android" ? latestAndroid : null;
  const Icon = TABS.find((tab) => tab.key === platform).Icon;

  let primary = null;
  let rest = [];
  let store = null;
  let note = null;

  if (isDesktop) {
    const assets = desktopAssets(latestRelease, platform, arch);
    if (assets.primary) {
      primary = (
        <PrimaryButton
          href={assets.primary.url}
          label={t("download.primary")}
          caption={[assetLabels[assetExt(assets.primary.name)], ARCH_BADGE[assets.primary.arch] ?? assets.primary.arch, formatBytes(assets.primary.size)].filter(Boolean).join(" · ")}
        />
      );
    }
    rest = assets.rest.map((a) => ({ asset: a, label: assetLabels[assetExt(a.name)] ?? a.name }));
    if (platform === "windows") {
      store = (
        <a href={MS_STORE_URL} target="_blank" rel="noreferrer" className="inline-block">
          <img src={msStoreBadgeUrl(lang)} alt={t("download.msStore")} loading="lazy" width={150} className="h-auto" />
        </a>
      );
    }
  } else if (platform === "android") {
    const apks = sortAssetsByArch((latestAndroid?.downloads ?? []).filter((d) => d.platform === "android"));
    if (PLAY_URL) {
      primary = <PrimaryButton href={PLAY_URL} icon={FaGooglePlay} label={t("download.googlePlay")} external />;
      rest = apks.map((a) => ({ asset: a, label: `APK · ${apkLabels[a.arch] ?? a.name}` }));
    } else if (apks[0]) {
      primary = (
        <PrimaryButton
          href={apks[0].url}
          label={t("download.primary")}
          caption={["APK", apkLabels[apks[0].arch], formatBytes(apks[0].size)].filter(Boolean).join(" · ")}
        />
      );
      rest = apks.slice(1).map((a) => ({ asset: a, label: apkLabels[a.arch] ?? a.name }));
      store = <p className="text-sm text-stone-500">{t("download.playSoon")}</p>;
    }
    note = t("download.apkNote");
  } else {
    primary = APP_STORE_URL ? (
      <PrimaryButton href={APP_STORE_URL} icon={FaApple} label={t("download.appStore")} external />
    ) : (
      <span className="btn-secondary cursor-default !px-6 !py-3.5 text-base opacity-80">
        <FaApple size={17} />
        {t("download.appStoreSoon")}
      </span>
    );
    note = t("download.iosNote");
  }

  const releasesUrl = isDesktop ? `${DESKTOP_REPO_URL}/releases` : platform === "android" ? `${ANDROID_REPO_URL}/releases` : null;

  return (
    <section id="download" ref={sectionRef} className="border-t border-white/[0.06]">
      <div className="max-w-4xl mx-auto px-5 sm:px-6 py-24 sm:py-32">
        <SectionHeading center eyebrow={t("download.eyebrow")} title={t("download.title")} desc={t("download.desc")} />

        <div role="tablist" className="mt-12 flex flex-wrap justify-center gap-2">
          {TABS.map(({ key, Icon: TabIcon }) => {
            const active = key === platform;
            return (
              <button
                key={key}
                role="tab"
                aria-selected={active}
                onClick={() => setPlatform(key)}
                className={`inline-flex items-center gap-2 rounded-full border px-4 py-2 text-sm font-medium transition-colors ${
                  active
                    ? "border-accent-500/50 bg-accent-500/10 text-stone-50"
                    : "border-white/[0.08] text-stone-400 hover:border-white/20 hover:text-stone-100"
                }`}
              >
                <TabIcon size={14} />
                {t(`platform.${key}`)}
                {key === "ios" && !APP_STORE_URL && (
                  <span className="rounded bg-white/[0.06] px-1.5 py-0.5 text-[9px] font-bold uppercase tracking-wide text-stone-400">
                    {t("common.soon")}
                  </span>
                )}
              </button>
            );
          })}
        </div>

        <div role="tabpanel" className="card mt-6 p-6 sm:p-10">
          <div className="flex flex-col items-center text-center">
            <div className="flex h-14 w-14 items-center justify-center rounded-2xl bg-white/[0.05] text-stone-100">
              <Icon size={26} />
            </div>
            <h3 className="mt-4 text-2xl font-bold text-stone-50">{meta.label}</h3>
            <p className="mt-1 text-sm text-stone-500">
              {meta.note}
              {release && <> · {release.tag}</>}
            </p>

            <div className="mt-7 flex w-full flex-col items-center gap-4">
              {primary ?? <span className="text-sm text-stone-500">{t("download.notAvailable")}</span>}
              {store}
            </div>
            {note && <p className="mt-5 max-w-md text-sm leading-relaxed text-stone-400">{note}</p>}
          </div>

          {rest.length > 0 && (
            <div className="mt-9 border-t border-white/[0.06] pt-6">
              <p className="mb-3 text-xs font-semibold uppercase tracking-wider text-stone-500">{t("download.other")}</p>
              <div className="grid gap-2 sm:grid-cols-2">
                {rest.map(({ asset, label }) => (
                  <OtherLink key={asset.url} asset={asset} label={label} />
                ))}
              </div>
            </div>
          )}
        </div>

        {releasesUrl && (
          <div className="mt-6 text-center">
            <a
              href={releasesUrl}
              target="_blank"
              rel="noreferrer"
              className="inline-flex items-center gap-1.5 text-sm text-stone-400 hover:text-stone-100 transition-colors"
            >
              {t(isDesktop ? "download.allDesktop" : "download.allAndroid")} <FiExternalLink size={13} />
            </a>
          </div>
        )}

        <div className="mt-16 flex flex-col items-center gap-5 rounded-2xl border border-pink-400/15 bg-pink-400/[0.04] px-6 py-7 text-center sm:flex-row sm:text-left">
          <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl bg-pink-400/10 text-pink-400">
            <FiHeart size={20} />
          </div>
          <div className="flex-1">
            <h3 className="font-semibold text-stone-50">{t("sponsor.title")}</h3>
            <p className="mt-1 text-sm leading-relaxed text-stone-400">{t("sponsor.desc")}</p>
          </div>
          <a href={SPONSOR_URL} target="_blank" rel="noreferrer" className="btn-secondary shrink-0">
            <FiHeart size={15} className="text-pink-400" />
            {t("sponsor.cta")}
          </a>
        </div>
      </div>
    </section>
  );
}
