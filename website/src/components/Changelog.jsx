import { useState } from "react";
import { useLanguage } from "../lib/LanguageContext.jsx";

const DATE_LOCALES = { en: "en-US", tr: "tr-TR", de: "de-DE" };

function renderLine(line) {
  const m = line.match(/^-\s*(.+?)\s*\(\[([a-f0-9]+)\]\((https?:\/\/\S+)\)\)\s*$/i);
  if (!m) return <span className="min-w-0 break-words">{line.replace(/^-\s*/, "")}</span>;
  const [, message, hash, url] = m;
  return (
    <span className="min-w-0 break-words">
      {message}{" "}
      <a href={url} target="_blank" rel="noreferrer" className="text-stone-500 hover:text-accent-400 font-mono text-xs">
        {hash}
      </a>
    </span>
  );
}

export default function Changelog({ releases = [], androidReleases = [] }) {
  const { t, lang } = useLanguage();
  const tabs = [
    { key: "desktop", label: t("changelog.desktop"), list: releases },
    { key: "android", label: t("changelog.android"), list: androidReleases },
  ].filter((tab) => tab.list.length > 0);
  const [active, setActive] = useState(tabs[0]?.key);
  if (!tabs.length) return null;
  const current = tabs.find((tab) => tab.key === active) ?? tabs[0];
  const dateLocale = DATE_LOCALES[lang] ?? DATE_LOCALES.en;

  return (
    <section id="changelog" className="max-w-6xl mx-auto px-6 py-16 sm:py-20 border-t border-stone-800/80">
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <h2 className="text-2xl font-bold tracking-tight">{t("changelog.title")}</h2>
          <p className="mt-2 text-stone-400">{t("changelog.desc")}</p>
        </div>
        {tabs.length > 1 && (
          <div role="tablist" className="inline-flex rounded-lg border border-stone-800 bg-stone-900/60 p-1">
            {tabs.map((tab) => (
              <button
                key={tab.key}
                role="tab"
                aria-selected={tab.key === current.key}
                onClick={() => setActive(tab.key)}
                className={`px-3.5 py-1.5 text-sm font-medium rounded-md transition-colors ${
                  tab.key === current.key ? "bg-accent-500 text-stone-950" : "text-stone-400 hover:text-stone-100"
                }`}
              >
                {tab.label}
              </button>
            ))}
          </div>
        )}
      </div>

      <div className="mt-8 space-y-8">
        {current.list.slice(0, 8).map((r) => (
          <div key={r.tag} className="flex flex-col sm:flex-row gap-2 sm:gap-6">
            <div className="sm:w-28 shrink-0 sm:pt-0.5 flex sm:block items-baseline gap-3">
              <span className="text-sm font-mono text-stone-300">{r.tag}</span>
              <p className="text-xs text-stone-500 sm:mt-1">
                {r.publishedAt
                  ? new Date(r.publishedAt).toLocaleDateString(dateLocale, { year: "numeric", month: "short", day: "numeric" })
                  : ""}
              </p>
            </div>
            <div className="flex-1 min-w-0 border-l border-stone-800 pl-4 sm:pl-6 pb-2">
              <ul className="space-y-1.5 text-sm text-stone-300">
                {r.changelog.split("\n").filter(Boolean).map((line, i) => (
                  <li key={i} className="flex gap-2">
                    <span className="text-stone-600">·</span>
                    {renderLine(line)}
                  </li>
                ))}
              </ul>
              <a
                href={r.url}
                target="_blank"
                rel="noreferrer"
                className="inline-block mt-3 text-xs text-stone-500 hover:text-stone-300 transition-colors"
              >
                {t("changelog.viewRelease")}
              </a>
            </div>
          </div>
        ))}
      </div>
    </section>
  );
}
