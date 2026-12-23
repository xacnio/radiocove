export default function SectionHeading({ eyebrow, title, desc, center = false, children }) {
  return (
    <div className={`flex flex-wrap items-end gap-6 ${center ? "justify-center text-center" : "justify-between"}`}>
      <div className={center ? "max-w-2xl" : "max-w-xl"}>
        {eyebrow && (
          <span className="text-xs font-semibold uppercase tracking-[0.18em] text-accent-400">{eyebrow}</span>
        )}
        <h2 className="mt-3 text-3xl sm:text-4xl font-bold tracking-tight text-stone-50">{title}</h2>
        {desc && <p className="mt-4 text-base leading-relaxed text-stone-400">{desc}</p>}
      </div>
      {children}
    </div>
  );
}
