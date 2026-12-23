import { FiGlobe, FiSliders, FiShield, FiMonitor, FiMusic, FiDownloadCloud } from "react-icons/fi";
import { useLanguage } from "../lib/LanguageContext.jsx";
import SectionHeading from "./SectionHeading.jsx";
import Screenshot from "./Screenshot.jsx";

const SHOTS = ["screenshots/discover.png", "screenshots/player-modes.png", "screenshots/identified.png", "screenshots/settings.png"];
const ICONS = [FiGlobe, FiSliders, FiMusic, FiShield, FiMonitor, FiDownloadCloud];

function Tags({ tags }) {
  return (
    <div className="flex flex-wrap gap-1.5">
      {tags.map((tag) => (
        <span key={tag} className="rounded-full border border-white/10 px-2.5 py-0.5 text-[11px] font-medium text-stone-400">
          {tag}
        </span>
      ))}
    </div>
  );
}

export default function Features() {
  const { t } = useLanguage();
  const flagship = t("features.flagship");
  const more = t("features.more");

  return (
    <section id="features" className="relative border-t border-white/[0.06]">
      <div className="max-w-6xl mx-auto px-5 sm:px-6 py-24 sm:py-32">
        <SectionHeading eyebrow={t("features.eyebrow")} title={t("features.title")} desc={t("features.desc")} />

        <div className="mt-14 grid md:grid-cols-2 gap-5">
          {flagship.map((f, i) => (
            <div key={f.title} className="card overflow-hidden flex flex-col">
              <div className="p-7 sm:p-8">
                <Tags tags={f.tags} />
                <h3 className="mt-4 text-xl font-bold tracking-tight text-stone-50">{f.title}</h3>
                <p className="mt-2.5 text-[15px] leading-relaxed text-stone-400">{f.desc}</p>
              </div>
              <div className="mt-auto px-7 sm:px-8">
                <Screenshot
                  src={SHOTS[i]}
                  alt={f.title}
                  className="!rounded-b-none !border-b-0 aspect-[16/10] object-cover object-top"
                />
              </div>
            </div>
          ))}
        </div>

        <div className="mt-5 grid sm:grid-cols-2 lg:grid-cols-3 gap-5">
          {more.map((f, i) => {
            const Icon = ICONS[i];
            return (
              <div key={f.title} className="card p-6">
                <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-accent-500/10 text-accent-400">
                  <Icon size={18} />
                </div>
                <h4 className="mt-4 font-semibold text-stone-100">{f.title}</h4>
                <p className="mt-1.5 text-sm leading-relaxed text-stone-400">{f.desc}</p>
              </div>
            );
          })}
        </div>
      </div>
    </section>
  );
}
