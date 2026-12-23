import { FiCheck, FiRepeat } from "react-icons/fi";
import { FaWindows, FaApple, FaLinux, FaAndroid } from "react-icons/fa";
import { useLanguage } from "../lib/LanguageContext.jsx";
import SectionHeading from "./SectionHeading.jsx";

function AppCard({ app, icons, media, href }) {
  return (
    <div className="card relative overflow-hidden flex flex-col">
      <div className="relative h-60 sm:h-72 overflow-hidden border-b border-white/[0.06] bg-gradient-to-b from-accent-500/[0.08] to-transparent">
        {media}
      </div>
      <div className="p-7 sm:p-8 flex flex-1 flex-col">
        <div className="flex items-center gap-2 text-stone-400">
          {icons.map(({ Icon, soon }, i) => (
            <Icon key={i} size={18} className={soon ? "text-stone-600" : ""} />
          ))}
        </div>
        <h3 className="mt-4 text-2xl font-bold tracking-tight text-stone-50">{app.title}</h3>
        <p className="mt-1 text-sm font-medium text-accent-400">{app.platforms}</p>
        <p className="mt-4 text-[15px] leading-relaxed text-stone-400">{app.desc}</p>
        <ul className="mt-6 space-y-2.5">
          {app.points.map((p) => (
            <li key={p} className="flex gap-3 text-sm text-stone-300">
              <FiCheck size={16} className="mt-0.5 shrink-0 text-accent-400" />
              {p}
            </li>
          ))}
        </ul>
        <a href={href} className="btn-secondary mt-8 self-start">
          {app.cta}
        </a>
      </div>
    </div>
  );
}

export default function Apps() {
  const { t } = useLanguage();
  const desktop = t("apps.desktop");
  const mobile = t("apps.mobile");

  return (
    <section id="apps" className="max-w-6xl mx-auto px-5 sm:px-6 py-24 sm:py-32">
      <SectionHeading eyebrow={t("apps.eyebrow")} title={t("apps.title")} desc={t("apps.desc")} center />
      <div className="mt-14 grid lg:grid-cols-2 gap-5">
        <AppCard
          app={desktop}
          icons={[{ Icon: FaWindows }, { Icon: FaApple }, { Icon: FaLinux }]}
          media={
            <img
              src={`${import.meta.env.BASE_URL}screenshots/list-view.png`}
              alt=""
              loading="lazy"
              className="absolute left-8 sm:left-10 top-8 sm:top-10 w-[120%] max-w-none rounded-xl border border-white/10 shadow-2xl shadow-black/60"
            />
          }
          href="#download-desktop"
        />
        <AppCard
          app={mobile}
          icons={[{ Icon: FaAndroid }, { Icon: FaApple, soon: true }]}
          media={
            <div className="absolute inset-x-0 top-8 sm:top-10 flex justify-center gap-4">
              {["android-list", "android-player"].map((name, i) => (
                <img
                  key={name}
                  src={`${import.meta.env.BASE_URL}screenshots/${name}.webp`}
                  alt=""
                  loading="lazy"
                  className={`w-36 sm:w-44 rounded-[1.6rem] border-4 border-stone-900 ring-1 ring-white/10 shadow-2xl shadow-black/60 ${i === 1 ? "mt-8" : ""}`}
                />
              ))}
            </div>
          }
          href="#download-mobile"
        />
      </div>
      <div className="card mt-5 px-6 py-5 flex items-center gap-4">
        <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-accent-500/10 text-accent-400">
          <FiRepeat size={18} />
        </div>
        <p className="text-sm leading-relaxed text-stone-300">{t("apps.sync")}</p>
      </div>
    </section>
  );
}
