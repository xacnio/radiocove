import { FaAndroid } from "react-icons/fa";
import { useLanguage } from "../lib/LanguageContext.jsx";
import SectionHeading from "./SectionHeading.jsx";

const SHOTS = [
  { src: "screenshots/android-list.webp", alt: "listAlt" },
  { src: "screenshots/android-player.webp", alt: "playerAlt" },
  { src: "screenshots/android-eq.webp", alt: "eqAlt" },
];

export default function AndroidShowcase() {
  const { t } = useLanguage();
  return (
    <section id="android" className="relative overflow-hidden border-t border-white/[0.06]">
      <div className="glow absolute inset-0 -z-10 opacity-60" />
      <div className="max-w-6xl mx-auto px-5 sm:px-6 py-24 sm:py-32">
        <SectionHeading eyebrow={t("android.eyebrow")} title={t("android.title")} desc={t("android.desc")}>
          <a href="#download-mobile" className="btn-primary">
            <FaAndroid size={16} />
            {t("android.cta")}
          </a>
        </SectionHeading>
        <div className="mt-14 -mx-5 px-5 flex sm:grid sm:grid-cols-3 gap-5 sm:gap-8 overflow-x-auto sm:overflow-visible snap-x snap-mandatory pb-4">
          {SHOTS.map((s, i) => (
            <figure key={s.src} className={`w-[64%] sm:w-full sm:max-w-[250px] sm:mx-auto shrink-0 snap-center ${i === 1 ? "sm:-translate-y-6" : ""}`}>
              <img
                src={`${import.meta.env.BASE_URL}${s.src}`}
                alt={t(`android.${s.alt}`)}
                loading="lazy"
                className="w-full rounded-[2rem] border-[5px] border-stone-900 ring-1 ring-white/10 shadow-2xl shadow-black/60"
              />
              <figcaption className="mt-4 text-center text-sm text-stone-500">{t(`android.${s.alt}`)}</figcaption>
            </figure>
          ))}
        </div>
      </div>
    </section>
  );
}
