import { FaAndroid } from "react-icons/fa";
import { useLanguage } from "../lib/LanguageContext.jsx";

const SHOTS = [
  { src: "screenshots/android-list.webp", alt: "listAlt" },
  { src: "screenshots/android-player.webp", alt: "playerAlt" },
  { src: "screenshots/android-eq.webp", alt: "eqAlt" },
];

export default function AndroidShowcase({ apk }) {
  const { t } = useLanguage();
  return (
    <section id="android" className="max-w-6xl mx-auto px-6 py-16 sm:py-20 border-t border-stone-800/80">
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <span className="inline-flex items-center gap-1.5 text-xs font-medium text-accent-400 bg-accent-500/10 border border-accent-500/20 rounded-full px-2.5 py-1 mb-4">
            <FaAndroid size={12} /> Android
          </span>
          <h2 className="text-2xl font-bold tracking-tight">{t("android.title")}</h2>
          <p className="mt-2 text-stone-400 max-w-lg">{t("android.desc")}</p>
        </div>
        <a
          href={apk?.url || "#download"}
          className="inline-flex items-center gap-2 text-sm font-medium px-4 py-2.5 rounded-md bg-accent-500 text-stone-950 hover:bg-accent-400 transition-colors"
        >
          <FaAndroid size={15} />
          {t("android.cta")}
        </a>
      </div>
      <div className="mt-10 -mx-6 px-6 flex sm:grid sm:grid-cols-3 gap-5 sm:gap-8 overflow-x-auto sm:overflow-visible snap-x snap-mandatory pb-2">
        {SHOTS.map((s) => (
          <img
            key={s.src}
            src={`${import.meta.env.BASE_URL}${s.src}`}
            alt={t(`android.${s.alt}`)}
            loading="lazy"
            className="w-[68%] sm:w-full shrink-0 snap-center rounded-[1.75rem] border border-stone-700/60 shadow-2xl shadow-black/50"
          />
        ))}
      </div>
    </section>
  );
}
